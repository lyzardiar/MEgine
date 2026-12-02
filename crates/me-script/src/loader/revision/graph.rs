use super::{FileRead, ScriptReloadEntry, ScriptSourceSnapshot, canonical_source};
use me_asset::AssetMeta;
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

/// A request made by QuickJS after project-relative normalization.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ScriptDependencyEdge {
    pub importer: String,
    pub requested: String,
    pub resolved: Option<String>,
}

impl ScriptDependencyEdge {
    pub(super) fn target(&self) -> &str { self.resolved.as_deref().unwrap_or(&self.requested) }
}

/// Resolver records for a VM or an unevaluated source revision.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ScriptDependencyGraph(BTreeSet<ScriptDependencyEdge>);

impl ScriptDependencyGraph {
    pub fn edges(&self) -> impl Iterator<Item = &ScriptDependencyEdge> { self.0.iter() }

    pub(super) fn has_request(&self, importer: &str, requested: &str) -> bool {
        let first = ScriptDependencyEdge { importer: importer.into(), requested: requested.into(), resolved: None };
        self.0.range(first..).next().is_some_and(|edge| edge.importer == importer && edge.requested == requested)
    }

    pub(crate) fn record(&mut self, importer: &str, requested: &str, resolved: Option<&str>) {
        if let Some(resolved) = resolved {
            self.0.remove(&ScriptDependencyEdge { importer: importer.into(), requested: requested.into(), resolved: None });
            self.0.insert(ScriptDependencyEdge { importer: importer.into(), requested: requested.into(), resolved: Some(resolved.into()) });
        } else {
            self.0.insert(ScriptDependencyEdge { importer: importer.into(), requested: requested.into(), resolved: None });
        }
    }

    /// Merge graphs from live VM groups before preparing a new revision.
    pub fn extend(&mut self, other: &Self) { self.0.extend(other.0.iter().cloned()); }

    pub(super) fn reachable<'a>(&'a self, root: &'a str) -> BTreeSet<&'a str> {
        let mut outgoing = BTreeMap::<_, Vec<_>>::new();
        for edge in self.edges() { outgoing.entry(edge.importer.as_str()).or_default().push(edge.target()); }
        walk(&outgoing, root)
    }
}

/// One transaction. The caller includes every live slot whose identity is in `entries`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptReloadGroup {
    pub entries: BTreeSet<ScriptReloadEntry>,
    pub modules: BTreeSet<String>,
    pub stop_then_play: bool,
}

