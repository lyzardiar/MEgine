use super::{Editor, Result, require};
use me_scene::SceneAsset;
use serde_json::{Value, json};
use std::{collections::HashMap, fs, io::Write, path::{Path, PathBuf}, process::{Command, Stdio}};

#[derive(PartialEq)]
pub(super) struct Pair {
    pub source: Vec<u8>,
    pub meta: Vec<u8>,
}

impl Pair {
    pub fn read(path: &Path) -> Result<Self> {
        Ok(Self { source: fs::read(path)?, meta: fs::read(me_asset::AssetMeta::sidecar_path(path))? })
    }

    pub fn restore(&self, path: &Path) -> Result {
        fs::write(path, &self.source)?;
        fs::write(me_asset::AssetMeta::sidecar_path(path), &self.meta)?;
        Ok(())
    }
}

pub(super) struct Snapshot {
    pub pair: Pair,
    pub scene: SceneAsset,
    pub history: Value,
    pub inventory: Vec<String>,
}

impl Snapshot {
    pub fn unchanged(&self, after: &Self) -> Result {
        require(self.pair == after.pair && self.scene == after.scene && self.history == after.history && self.inventory == after.inventory,
            "operation changed source/sidecar bytes, instance values/keys, file inventory, or scene history")
    }
}

pub(super) struct Observation {
    id: &'static str,
    pub path: PathBuf,
    pub entries: Vec<Value>,
    hashes: HashMap<blake3::Hash, String>,
}

impl Observation {
    pub fn new(id: &'static str, path: PathBuf) -> Self {
        Self { id, path, entries: Vec::new(), hashes: HashMap::new() }
    }

    pub fn relative(&self, editor: &Editor) -> Result<String> {
        Ok(self.path.strip_prefix(&editor.state.project_root)?.to_string_lossy().replace('\\', "/"))
    }

    pub fn capture(&mut self, editor: &mut Editor, step: &str) -> Result<Snapshot> {
        let pair = Pair::read(&self.path)?;
        let scene = editor.scene();
        let history = editor.history_receipt();
        let relative = self.relative(editor)?;
        let source_sha256 = self.digest(&pair.source)?;
        let sidecar_sha256 = self.digest(&pair.meta)?;
        let meta = me_asset::AssetMeta::read(&self.path, &relative, me_asset::ImporterKind::Prefab)?;
        let prefab: me_scene::PrefabAsset = ron::de::from_bytes(&pair.source)?;
        let mut inventory = Vec::new();
        for entry in fs::read_dir(self.path.parent().ok_or("source lacks parent")?)? {
            inventory.push(entry?.file_name().to_string_lossy().into_owned());
        }
        inventory.sort_unstable();
        let members = scene.entities.iter().filter(|row| row.prefab_link.is_some()).map(|row| json!({
            "id": row.stable_id, "root": row.prefab_link.as_ref().map(|link| link.instance_root_id),
            "source_id": row.prefab_link.as_ref().map(|link| link.source_entity_id),
            "keys": row.prefab_link.as_ref().map(|link| &link.overridden_fields), "name": row.name, "active": row.active,
            "translation": row.translation, "sprite": row.sprite, "light_2d": row.light_2d, "ui_canvas": row.ui_canvas,
        })).collect::<Vec<_>>();
        self.entries.push(json!({"step": step, "source": relative, "schema": prefab.schema_version, "guid": format!("{:?}", meta.guid),
            "source_sha256": source_sha256, "sidecar_sha256": sidecar_sha256, "members": members, "history": history,
            "focus": super::ui::focused(editor), "selected": editor.state.selected.and_then(|entity| me_scene::scene_record_id(&editor.app.world, entity)),
            "playing": editor.state.is_playing, "files": inventory}));
        Ok(Snapshot { pair, scene, history, inventory })
    }

    fn digest(&mut self, bytes: &[u8]) -> Result<String> {
        let key = blake3::hash(bytes);
        if let Some(known) = self.hashes.get(&key) { return Ok(known.clone()); }
        let digest = sha256(bytes)?;
        self.hashes.insert(key, digest.clone());
        Ok(digest)
    }

    pub fn finish(self) -> Value { json!({"id": self.id, "steps": self.entries}) }
}

fn sha256(bytes: &[u8]) -> Result<String> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut process = Command::new("powershell.exe");
        process.creation_flags(0x0800_0000).args(["-NoProfile", "-NonInteractive", "-Command",
            "$sha=[Security.Cryptography.SHA256]::Create(); try { [BitConverter]::ToString($sha.ComputeHash([Console]::OpenStandardInput())).Replace('-','') } finally { $sha.Dispose() }"]);
        process
    };
    #[cfg(not(windows))]
    let mut command = Command::new("sha256sum");
    let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    process.stdin.take().ok_or("SHA-256 utility stdin missing")?.write_all(bytes)?;
    let output = process.wait_with_output()?;
    require(output.status.success(), format!("SHA-256 utility error: {}", String::from_utf8_lossy(&output.stderr)))?;
    let digest = std::str::from_utf8(&output.stdout)?.split_ascii_whitespace().next().ok_or("SHA-256 utility returned no digest")?;
    require(digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()), "invalid SHA-256 output")?;
    Ok(digest.to_ascii_lowercase())
}
