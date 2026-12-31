//! Project-wide navigation agent types persisted in `ProjectSettings/NavigationSettings.ron`.

pub use me_base::nav_types::{
    DEFAULT_NAV_AGENT_TYPE_ID, MAX_NAV_AGENT_TYPES, NavBakeSettings3D, NavMeshAgentType,
};

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

pub const NAVIGATION_SETTINGS_PATH: &str = "ProjectSettings/NavigationSettings.ron";
pub const NAVIGATION_SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectNavigationSettings {
    pub schema_version: u32,
    pub agent_types: Vec<NavMeshAgentType>,
}

impl Default for ProjectNavigationSettings {
    fn default() -> Self {
        Self {
            schema_version: NAVIGATION_SETTINGS_SCHEMA_VERSION,
            agent_types: vec![NavMeshAgentType::default_humanoid()],
        }
    }
}

fn invalid_nav_settings(message: impl Into<String>) -> crate::ProjectError {
    crate::ProjectError::at(
        "InvalidNavigationSettings",
        Path::new(NAVIGATION_SETTINGS_PATH),
        message.into(),
    )
}

impl ProjectNavigationSettings {
    pub fn validate(&self) -> crate::Result<()> {
        if self.schema_version != NAVIGATION_SETTINGS_SCHEMA_VERSION {
            return Err(invalid_nav_settings(format!(
                "expected schema_version {NAVIGATION_SETTINGS_SCHEMA_VERSION}"
            )));
        }
        if self.agent_types.is_empty() || self.agent_types.len() > MAX_NAV_AGENT_TYPES {
            return Err(invalid_nav_settings(format!(
                "agent_types must contain between 1 and {MAX_NAV_AGENT_TYPES} entries"
            )));
        }
        let mut seen_ids = HashSet::with_capacity(self.agent_types.len());
        let mut seen_names = HashSet::with_capacity(self.agent_types.len());
        let mut has_default = false;
        for agent_type in &self.agent_types {
            agent_type.validate().map_err(invalid_nav_settings)?;
            if agent_type.id == DEFAULT_NAV_AGENT_TYPE_ID {
                has_default = true;
            }
            if !seen_ids.insert(agent_type.id) {
                return Err(invalid_nav_settings(format!(
                    "duplicate agent type id {}",
                    agent_type.id
                )));
            }
            let normalized = agent_type.name.trim().to_lowercase();
            if !seen_names.insert(normalized) {
                return Err(invalid_nav_settings(format!(
                    "duplicate agent type name \"{}\"",
                    agent_type.name.trim()
                )));
            }
        }
        if !has_default {
            return Err(invalid_nav_settings(format!(
                "agent_types must include default agent type id {DEFAULT_NAV_AGENT_TYPE_ID}"
            )));
        }
        Ok(())
    }

    pub fn agent_type(&self, id: u32) -> Option<&NavMeshAgentType> {
        self.agent_types.iter().find(|entry| entry.id == id)
    }

    pub fn resolve_settings(&self, id: u32) -> NavBakeSettings3D {
        self.agent_type(id)
            .or_else(|| self.agent_type(DEFAULT_NAV_AGENT_TYPE_ID))
            .map_or_else(NavBakeSettings3D::default, |entry| entry.settings)
    }

    pub fn next_id(&self) -> u32 {
        let max_id = self.agent_types.iter().map(|entry| entry.id).max();
        if let Some(candidate) = max_id.and_then(|id| id.checked_add(1)) {
            return candidate;
        }
        let used: HashSet<u32> = self.agent_types.iter().map(|entry| entry.id).collect();
        (1..=u32::MAX)
            .find(|candidate| !used.contains(candidate))
            .expect("agent type count is bounded below u32::MAX")
    }

