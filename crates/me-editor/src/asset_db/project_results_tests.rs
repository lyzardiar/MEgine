use super::*;
use std::{fs, rc::Rc};

#[test]
fn project_results_reuse_matches_and_invalidate_after_refresh() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit/project-query");
    fs::create_dir_all(&root).unwrap();
    let stage = me_project::StagingDir::new(&root.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir_all(assets.join("A")).unwrap();
    fs::create_dir_all(assets.join("B")).unwrap();
    for folder in ["A", "B"] {
        fs::write(assets.join(folder).join("ÉTOILE.mmat.ron"), "()").unwrap();
    }
    let mut state = EditorState::for_project(stage.path().to_owned(), assets.clone());
    state.refresh_assets();
    assert!(state.project_matches().is_none());
    state.open_folder(assets.join("A"));
    state.project_search = "étoile".into();
    let first = state.project_matches().unwrap();
    assert_eq!(first.len(), 1);
    assert!(Rc::ptr_eq(&first, &state.project_matches().unwrap()));
    assert_eq!(state.project_item(0).unwrap().path, state.asset_index[first[0]].path);
    state.project_favorite = Some(AssetFavorite::AllMaterials);
    let both = state.project_matches().unwrap();
    assert_eq!(both.len(), 2);
    state.project_type_filter = AssetTypeFilter::Models;
    assert!(state.project_matches().unwrap().is_empty());
    state.project_type_filter = AssetTypeFilter::Materials;
    assert_eq!(state.project_matches().unwrap().len(), 2);
    fs::write(assets.join("B/Étoile2.mmat.ron"), "()").unwrap();
    state.refresh_assets();
    assert_eq!(state.project_matches().unwrap().len(), 3);
    state.project_favorite = None;
    state.open_folder(assets.join("B"));
    assert_eq!(state.project_matches().unwrap().len(), 2);
    state.script_ui.project_scroll.set(Some(200.0));
    state.project_scroll = 300.0;
    state.reset_project_scroll();
    assert_eq!(state.project_scroll, 0.0);
    assert_eq!(state.script_ui.project_scroll.get(), None);
}
