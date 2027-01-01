use super::{AssetGuid, Field, FileState, Settings};
use me_asset::{ScriptAssetIndex, ScriptExecutionOrder};
use me_project::script_order::{ProjectScriptOrder, SCRIPT_ORDER_PATH, ScriptLifecycleStage, ScriptOrderEntry};
use std::{collections::BTreeMap, path::Path};

pub(super) struct Choice {
    guid: AssetGuid,
    pub path: String,
    pub missing: bool,
    search: String,
    pub(super) original: Option<i32>,
    original_stages: BTreeMap<ScriptLifecycleStage, i32>,
}

#[derive(Default)]
pub(super) struct Scripts {
    pub file: FileState<ProjectScriptOrder>,
    rows: Vec<Choice>,
    matches: Vec<usize>,
    position: usize,
    pub(super) stage: Option<ScriptLifecycleStage>,
    changes: BTreeMap<AssetGuid, String>,
    stage_changes: BTreeMap<(AssetGuid, ScriptLifecycleStage), String>,
    initial_position: usize,
    priority_was_dirty: bool,
}

impl Scripts {
    pub fn current(&self) -> Option<&Choice> { self.matches.get(self.position).map(|&i| &self.rows[i]) }
    pub fn count(&self) -> usize { self.matches.len() }
    pub fn number(&self) -> usize { self.position + 1 }
    pub fn dirty(&self) -> bool { !self.changes.is_empty() || !self.stage_changes.is_empty() }

    fn load(root: &Path) -> Self {
        let mut file = FileState::load(root, SCRIPT_ORDER_PATH, ProjectScriptOrder::from_ron);
        let mut rows = Vec::new();
        let mut saved: BTreeMap<_, _> = file
            .saved
            .entries
            .iter()
            .map(|entry| (entry.guid, (entry.priority, entry.stage_priorities.clone())))
            .collect();
        match ScriptAssetIndex::scan(root) {
            Ok(index) => for (guid, path) in index.unique_scripts() {
                let (original, original_stages) = saved
                    .remove(&guid)
                    .map_or((None, BTreeMap::new()), |(p, s)| (Some(p), s));
                rows.push(Choice { guid, path: path.into(), missing: false, search: path.to_lowercase(), original, original_stages });
            },
            Err(error) => file.error = Some(error.to_string()),
        }
        for (guid, (priority, original_stages)) in saved {
            rows.push(Choice { guid, path: format!("Missing or duplicate · {guid}"), missing: true, search: guid.to_string(), original: Some(priority), original_stages });
        }
        rows.sort_by(|a, b| (!a.missing, a.original.is_none(), a.original, &a.path).cmp(&(!b.missing, b.original.is_none(), b.original, &b.path)));
        Self { file, matches: (0..rows.len()).collect(), rows, ..Default::default() }
    }

    fn value(&self) -> Result<ProjectScriptOrder, String> {
        let mut next = ProjectScriptOrder::default();
        for row in &self.rows {
            let priority = match self.changes.get(&row.guid) {
                Some(text) => {
                    let n = text.parse::<i32>().ok().filter(|_| text.len() <= 11)
                        .ok_or_else(|| format!("Enter a signed 32-bit integer for {}.", row.path))?;
                    (n != 0).then_some(n)
                }
                None => row.original,
            };
            let mut stage_priorities = row.original_stages.clone();
            for (&(guid, stage), text) in &self.stage_changes {
                if guid != row.guid { continue; }
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    stage_priorities.remove(&stage);
                } else {
                    let n = trimmed.parse::<i32>().ok().filter(|_| trimmed.len() <= 11)
                        .ok_or_else(|| format!("Enter a signed 32-bit integer for {} ({stage:?}).", row.path))?;
                    stage_priorities.insert(stage, n);
                }
            }
            let effective_priority = priority.unwrap_or(0);
            if priority.is_some() || !stage_priorities.is_empty() {
                next.entries.push(ScriptOrderEntry {
                    guid: row.guid,
                    priority: effective_priority,
                    stage_priorities,
                });
            }
        }
        next.entries.sort_by_key(|e| (e.priority, e.guid));
        Ok(next)
    }
}

impl Settings {
    pub(super) fn load_scripts(&mut self, selected: Option<&Path>) {
        let previous_stage = self.scripts.stage;
        self.scripts = Scripts::load(&self.root);
        self.scripts.stage = previous_stage;
        self.text[Field::Search as usize].clear();
        if let Some(path) = selected.and_then(|p| p.strip_prefix(&self.root).ok())
            && let Some(index) = self.scripts.rows.iter().position(|row| !row.missing && Path::new(&row.path) == path)
        { self.scripts.position = index; }
        self.show_priority();
    }

