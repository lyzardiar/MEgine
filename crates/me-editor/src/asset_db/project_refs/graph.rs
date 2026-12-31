//! One bounded, read-only snapshot. Each saved owner appears once per direction.
//! A GUID always takes precedence over a stale path, even after a file is replaced.
use me_base::AssetGuid;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

#[cfg(test)]
mod tests;

const MAX_EDGES: usize = 120_000;
const MAX_ISSUES: usize = 512;
const MAX_RESULTS: usize = 4_096;
const TEXT_BUDGET: usize = 24 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct Row {
    pub path: String,
    pub detail: String,
    pub depth: usize,
}

#[derive(Debug, Default)]
pub(super) struct Report {
    pub owners: Vec<Row>,
    pub dependencies: Vec<Row>,
    pub issues: Vec<Row>,
    pub problem_count: usize,
    pub documents: usize,
    pub slice_uses: Vec<super::slices::SavedUse>,
    pub checked: Option<std::time::Instant>,
}

impl Report {
    pub(super) fn issue(&mut self, path: &str, message: impl AsRef<str>) {
        self.problem_count += 1;
        if self.issues.len() < MAX_ISSUES {
            self.issues.push(Row { path: path.into(), detail: short(message.as_ref()), depth: 0 });
        }
    }
}

fn short(text: &str) -> String {
    let mut chars = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    let mut out: String = chars.by_ref().take(300).collect();
    if chars.next().is_some() { out.push('…'); }
    out
}

struct Edge {
    owner: usize,
    target: usize,
    label: String,
    slice: u32,
}

#[derive(Default)]
pub(super) struct Graph {
    pub report: Report,
    names: Vec<String>,
    files: HashMap<String, usize>,
    identities: HashMap<AssetGuid, Option<usize>>,
    edges: Vec<Edge>,
    budget: usize,
    truncated: bool,
    unresolved: HashSet<(usize, Option<AssetGuid>, String)>,
}

impl Graph {
    pub(super) fn insert(&mut self, path: String) -> usize {
        let key = self.names.len();
        self.names.push(path.clone());
        self.files.insert(path, key);
        key
    }

    pub(super) fn claim(&mut self, guid: AssetGuid, key: usize) {
        if let Some(first) = self.identities.insert(guid, Some(key)) {
            let other = first.map_or("another asset", |k| self.names[k].as_str());
            self.report.issue(&self.names[key], format!("Duplicate GUID {guid} · {other}"));
            self.identities.insert(guid, None);
        }
    }

    pub(super) fn orphan(&mut self, guid: AssetGuid, path: &str) {
        self.identities.insert(guid, None);
        self.report.issue(path, format!("Missing asset for sidecar · {guid}"));
    }

    pub(super) fn path(&self, id: usize) -> &str { &self.names[id] }

    pub(super) fn resolve(&self, guid: Option<AssetGuid>, hint: &str) -> Option<usize> {
        if let Some(guid) = guid {
            self.identities.get(&guid).copied().flatten()
        } else {
            let normalized = hint.replace('\\', "/");
            let normalized = normalized.strip_prefix("./").unwrap_or(&normalized);
            self.files.get(normalized).copied()
        }
    }

    pub(super) fn reference(&mut self, owner: usize, label: &str, guid: Option<AssetGuid>, hint: &str, slice: u32) {
        if self.truncated { return; }
        let guid = guid.filter(|id| !id.is_zero());
        if guid.is_none() && hint.is_empty() { return; }
        let Some(target) = self.resolve(guid, hint) else {
            // Repeated cells or animation keys can refer to the same absent sprite.
            if self.unresolved.len() >= MAX_ISSUES {
                self.report.problem_count += 1;
                return;
            }
            if self.unresolved.insert((owner, guid, short(hint))) {
                let id = guid.map_or_else(|| short(hint), |g| g.to_string());
                self.report.issue(&self.names[owner], format!("Unresolved {} · {id}", short(label)));
            }
            return;
        };
        if self.edges.len() >= MAX_EDGES || self.budget >= TEXT_BUDGET {
            self.truncated = true;
            self.report.issue(&self.names[owner], "Reference budget reached. Results are partial.");
            return;
        }
        let mut label = short(label);
        if slice != 0 { label.push_str(&format!(" #{slice}")); }
        self.budget += label.len();
        self.edges.push(Edge { owner, target, label, slice });
    }

    pub(super) fn finish(mut self, path: &str, slice: u32, folder: bool) -> Report {
        let mut roots = HashSet::new();
        if folder {
            for (index, name) in self.names.iter().enumerate() {
                if Path::new(name).starts_with(path) { roots.insert(index); }
            }
        } else if let Some(id) = self.files.get(path) {
            roots.insert(*id);
        }
        if roots.is_empty() {
            self.report.issue(path, "Selection is no longer present in this snapshot.");
            return self.report;
        }
        // Stable paths and fields give deterministic shortest paths, including cycles.
        self.edges.sort_by(|a, b| {
            (&self.names[a.owner], &self.names[a.target], &a.label)
                .cmp(&(&self.names[b.owner], &self.names[b.target], &b.label))
        });
        self.edges.dedup_by(|a, b| (a.owner, a.target, a.slice, &a.label) == (b.owner, b.target, b.slice, &b.label));
        self.report.owners = self.walk(&roots, true, slice, folder);
        self.report.dependencies = self.walk(&roots, false, 0, folder);
        self.report.issues.sort_by(|a, b| a.path.cmp(&b.path).then(a.detail.cmp(&b.detail)));
        self.report
    }

    fn walk(&mut self, roots: &HashSet<usize>, reverse: bool, slice: u32, folder: bool) -> Vec<Row> {
        let mut adjacency: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for (i, edge) in self.edges.iter().enumerate() {
            let (from, to) = if reverse { (edge.target, edge.owner) } else { (edge.owner, edge.target) };
            if roots.contains(&to) || (slice != 0 && roots.contains(&from) && edge.slice != slice) {
                continue;
            }
            adjacency.entry(from).or_default().push((to, i));
        }
        let mut starts: Vec<_> = roots.iter().copied().collect();
        starts.sort_by_key(|i| &self.names[*i]);
        let mut queue: VecDeque<_> = starts.into_iter().map(|i| (i, 0usize)).collect();
        let mut visited = HashMap::<usize, usize>::new();
        let mut rows = Vec::<Row>::new();
        let mut counts = Vec::<usize>::new();
        'walk: while let Some((from, depth)) = queue.pop_front() {
            let Some(neighbors) = adjacency.get(&from) else { continue; };
            for &(to, edge) in neighbors {
                if let Some(&index) = visited.get(&to) {
                    if depth == 0 { counts[index] += 1; }
                    continue;
                }
                if rows.len() == MAX_RESULTS {
                    self.report.issue("", "Result limit reached (4,096 assets per direction).");
                    break 'walk;
                }
                let label = &self.edges[edge].label;
                let detail = if depth > 0 || folder {
                    format!("{} · via {}", label, self.names[from])
                } else { label.clone() };
                visited.insert(to, rows.len());
                rows.push(Row { path: self.names[to].clone(), detail, depth: depth + 1 });
                counts.push(1);
                queue.push_back((to, depth + 1));
            }
        }
        for (row, count) in rows.iter_mut().zip(counts) {
            if count > 1 { row.detail.push_str(&format!(" (+{})", count - 1)); }
        }
        rows.sort_by(|a, b| a.depth.cmp(&b.depth).then(a.path.cmp(&b.path)));
        rows
    }
}
