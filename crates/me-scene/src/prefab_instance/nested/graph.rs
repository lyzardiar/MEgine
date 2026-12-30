use super::*;
use crate::prefab_variant::PrefabVariantDocument;

pub(crate) type Replacement<'a> = Option<(&'a PrefabAssetLocation, &'a Revision)>;

pub(super) enum Document {
    Prefab(PrefabAsset),
    Variant(PrefabVariantDocument),
}

type Edges = std::collections::btree_map::IntoIter<Option<u64>, PrefabSourceRef>;

fn positions(authored: &PrefabAsset) -> Edges {
    authored.entities.iter().filter_map(|record| {
        let link = record.prefab_link.as_ref()?;
        (link.instance_root_id == record.stable_id).then(|| (Some(record.stable_id), link.source.clone()))
    }).collect::<BTreeMap<_, _>>().into_iter()
}

fn base_edge(base: &PrefabSourceRef) -> Edges { BTreeMap::from([(None, base.clone())]).into_iter() }

/// Both inheritance and placement edges share one active path and one revision cache.
/// Keep the large record projections off the call stack, even for mixed chains.
struct Pending {
    source: PrefabSourceRef,
    document: Option<Document>,
    edges: Edges,
    position: Option<(PrefabSourceRef, u64, PrefabSourceRef)>,
    is_placement: bool,
    height: usize,
}

pub(crate) struct Resolved {
    pub template: PrefabAsset,
    pub nested: Option<Arc<RegisteredNestedPrefab>>,
    pub bases: Arc<[PrefabSourceRef]>,
    pub height: usize,
}

impl Resolved {
    fn check_placement(&self) -> Result<(), NestedPrefabFailure> {
        // Ordinary nested documents already validate their authored and effective records in project.
        if self.nested.is_none() || !self.bases.is_empty() { references_closed(&self.template.entities)?; }
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) enum GraphError {
    Base(NestedPrefabFailure),
    Nested(NestedPrefabIssue),
}

fn failure(position: &Option<(PrefabSourceRef, u64, PrefabSourceRef)>, failure: NestedPrefabFailure) -> GraphError {
    match position {
        Some((parent, position, child)) => GraphError::Nested(NestedPrefabIssue { parent: parent.clone(), position: *position, child: child.clone(), failure }),
        None => GraphError::Base(failure),
    }
}

pub(crate) fn materialize(index: &PrefabAssetIndex, parent: &PrefabSourceRef, authored: PrefabAsset, replacement: Replacement<'_>)
    -> Result<(RegisteredNestedPrefab, PrefabAsset), NestedPrefabIssue>
{
    let (children, dependencies, height) = walk(index, parent, positions(&authored), replacement).map_err(|error| match error {
        GraphError::Nested(issue) => issue,
        GraphError::Base(_) => unreachable!("all paths from an ordinary Prefab start with a position"),
    })?;
    let (mut info, template) = project(index, parent, authored, &children)?;
    info.dependencies = dependencies;
    info.depth = height;
    Ok((info, template))
}

pub(crate) fn resolve_base(index: &PrefabAssetIndex, source: &PrefabSourceRef, base: &PrefabSourceRef, replacement: Replacement<'_>)
    -> Result<(Resolved, Dependencies), GraphError>
{
    let (mut resolved, dependencies, _) = walk(index, source, base_edge(base), replacement)?;
    let location = index.resolve_strict(base.guid, &base.path).map_err(|error| GraphError::Base(index_failure(error)))?;
    Ok((resolved.remove(&location.relative).expect("resolved direct base"), dependencies))
}

fn walk(index: &PrefabAssetIndex, root: &PrefabSourceRef, edges: Edges, replacement: Replacement<'_>)
    -> Result<(HashMap<String, Resolved>, Dependencies, usize), GraphError>
{
    use NestedPrefabFailure::*;
    let mut stack = vec![Pending { source: root.clone(), document: None, edges, position: None, is_placement: false, height: 0 }];
    let mut resolved = HashMap::<String, Resolved>::new();
    let mut dependencies = Dependencies::new();
    loop {
        let Some((slot, child)) = stack.last_mut().unwrap().edges.next() else {
            let Pending { source, document, position, is_placement, height, .. } = stack.pop().unwrap();
            let Some(document) = document else { return Ok((resolved, dependencies, height)); };
            let issue = |reason| failure(&position, reason);
            let (template, nested, bases) = match document {
                Document::Prefab(authored) if !has_links(&authored) => (authored, None, Arc::default()),
                Document::Prefab(authored) => {
                    let (info, template) = project(index, &source, authored, &resolved).map_err(GraphError::Nested)?;
                    (template, Some(Arc::new(info)), Arc::default())
                }
                Document::Variant(document) => {
                    let base = index.resolve_strict(document.base.guid, &document.base.path).map_err(|error| issue(index_failure(error)))?;
                    let inherited = &resolved[&base.relative];
                    let materialized = document.materialize(&inherited.template).map_err(|error| issue(Corrupt(format!("{}: {error}", source.path))))?;
                    let bases = std::iter::once(PrefabSourceRef::from(base)).chain(inherited.bases.iter().cloned()).collect::<Arc<[_]>>();
                    (materialized.template, inherited.nested.clone(), bases)
                }
            };
            let item = Resolved { template, nested, bases, height };
            if is_placement { item.check_placement().map_err(issue)?; }
            let outer = stack.last_mut().expect("dependency has a parent");
            outer.height = outer.height.max(height + 1);
            resolved.insert(source.path, item);
            continue;
        };
        let outer = stack.last().unwrap();
        let position = slot.map(|id| (outer.source.clone(), id, child.clone())).or_else(|| outer.position.clone());
        let issue = |reason| failure(&position, reason);
        if slot.is_some() && child.path.is_empty() { return Err(issue(InvalidPath("nested source requires a project-relative path hint".into()))); }
        let location = index.resolve_strict(child.guid, &child.path).map_err(|error| issue(index_failure(error)))?;
        if slot.is_some() && (child.guid.is_none() || location.guid.is_none()) { return Err(issue(Mapping("nested source requires a GUID".into()))); }
        let source = PrefabSourceRef::from(location);
        if stack.iter().any(|item| same_identity(&item.source, &source)) {
            return Err(issue(Cycle(stack.iter().map(|item| item.source.clone()).chain(std::iter::once(source)).collect())));
        }
        let cached = resolved.get(&location.relative);
        // A completed subtree can occur again below a deeper diamond branch.
        if stack.len() + cached.map_or(0, |item| item.height) > MAX_NESTED_DEPTH { return Err(issue(Depth)); }
        if let Some(item) = cached {
            if slot.is_some() { item.check_placement().map_err(issue)?; }
            let frame = stack.last_mut().unwrap();
            frame.height = frame.height.max(item.height + 1);
            continue;
        }
        let revision = match replacement {
            Some((target, revision)) if target == location => revision.clone(),
            _ => read(location).map_err(&issue)?,
        };
        let document = decode(&revision).map_err(issue)?;
        let edges = match &document {
            Document::Prefab(authored) => positions(authored),
            Document::Variant(variant) => base_edge(&variant.base),
        };
        dependencies.insert(location.relative.clone(), (location.clone(), revision));
        stack.push(Pending { source, document: Some(document), edges, position, is_placement: slot.is_some(), height: 0 });
    }
}
