use super::*;

/// Explicit DFS keeps the large record projection off the traversal stack.
struct Pending {
    source: PrefabSourceRef,
    authored: PrefabAsset,
    positions: std::collections::btree_map::IntoIter<u64, PrefabSourceRef>,
    height: usize,
}

impl Pending {
    fn new(source: PrefabSourceRef, authored: PrefabAsset) -> Self {
        let positions = authored.entities.iter().filter_map(|record| {
            let link = record.prefab_link.as_ref()?;
            (link.instance_root_id == record.stable_id).then(|| (record.stable_id, link.source.clone()))
        }).collect::<BTreeMap<_, _>>().into_iter();
        Self { source, authored, positions, height: 0 }
    }
}

pub(super) struct Resolved {
    pub template: PrefabAsset,
    pub origins: HashMap<u64, Arc<Origin>>,
    height: usize,
}

/// Preview an Apply by substituting just the requested source wherever it occurs.
pub(crate) fn materialize(index: &PrefabAssetIndex, parent: &PrefabSourceRef, authored: PrefabAsset, replacement: Option<(&PrefabAssetLocation, &PrefabAsset, &Revision)>)
    -> Result<(RegisteredNestedPrefab, PrefabAsset), NestedPrefabIssue>
{
    use NestedPrefabFailure::*;
    let mut stack = vec![Pending::new(parent.clone(), authored)];
    let mut resolved = HashMap::<String, Resolved>::new();
    let mut dependencies = BTreeMap::new();
    loop {
        let Some((position, child)) = stack.last_mut().unwrap().positions.next() else {
            let Pending { source, authored, height, .. } = stack.pop().unwrap();
            let (mut info, template) = project(index, &source, authored, &resolved)?;
            let Some(outer) = stack.last_mut() else {
                info.dependencies = dependencies;
                return Ok((info, template));
            };
            outer.height = outer.height.max(height + 1);
            resolved.insert(source.path, Resolved { template, origins: info.origins, height });
            continue;
        };
        let issue = |failure| NestedPrefabIssue { parent: stack.last().unwrap().source.clone(), position, child: child.clone(), failure };
        if child.path.is_empty() { return Err(issue(InvalidPath("nested source requires a project-relative path hint".into()))); }
        let location = index.resolve_strict(child.guid, &child.path).map_err(|error| issue(index_failure(error)))?;
        if child.guid.is_none() || location.guid.is_none() { return Err(issue(Mapping("nested source requires a GUID".into()))); }
        let source = PrefabSourceRef::from(location);
        let chain = || stack.iter().map(|item| item.source.clone()).chain(std::iter::once(source.clone())).collect::<Vec<_>>();
        if stack.iter().any(|item| same_identity(&item.source, &source)) { return Err(issue(Cycle(chain()))); }
        let cached = resolved.get(&location.relative);
        // A completed subtree can occur again below a deeper diamond branch.
        if stack.len() + cached.map_or(0, |item| item.height) > MAX_NESTED_DEPTH { return Err(issue(Depth)); }
        if let Some(item) = cached {
            let frame = stack.last_mut().unwrap();
            frame.height = frame.height.max(item.height + 1);
            continue;
        }
        let (document, revision) = if let Some((_, template, revision)) = replacement.filter(|(target, _, _)| *target == location) {
            (template.clone(), revision.clone())
        } else {
            read_child(location, |base| {
                cycle_from(index, &base, &mut chain(), &mut HashSet::new()).map_or(UnsupportedType, Cycle)
            }).map_err(&issue)?
        };
        dependencies.insert(location.relative.clone(), (location.clone(), revision));
        if has_links(&document) {
            stack.push(Pending::new(source, document));
        } else {
            references_closed(&document.entities).map_err(&issue)?;
            resolved.insert(location.relative.clone(), Resolved { template: document, origins: HashMap::new(), height: 0 });
            let frame = stack.last_mut().unwrap();
            frame.height = frame.height.max(1);
        }
    }
}
