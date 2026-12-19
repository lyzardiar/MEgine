use super::{Dialog, State};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Plan {
    pub root: PathBuf,
    pub engine: PathBuf,
    pub entry: String,
    session: (u64, u64),
}

// Must match the release payload in tools/creator-link/launch-project.cjs.
// A preview offers linking only to the same extension it was built with.
const PAYLOAD: &[(&str, &[u8])] = &[
    (
        "main.js",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/main.js"
        )),
    ),
    (
        "package.json",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/package.json"
        )),
    ),
    (
        "server.cjs",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/server.cjs"
        )),
    ),
    (
        "document.cjs",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/document.cjs"
        )),
    ),
    (
        "play.cjs",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/play.cjs"
        )),
    ),
    (
        "script-changes.cjs",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/script-changes.cjs"
        )),
    ),
    (
        "preview-record.cjs",
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/creator-link/preview-record.cjs"
        )),
    ),
];

fn extension_matches_release(root: &Path) -> bool {
    let extensions = root.join("extensions");
    let target = extensions.join("mengine-link");
    // Check the ordinary directory chain before reading any extension bytes.
    let Ok(_pins) = [root, extensions.as_path(), target.as_path()]
        .into_iter()
        .map(|path| me_project::pin_plain_directory(path))
        .collect::<std::io::Result<Vec<_>>>()
    else {
        return false;
    };
    let Ok(entries) = fs::read_dir(&target) else {
        return false;
    };
    let Ok(entries) = entries.collect::<std::io::Result<Vec<_>>>() else {
        return false;
    };
    if entries.len() != PAYLOAD.len() {
        return false;
    }
    PAYLOAD.iter().all(|(name, expected)| {
        let Ok(file) = me_project::open_plain_file(&target.join(name), false, false) else {
            return false;
        };
        let mut actual = Vec::new();
        file.take(expected.len() as u64 + 1)
            .read_to_end(&mut actual)
            .is_ok()
            && actual == *expected
    })
}

impl State {
    pub(super) fn read_only_link_plan(&self) -> Result<Plan, String> {
        if !cfg!(windows) {
            return Err("Creator Link is available on Windows.".into());
        }
        if self.link.is_some() || self.registry.busy() {
            return Err("Wait for the current project operation to finish.".into());
        }
        let session = self.session().ok_or("Open a Creator project first.")?;
        if session
            .probe()
            .declaration
            .is_none_or(|adapter| adapter.id != "cocos.creator")
        {
            return Err("Open a Cocos Creator 3.8.5 project first.".into());
        }
        let scene = self
            .scene()
            .filter(|scene| {
                Some(&scene.id) == self.explicit_link_scene.as_ref()
                    && scene.path.ends_with(".scene")
            })
            .ok_or("Open the scene you want to run (double-click a .scene in Project).")?;
        if session.stale || !self.registry.linked_document_matches(&scene.path) {
            return Err("The saved scene changed. Refresh the project before linking.".into());
        }
        let engine = self
            .registry
            .creator_engine()
            .ok_or("Specify a trusted Creator installation with --creator-engine.")?;
        if engine.canonicalize().as_deref().ok() != Some(engine)
            || me_project::open_plain_file(&engine.join("CocosCreator.exe"), false, false).is_err()
        {
            return Err("The specified Creator installation is unavailable. Reopen with a trusted installation.".into());
        }
        if session.root.canonicalize().as_ref().ok() != Some(&session.root)
            || !extension_matches_release(&session.root)
        {
            return Err(
                "MEngine Link is missing or differs from this release. Use the trusted launcher."
                    .into(),
            );
        }
        Ok(Plan {
            root: session.root.clone(),
            engine: engine.to_owned(),
            entry: scene.path.clone(),
            session: (session.id, session.generation),
        })
    }

    pub(super) fn show_read_only_link(&mut self) {
        if self.dialog.is_none() && self.link.is_none() {
            let plan = self.read_only_link_plan();
            if let Err(reason) = &plan {
                tracing::warn!(target: "me_editor::creator_link", %reason, "Cannot start Creator Link from preview");
            } else {
                tracing::debug!(target: "me_editor::creator_link", "Awaiting confirmation to open Creator");
            }
            self.show(Dialog::CreatorLink(plan), "ExternalCancel");
        }
    }