    pub fn add_agent_type(
        &mut self,
        name: String,
        settings: NavBakeSettings3D,
    ) -> crate::Result<u32> {
        if self.agent_types.len() >= MAX_NAV_AGENT_TYPES {
            return Err(invalid_nav_settings(format!(
                "cannot exceed {MAX_NAV_AGENT_TYPES} agent types"
            )));
        }
        let id = self.next_id();
        let entry = NavMeshAgentType { id, name, settings };
        entry.validate().map_err(invalid_nav_settings)?;
        let normalized = entry.name.trim().to_lowercase();
        if self
            .agent_types
            .iter()
            .any(|existing| existing.name.trim().to_lowercase() == normalized)
        {
            return Err(invalid_nav_settings(format!(
                "duplicate agent type name \"{}\"",
                entry.name.trim()
            )));
        }
        self.agent_types.push(entry);
        Ok(id)
    }

    pub fn remove_agent_type(&mut self, id: u32) -> crate::Result<()> {
        if id == DEFAULT_NAV_AGENT_TYPE_ID {
            return Err(invalid_nav_settings(format!(
                "cannot remove default agent type id {DEFAULT_NAV_AGENT_TYPE_ID}"
            )));
        }
        let Some(index) = self.agent_types.iter().position(|entry| entry.id == id) else {
            return Err(invalid_nav_settings(format!("agent type id {id} not found")));
        };
        self.agent_types.remove(index);
        Ok(())
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(bytes: &[u8]) -> crate::Result<Self> {
        let text = std::str::from_utf8(bytes).map_err(|err| invalid_nav_settings(err.to_string()))?;
        let settings: Self = ron::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|err| invalid_nav_settings(err.to_string()))?;
        settings.validate()?;
        Ok(settings)
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &Path) -> crate::Result<Self> {
        crate::player_settings::load_settings(
            root,
            NAVIGATION_SETTINGS_PATH,
            "ReadNavigationSettingsFailed",
            Self::from_ron,
        )
    }

    #[cfg(feature = "ron-format")]
    pub fn save(&self, root: &Path) -> crate::Result<()> {
        self.validate()?;
        let path = root.join(NAVIGATION_SETTINGS_PATH);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                crate::ProjectError::at("WriteNavigationSettingsFailed", parent, err)
            })?;
        }
        crate::atomic_ron(&path, self, true)
    }
}

#[cfg(feature = "ron-format")]
pub fn load_navigation_settings(project_root: &Path) -> crate::Result<ProjectNavigationSettings> {
    ProjectNavigationSettings::load(project_root)
}

