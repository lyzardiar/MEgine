use super::{Dialog, State, view};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub(super) const PAGE_SIZE: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Plan {
    pub root: PathBuf,
    pub engine: PathBuf,
    pub entry: String,
    pub document: String,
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
    fn read_only_link_plan(&self, entry: Option<&str>) -> Result<Plan, String> {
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
        let document = self
            .scene()
            .filter(|doc| Some(&doc.id) == self.explicit_link_scene.as_ref())
            .ok_or("Choose a scene or prefab in Project first.")?;
        let entry = match entry {
            None if document.path.ends_with(".scene") => document.path.as_str(),
            Some(path) if document.path == path || document.path.ends_with(".prefab") => path,
            _ => return Err("Choose the scene you want to run.".into()),
        };
        if !self.start_scenes().any(|(_, path)| path == entry) {
            return Err("The selected start scene is unavailable. Refresh the project.".into());
        }
        if session.stale
            || !self.registry.linked_document_matches(entry)
            || (document.path != entry && !self.registry.linked_document_matches(&document.path))
        {
            return Err(
                "The saved document or start scene changed. Refresh before linking.".into(),
            );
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
            entry: entry.to_owned(),
            document: document.path.clone(),
            session: (session.id, session.generation),
        })
    }

    pub(super) fn show_read_only_link(&mut self) {
        if self.dialog.is_none() && self.link.is_none() {
            if self
                .scene()
                .is_some_and(|doc| doc.path.ends_with(".prefab"))
                && self.explicit_link_scene == self.selected_scene
                && self.start_scenes().next().is_some()
            {
                // Keep the selected prefab and its hierarchy while choosing a
                // different document as the game's entry point.
                self.show(Dialog::CreatorScenes { page: 0 }, "ExternalCancel");
                return;
            }
            let plan = self.read_only_link_plan(None);
            if let Err(reason) = &plan {
                tracing::warn!(target: "me_editor::creator_link", %reason, "Cannot start Creator Link from preview");
            } else {
                tracing::debug!(target: "me_editor::creator_link", "Awaiting confirmation to open Creator");
            }
            self.show(Dialog::CreatorLink(plan), "ExternalCancel");
        }
    }

    pub(super) fn creator_scene_page(&mut self, step: isize) {
        let Some(Dialog::CreatorScenes { page }) = self.dialog else {
            return;
        };
        let last = self.start_scenes().count().saturating_sub(1) / PAGE_SIZE;
        let next = page.saturating_add_signed(step).min(last);
        if page != next {
            self.show(Dialog::CreatorScenes { page: next }, "ExternalCancel");
        }
    }

    pub(super) fn start_scenes(&self) -> impl Iterator<Item = (usize, &str)> {
        view::scene_rows(self)
            .filter(|(_, s)| s.path.ends_with(".scene"))
            .map(|(i, s)| (i, s.path.as_str()))
    }

    pub(super) fn choose_creator_scene(&mut self, index: usize) {
        let Some(Dialog::CreatorScenes { page }) = self.dialog else {
            return;
        };
        let Some(plan) = self
            .start_scenes()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .find(|(i, _)| *i == index)
            .map(|(_, path)| self.read_only_link_plan(Some(path)))
        else {
            return;
        };
        self.show(Dialog::CreatorLink(plan), "ExternalCancel");
    }

    pub(super) fn confirm_read_only_link(&mut self) {
        let Some(Dialog::CreatorLink(Ok(confirmed))) = &self.dialog else {
            return;
        };
        // Revalidate on the explicit confirmation, including the same project,
        // scene and session generation displayed in the prompt.
        match self.read_only_link_plan(Some(&confirmed.entry)) {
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
        let prefab = "assets/Panel.prefab";
        fs::write(root.join(prefab), r#"[{"__type__":"cc.Prefab","data":{"__id__":1}},{"__type__":"cc.Node","_name":"Panel"}]"#).unwrap();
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
        assert!(state.read_only_link_plan(None).is_ok());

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
        assert!(state.read_only_link_plan(None).is_err());
        fs::write(extension.join(PAYLOAD[0].0), PAYLOAD[0].1).unwrap();

        state.cancel_dialog();
        state.open_scene_path(prefab.into());
        while state.registry.busy() {
            state.poll();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.scene().unwrap().path, prefab);
        assert!(state.read_only_link_plan(None).is_err());
        assert!(state.read_only_link_plan(Some(prefab)).is_err());
        state.show_read_only_link();
        assert!(matches!(
            state.dialog,
            Some(Dialog::CreatorScenes { page: 0 })
        ));
        state.choose_creator_scene(usize::MAX);
        state.confirm_read_only_link();
        assert!(state.link.is_none());
        let index = state.start_scenes().next().unwrap().0;
        state.choose_creator_scene(index);
        assert_eq!(state.focus, "ExternalCancel");
        assert!(
            matches!(&state.dialog, Some(Dialog::CreatorLink(Ok(plan))) if plan.entry == scene && plan.document == prefab)
        );
        assert!(state.link.is_none());
        state.cancel_dialog();
        assert_eq!(state.scene().unwrap().path, prefab);
        state.show_read_only_link();
        state.choose_creator_scene(index);
        state.confirm_read_only_link();
        assert_eq!(state.scene().unwrap().path, prefab);
        assert_eq!(state.link.as_ref().unwrap().entry, scene);
        assert!(!state.link_busy());
        assert!(state.dialog.is_none());
    }
}