    pub(super) fn set_script_stage(&mut self, id: &str) {
        self.scripts.stage = match id {
            "Awake" => Some(ScriptLifecycleStage::Awake),
            "OnEnable" => Some(ScriptLifecycleStage::OnEnable),
            "Start" => Some(ScriptLifecycleStage::Start),
            "FixedUpdate" => Some(ScriptLifecycleStage::FixedUpdate),
            "Update" => Some(ScriptLifecycleStage::Update),
            "LateUpdate" => Some(ScriptLifecycleStage::LateUpdate),
            _ => None,
        };
        self.show_priority();
    }

    pub(super) fn reset_script_priority(&mut self) {
        if self.scripts.stage.is_some() {
            self.text[Field::Priority as usize].clear();
        } else {
            self.text[Field::Priority as usize] = "0".into();
        }
        self.edit_script_field(Field::Priority);
    }

    fn show_priority(&mut self) {
        let stage = self.scripts.stage;
        self.text[Field::Priority as usize] = self.scripts.current().map(|row| match stage {
            None => self.scripts.changes.get(&row.guid).cloned().unwrap_or_else(|| row.original.unwrap_or(0).to_string()),
            Some(st) => self.scripts.stage_changes.get(&(row.guid, st)).cloned()
                .unwrap_or_else(|| row.original_stages.get(&st).map(i32::to_string).unwrap_or_default()),
        }).unwrap_or_default();
    }

    pub(super) fn begin_script_edit(&mut self, field: Field) {
        match field {
            Field::Search => self.scripts.initial_position = self.scripts.position,
            Field::Priority => self.scripts.priority_was_dirty = self.scripts.current().is_some_and(|row| match self.scripts.stage {
                None => self.scripts.changes.contains_key(&row.guid),
                Some(st) => self.scripts.stage_changes.contains_key(&(row.guid, st)),
            }),
            _ => {}
        }
    }

    pub(super) fn cancel_script_edit(&mut self, field: Field) {
        match field {
            Field::Search => {
                self.edit_script_field(field);
                self.scripts.position = self.scripts.initial_position;
                self.show_priority();
            }
            Field::Priority if !self.scripts.priority_was_dirty => {
                if let Some(guid) = self.scripts.current().map(|row| row.guid) {
                    match self.scripts.stage {
                        None => { self.scripts.changes.remove(&guid); }
                        Some(st) => { self.scripts.stage_changes.remove(&(guid, st)); }
                    }
                }
            }
            _ => self.edit_script_field(field),
        }
    }

    pub(super) fn edit_script_field(&mut self, field: Field) {
        match field {
            Field::Search => {
                let filter = self.text[field as usize].trim().to_lowercase();
                self.scripts.matches = self.scripts.rows.iter().enumerate().filter_map(|(i, row)| row.search.contains(&filter).then_some(i)).collect();
                self.scripts.position = 0;
                self.show_priority();
            }
            Field::Priority => {
                let Some(row) = self.scripts.current() else { return; };
                let guid = row.guid;
                let text = &self.text[field as usize];
                match self.scripts.stage {
                    None => {
                        if text == &row.original.unwrap_or(0).to_string() && row.original != Some(0) {
                            self.scripts.changes.remove(&guid);
                        } else {
                            self.scripts.changes.insert(guid, text.clone());
                        }
                    }
                    Some(st) => {
                        let orig = row.original_stages.get(&st).map(i32::to_string).unwrap_or_default();
                        if text == &orig {
                            self.scripts.stage_changes.remove(&(guid, st));
                        } else {
                            self.scripts.stage_changes.insert((guid, st), text.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn step_script(&mut self, forward: bool) {
        let count = self.scripts.count();
        if count == 0 { return; }
        self.scripts.position = (self.scripts.position + if forward { 1 } else { count - 1 }) % count;
        self.show_priority();
    }

    pub(super) fn save_scripts(&mut self) -> Result<(), String> {
        let next = self.scripts.value()?;
        ScriptExecutionOrder::resolve(&self.root, &next).map_err(|e| e.to_string())?;
        self.scripts.file.apply(&self.root, SCRIPT_ORDER_PATH, next)?;
        let guid = self.scripts.current().map(|row| row.guid);
        let filter = self.text[Field::Search as usize].clone();
        self.load_scripts(None);
        self.text[Field::Search as usize] = filter;
        self.edit_script_field(Field::Search);
        if let Some(position) = self.scripts.matches.iter().position(|&i| Some(self.scripts.rows[i].guid) == guid) {
            self.scripts.position = position;
            self.show_priority();
        }
        Ok(())
    }
}