#[cfg(feature = "ron-format")]
pub fn save_navigation_settings(
    project_root: &Path,
    settings: &ProjectNavigationSettings,
) -> crate::Result<()> {
    settings.save(project_root)
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    fn giant_settings() -> NavBakeSettings3D {
        NavBakeSettings3D {
            agent_radius: 1.5,
            agent_height: 4.0,
            max_slope_deg: 30.0,
            max_step_height: 0.8,
            cell_size: 0.4,
            cell_height: 0.2,
            ..Default::default()
        }
    }

    #[test]
    fn nav_settings_missing_file_returns_default_and_roundtrips_with_bom() {
        let dir = crate::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path();
        let loaded = load_navigation_settings(root).unwrap();
        assert_eq!(loaded, ProjectNavigationSettings::default());
        assert_eq!(loaded.agent_types.len(), 1);
        assert_eq!(loaded.agent_types[0], NavMeshAgentType::default_humanoid());
        assert!(!root.join("ProjectSettings").exists());

        let mut custom = loaded;
        let giant_id = custom.add_agent_type("Giant".into(), giant_settings()).unwrap();
        assert_eq!(giant_id, 1);
        save_navigation_settings(root, &custom).unwrap();
        assert_eq!(load_navigation_settings(root).unwrap(), custom);

        let path = root.join(NAVIGATION_SETTINGS_PATH);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("\u{feff}{text}")).unwrap();
        assert_eq!(load_navigation_settings(root).unwrap(), custom);

        assert_eq!(custom.resolve_settings(giant_id), giant_settings());
        assert_eq!(custom.resolve_settings(999), NavBakeSettings3D::default());
    }

    #[test]
    fn nav_settings_add_remove_duplicates_and_limit() {
        let mut settings = ProjectNavigationSettings::default();
        assert!(settings.remove_agent_type(DEFAULT_NAV_AGENT_TYPE_ID).is_err());
        assert!(settings.remove_agent_type(42).is_err());

        let id1 = settings.add_agent_type("Giant".into(), giant_settings()).unwrap();
        assert_eq!(id1, 1);
        assert!(settings.add_agent_type("  giant  ".into(), giant_settings()).is_err());
        assert!(settings.add_agent_type("HUMANoid".into(), giant_settings()).is_err());
        assert!(settings.add_agent_type("   ".into(), giant_settings()).is_err());

        settings.remove_agent_type(id1).unwrap();
        assert!(settings.agent_type(id1).is_none());
        let id_next = settings.add_agent_type("Flying".into(), giant_settings()).unwrap();
        assert_eq!(id_next, 1);

        while settings.agent_types.len() < MAX_NAV_AGENT_TYPES {
            let n = settings.agent_types.len();
            settings.add_agent_type(format!("Type{n}"), NavBakeSettings3D::default()).unwrap();
        }
        assert_eq!(settings.agent_types.len(), MAX_NAV_AGENT_TYPES);
        assert!(settings.add_agent_type("Overflow".into(), NavBakeSettings3D::default()).is_err());
        settings.validate().unwrap();
    }

    #[test]
    fn nav_settings_validation_rejects_invalid_configurations() {
        let base = ProjectNavigationSettings::default();
        assert!(ProjectNavigationSettings { schema_version: 2, ..base.clone() }.validate().is_err());
        assert!(ProjectNavigationSettings { agent_types: Vec::new(), ..base.clone() }.validate().is_err());

        let no_default = ProjectNavigationSettings {
            schema_version: 1,
            agent_types: vec![NavMeshAgentType { id: 1, name: "Giant".into(), settings: giant_settings() }],
        };
        assert!(no_default.validate().is_err());

        let dup_id = ProjectNavigationSettings {
            schema_version: 1,
            agent_types: vec![
                NavMeshAgentType::default_humanoid(),
                NavMeshAgentType { id: 0, name: "Other".into(), settings: giant_settings() },
            ],
        };
        assert!(dup_id.validate().is_err());

        let dup_name = ProjectNavigationSettings {
            schema_version: 1,
            agent_types: vec![
                NavMeshAgentType::default_humanoid(),
                NavMeshAgentType { id: 1, name: "humanoid".into(), settings: giant_settings() },
            ],
        };
        assert!(dup_name.validate().is_err());

        let mut too_many = vec![NavMeshAgentType::default_humanoid()];
        for i in 1..=MAX_NAV_AGENT_TYPES {
            too_many.push(NavMeshAgentType { id: i as u32, name: format!("T{i}"), settings: NavBakeSettings3D::default() });
        }
        assert!(ProjectNavigationSettings { schema_version: 1, agent_types: too_many }.validate().is_err());

        let bad_settings = ProjectNavigationSettings {
            schema_version: 1,
            agent_types: vec![
                NavMeshAgentType::default_humanoid(),
                NavMeshAgentType {
                    id: 1,
                    name: "Invalid".into(),
                    settings: NavBakeSettings3D { agent_radius: 0.0, ..Default::default() },
                },
            ],
        };
        assert!(bad_settings.validate().is_err());
        assert!(ProjectNavigationSettings::from_ron(b"(unknown_field:1)").is_err());
        assert!(ProjectNavigationSettings::from_ron(b"broken").is_err());
    }

    #[test]
    fn nav_settings_next_id_handles_u32_max() {
        let mut settings = ProjectNavigationSettings {
            schema_version: 1,
            agent_types: vec![
                NavMeshAgentType::default_humanoid(),
                NavMeshAgentType { id: u32::MAX, name: "MaxId".into(), settings: giant_settings() },
            ],
        };
        assert_eq!(settings.next_id(), 1);
        assert_eq!(settings.add_agent_type("Gap".into(), giant_settings()).unwrap(), 1);
    }
}