    pub(super) fn confirm_read_only_link(&mut self) {
        let Some(Dialog::CreatorLink(Ok(confirmed))) = &self.dialog else {
            return;
        };
        // Revalidate on the explicit confirmation, including the same project,
        // scene and session generation displayed in the prompt.
        match self.read_only_link_plan() {
            Ok(plan) if plan == *confirmed => {
                match self.enable_creator_link(plan.root, plan.engine, plan.entry, false) {
                    Ok(()) => {
                        tracing::info!(target: "me_editor::creator_link", "Creator Link confirmed in preview");
                        self.dialog = None;
                        self.focus("LinkConnect");
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Ok(_) => self.show(Dialog::CreatorLink(Err("The project selection changed. Close this prompt and choose Link & Edit again.".into())), "ExternalCancel"),
            Err(reason) => self.show(Dialog::CreatorLink(Err(reason)), "ExternalCancel"),
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::external_project_ui::Registry;
    use std::time::{Duration, Instant};

    #[test]
    fn explicit_scene_and_unchanged_release_are_required_before_enabling_link() {
        let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = sandbox.path().join("project");
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"name":"Test","creator":{"version":"3.8.5"}}"#,
        )
        .unwrap();
        let scene = "assets/Start.scene";
        fs::write(root.join(scene), r#"[{"__type__":"cc.SceneAsset","scene":{"__id__":1}},{"__type__":"cc.Scene","_name":"Start"}]"#).unwrap();
        let engine = sandbox.path().join("engine");
        let engine_root = engine.join("resources/resources/3d/engine");
        fs::create_dir_all(engine_root.join("editor/assets")).unwrap();
        fs::write(
            engine_root.join("package.json"),
            r#"{"name":"cocos-creator","version":"3.8.5"}"#,
        )
        .unwrap();
        // A non-executable fixture. The test never polls after confirming Link.
        fs::write(engine.join("CocosCreator.exe"), []).unwrap();
        let extension = root.join("extensions/mengine-link");
        fs::create_dir_all(&extension).unwrap();
        for (name, bytes) in PAYLOAD {
            fs::write(extension.join(name), bytes).unwrap();
        }

        let mut registry = Registry::memory();
        registry.set_enabled("cocos.creator", true).unwrap();
        registry.set_creator_engine(&engine).unwrap();
        let mut state = State::with_registry(registry);
        state.registry.start_with(root.clone(), "cocos.creator");
        let deadline = Instant::now() + Duration::from_secs(10);
        while state.registry.busy() {
            state.poll();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }

        // A single-scene preview is opened automatically, but isn't an explicit
        // choice of a start scene. Invoking Confirm without a valid prompt is inert.
        assert_eq!(state.scene().unwrap().path, scene);
        assert!(state.explicit_link_scene.is_none());
        state.confirm_read_only_link();
        assert!(state.link.is_none());
        state.show_read_only_link();
        assert!(matches!(state.dialog, Some(Dialog::CreatorLink(Err(_)))));
        assert_eq!(state.focus, "ExternalCancel");
        state.cancel_dialog();
        state.open_scene_path(scene.into());
        assert!(state.read_only_link_plan().is_ok());

        state.show_read_only_link();
        assert!(matches!(state.dialog, Some(Dialog::CreatorLink(Ok(_)))));
        assert_eq!(state.focus, "ExternalCancel");
        state.cancel_dialog();
        assert!(state.link.is_none());

        // Changed or additional extension files may not be trusted implicitly.
        state.show_read_only_link();
        fs::write(extension.join("unexpected.js"), b"extra").unwrap();
        state.confirm_read_only_link();
        assert!(state.link.is_none());
        assert!(matches!(state.dialog, Some(Dialog::CreatorLink(Err(_)))));
        fs::remove_file(extension.join("unexpected.js")).unwrap();
        fs::write(extension.join(PAYLOAD[0].0), b"different").unwrap();
        assert!(state.read_only_link_plan().is_err());
        fs::write(extension.join(PAYLOAD[0].0), PAYLOAD[0].1).unwrap();

        state.cancel_dialog();
        state.show_read_only_link();
        state.confirm_read_only_link();
        assert!(state.link.is_some());
        assert!(!state.link_busy());
        assert!(state.dialog.is_none());
    }
}