impl ScriptSourceSnapshot {
    /// Collect connected entries through the union of the prior, live and candidate
    /// resolver graphs. A moved GUID connects its old and new canonical module.
    pub fn affected_groups(&self, previous: &Self) -> Vec<ScriptReloadGroup> {
        let mut adjacent = BTreeMap::<&str, Vec<&str>>::new();
        let mut changed = BTreeSet::new();
        for (path, read) in &previous.inputs.files {
            if self.inputs.files.get(path).is_some_and(|candidate| candidate != read) { changed.insert(path.as_str()); }
        }
        for edge in previous.graph.0.symmetric_difference(&self.graph.0) {
            changed.insert(&edge.importer);
        }
        for graph in [&previous.graph, &self.active, &self.graph] {
            for edge in graph.edges() {
                connect(&mut adjacent, &edge.importer, edge.target());
                connect(&mut adjacent, &edge.requested, edge.target());
            }
        }
        for snapshot in [previous, self] {
            for (path, read) in &snapshot.inputs.files {
                if let FileRead::Bytes { canonical, .. } = read { connect(&mut adjacent, path, canonical); }
                if let Some(source) = path.strip_suffix(".meta") { connect(&mut adjacent, path, source); }
            }
        }

        let mut entries = BTreeMap::new();
        let mut changed_entries = BTreeSet::new();
        let all_components: BTreeSet<_> = previous.components.union(&self.components).collect();
        for entry in all_components.iter().copied().chain(previous.global.iter()).chain(self.global.iter()) {
            let old = previous.entry_module(entry);
            let new = self.entry_module(entry);
            if old != new || previous.components.contains(entry) != self.components.contains(entry)
                || previous.faults.get(entry) != self.faults.get(entry)
            {
                changed_entries.insert(entry);
            }
            if let Some((old, new)) = old.zip(new) { connect(&mut adjacent, old, new); }
            entries.insert(entry, new.or(old));
        }

        let mut visited = BTreeSet::new();
        let mut groups = Vec::new();
        for entry in all_components {
            if visited.contains(entry) { continue; }
            let paths = entries[entry].map_or_else(BTreeSet::new, |path| walk(&adjacent, path));
            let members: BTreeSet<_> = entries.iter().filter_map(|(&other, path)| {
                (entry == other || path.is_some_and(|path| paths.contains(path))).then_some(other)
            }).collect();
            visited.extend(members.iter().copied());
            if changed.is_disjoint(&paths) && changed_entries.is_disjoint(&members) { continue; }
            let stop_then_play = previous.global.iter().chain(self.global.iter()).any(|entry| members.contains(entry));
            let modules = paths.into_iter().filter(|path| me_asset::is_script_asset(Path::new(path))).map(str::to_owned).collect();
            groups.push(ScriptReloadGroup {
                entries: members.into_iter().filter(|entry| self.components.contains(*entry)).cloned().collect(),
                modules, stop_then_play,
            });
        }
        groups.retain(|group| !group.entries.is_empty());
        groups
    }

    /// A content key for suppressing duplicate failure feedback for this group.
    pub fn group_fingerprint(&self, group: &ScriptReloadGroup) -> [u8; 32] {
        let mut hash = blake3::Hasher::new();
        for entry in &group.entries {
            hash_part(&mut hash, format!("{entry:?}").as_bytes());
            if let Some(fault) = self.entry_fault(entry) { hash_part(&mut hash, fault.to_string().as_bytes()); }
        }
        for path in &group.modules {
            let sidecar = AssetMeta::sidecar_path(Path::new(path));
            for path in [path.as_str(), &sidecar.to_string_lossy()] {
                hash_part(&mut hash, path.as_bytes());
                match self.inputs.files.get(path) {
                    Some(FileRead::Bytes { canonical, bytes }) => {
                        hash.update(&[1]);
                        hash_part(&mut hash, canonical.as_bytes());
                        hash_part(&mut hash, bytes);
                    }
                    Some(FileRead::Unreadable(fault) | FileRead::Rejected(fault)) => {
                        hash.update(&[2]);
                        hash_part(&mut hash, fault.to_string().as_bytes());
                    }
                    Some(FileRead::Missing) | None => { hash.update(&[0]); }
                }
            }
        }
        *hash.finalize().as_bytes()
    }

    fn entry_module<'a>(&'a self, entry: &'a ScriptReloadEntry) -> Option<&'a str> {
        let path = match entry {
            ScriptReloadEntry::Guid(guid) => self.inputs.identities.get(guid)?.as_ref().ok()?,
            ScriptReloadEntry::Path(path) => path,
        };
        Some(canonical_source(&self.inputs, path).unwrap_or(path))
    }
}

fn connect<'a>(adjacent: &mut BTreeMap<&'a str, Vec<&'a str>>, left: &'a str, right: &'a str) {
    if left != right {
        adjacent.entry(left).or_default().push(right);
        adjacent.entry(right).or_default().push(left);
    }
}

fn walk<'a>(adjacent: &BTreeMap<&'a str, Vec<&'a str>>, root: &'a str) -> BTreeSet<&'a str> {
    let mut visited = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(path) = pending.pop() {
        if !visited.insert(path) { continue; }
        if let Some(neighbors) = adjacent.get(path) { pending.extend(neighbors); }
    }
    visited
}

fn hash_part(hash: &mut blake3::Hasher, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}
