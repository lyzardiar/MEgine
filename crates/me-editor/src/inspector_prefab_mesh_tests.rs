use super::{Inspector, Project, SCENE, SOURCE, fs, prefab_ops};
use crate::{inspector_panel::prefab::{apply, augment_component_entries}, state::{CompKind, OpenMenu}};
use me_render::MeshRenderer;
use me_scene::{PrefabAsset, format::SerializedMeshRenderer, prefab_diff::{PrefabMeshSection as Section, prefab_field_ids}};
use std::collections::BTreeSet;

fn source(editor: &Inspector) -> PrefabAsset {
    ron::from_str(&fs::read_to_string(editor.project.asset(SOURCE)).unwrap()).unwrap()
}

fn mesh(editor: &Inspector, id: u64) -> SerializedMeshRenderer {
    editor.app.world.get::<MeshRenderer>(editor.entity(id)).unwrap().into()
}

fn fixture() -> Inspector {
    let project = Project::stage();
    let path = project.asset(SOURCE);
    let mut prefab: PrefabAsset = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let renderer = MeshRenderer { mesh_id: 0, enabled: true, receive_shadows: true, metallic: 0.1, roughness: 0.5, ..Default::default() };
    prefab.entities[0].mesh = Some((&renderer).into());
    fs::write(path, ron::to_string(&prefab).unwrap()).unwrap();
    let mut editor = Inspector::open(project, SCENE);
    editor.select(100);
    assert_eq!(mesh(&editor, 100), mesh(&editor, 200));
    editor.field(100, "mesh.mesh_id", &2_u32);
    editor.field(100, "mesh.enabled", &false);
    editor.field(100, "mesh.receive_shadows", &false);
    editor.field(100, "mesh.metallic", &0.8_f32);
    editor.field(100, "mesh.roughness", &0.25_f32);
    editor.field(200, "mesh.mesh_id", &3_u32);
    editor.field(200, "mesh.metallic", &0.65_f32);
    editor
}

fn menu(editor: &mut Inspector, kind: CompKind) -> usize {
    crate::inspector_actions::components::set_context(&mut editor.state, kind);
    editor.state.open_menu = OpenMenu::CompContext;
    augment_component_entries(&editor.app, &editor.state, Vec::new()).len()
}

fn action(editor: &mut Inspector, name: &str) {
    assert!(prefab_ops::click(name, &mut editor.state, &mut editor.app));
}

#[test]
fn mesh_sections_partition_all_registered_fields_and_preview_only_their_overrides() {
    let mut editor = fixture();
    let mut keys: BTreeSet<_> = prefab_field_ids(&source(&editor).entities[0]).into_iter()
        .filter(|field| field.as_str().starts_with("mesh.")).map(|field| field.to_string()).collect();
    keys.insert("mesh_surface_shader".parse::<me_scene::prefab_diff::PrefabFieldId>().unwrap().to_string());
    let mut seen = BTreeSet::new();
    for (kind, section) in [(CompKind::MeshFilter, Section::Filter), (CompKind::MeshRenderer, Section::Renderer), (CompKind::Material, Section::Material)] {
        for &field in section.fields() { assert!(seen.insert(field.to_string())); }
        assert!(menu(&mut editor, kind) > 0);
        action(&mut editor, apply::COMPONENT);
        let preview = editor.state.prefab_ui.apply.session.as_ref().unwrap().preview.as_ref().unwrap();
        let selected: BTreeSet<_> = preview.items().iter().map(|item| item.field.as_str()).collect();
        let expected: BTreeSet<_> = section.fields().iter().copied().filter(|&key| editor.node(100).overridden_fields.contains(key)).collect();
        assert!(!expected.is_empty());
        assert_eq!(selected, expected);
        action(&mut editor, apply::CANCEL);
    }
    assert_eq!(seen, keys);
}

#[test]
fn material_revert_is_one_step_and_does_not_touch_filter_renderer_or_sibling() {
    let mut editor = fixture();
    let history = editor.undo_len();
    let before = mesh(&editor, 100);
    let sibling = mesh(&editor, 200);
    let old_keys = editor.node(100).overridden_fields.clone();
    let disk = fs::read(editor.project.asset(SOURCE)).unwrap();
    assert!(menu(&mut editor, CompKind::Material) > 0);
    action(&mut editor, "CompCtx_RevertComp");
    let after = SerializedMeshRenderer { metallic: 0.1, roughness: 0.5, ..before.clone() };
    assert_eq!(mesh(&editor, 100), after);
    assert_eq!(editor.undo_len(), history + 1);
    assert_eq!(menu(&mut editor, CompKind::Material), 0);
    action(&mut editor, "CompCtx_RevertComp");
    assert_eq!(editor.undo_len(), history + 1);
    let tree = editor.tree(350.0);
    let present = |id: &str| tree.iter().any(|(_, node)| node.name == id);
    assert!(present("Fold_MeshFilter::ovr_bar") && present("Fold_Mesh::ovr_bar"));
    assert!(!present("Fold_Material::ovr_bar") && !present("CompMenu_Mesh"));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(mesh(&editor, 100), before);
    assert_eq!(editor.node(100).overridden_fields, old_keys);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(mesh(&editor, 100), after);
    assert_eq!(mesh(&editor, 200), sibling);
    assert_eq!(fs::read(editor.project.asset(SOURCE)).unwrap(), disk);
}

#[test]
fn material_apply_with_history_writes_only_this_section_and_preserves_sibling_overrides() {
    let mut editor = fixture();
    let path = editor.project.asset(SOURCE);
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    let sidecar = fs::read(&meta).unwrap();
    let original = fs::read(&path).unwrap();
    let history = editor.undo_len();
    let left = mesh(&editor, 100);
    let right = mesh(&editor, 200);
    let left_keys = editor.node(100).overridden_fields.clone();
    let right_keys = editor.node(200).overridden_fields.clone();
    let mut expected = source(&editor).entities[0].mesh.clone().unwrap();
    expected.metallic = left.metallic;
    expected.roughness = left.roughness;
    menu(&mut editor, CompKind::Material);
    action(&mut editor, apply::COMPONENT);
    action(&mut editor, apply::CONFIRM);
    apply::finish_write(&mut editor.state, &mut editor.app);
    let check = |editor: &Inspector| {
        assert_eq!(source(editor).entities[0].mesh.as_ref(), Some(&expected));
        assert_eq!(mesh(editor, 100), left);
        assert_eq!(mesh(editor, 200), SerializedMeshRenderer { roughness: left.roughness, ..right.clone() });
        assert_eq!(editor.node(200).overridden_fields, right_keys);
        let mut keys = left_keys.clone();
        keys.remove("mesh.metallic");
        keys.remove("mesh.roughness");
        assert_eq!(editor.node(100).overridden_fields, keys);
        assert_eq!(fs::read(&meta).unwrap(), sidecar);
    };
    check(&editor);
    assert_eq!(editor.undo_len(), history + 1);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(editor.node(100).overridden_fields, left_keys);
    assert_eq!(mesh(&editor, 200), right);
    editor.state.redo(&mut editor.app).unwrap();
    check(&editor);
}

#[test]
fn stale_mesh_menu_cannot_retarget_another_instance_or_publish_after_a_sibling_edit() {
    let mut editor = fixture();
    let path = editor.project.asset(SOURCE);
    let original = fs::read(&path).unwrap();
    let right = mesh(&editor, 200);
    menu(&mut editor, CompKind::Material);
    editor.select(200);
    action(&mut editor, "CompCtx_RevertComp");
    assert_eq!(mesh(&editor, 200), right);
    editor.select(100);
    menu(&mut editor, CompKind::MeshFilter);
    action(&mut editor, apply::COMPONENT);
    editor.field(200, "mesh.roughness", &0.9_f32);
    action(&mut editor, apply::CONFIRM);
    apply::finish_write(&mut editor.state, &mut editor.app);
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(mesh(&editor, 200).roughness, 0.9);
    assert!(editor.node(100).overridden_fields.contains("mesh.mesh_id"));
}

#[test]
fn mesh_presence_is_not_a_material_or_filter_operation() {
    let mut editor = Inspector::new();
    editor.select(100);
    editor.field(100, "mesh", &SerializedMeshRenderer::from(&MeshRenderer::default()));
    assert!(editor.node(100).overridden_fields.contains("mesh"));
    for kind in [CompKind::MeshFilter, CompKind::Material] {
        assert_eq!(menu(&mut editor, kind), 0);
        action(&mut editor, "CompCtx_RemoveAddedComp");
        assert!(editor.app.world.get::<MeshRenderer>(editor.entity(100)).is_some());
    }
    assert!(menu(&mut editor, CompKind::MeshRenderer) > 0);
    action(&mut editor, "CompCtx_RemoveAddedComp");
    assert!(editor.app.world.get::<MeshRenderer>(editor.entity(100)).is_none());
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.node(100).overridden_fields.contains("mesh"));
}

#[test]
fn applying_the_same_value_does_not_clear_another_instances_explicit_override() {
    let mut editor = fixture();
    editor.field(200, "mesh.receive_shadows", &false);
    assert!(editor.node(200).overridden_fields.contains("mesh.receive_shadows"));
    menu(&mut editor, CompKind::MeshRenderer);
    action(&mut editor, apply::COMPONENT);
    action(&mut editor, apply::CONFIRM);
    apply::finish_write(&mut editor.state, &mut editor.app);
    assert!(!mesh(&editor, 200).enabled);
    assert!(editor.node(200).overridden_fields.contains("mesh.receive_shadows"));
    assert!(!editor.node(100).overridden_fields.contains("mesh.receive_shadows"));
    assert_eq!(mesh(&editor, 200).mesh_id, 3);
    assert_eq!(mesh(&editor, 200).metallic, 0.65);
}

#[test]
fn dynamic_occlusion_toggle_records_only_the_selected_prefab_override() {
    let mut editor = fixture();
    let before = editor.undo_len();
    assert!(crate::control_actions::handle_unity_command("MrDynOccToggle", &mut editor.state, &mut editor.app, None));
    assert_eq!(editor.undo_len(), before + 1);
    assert!(editor.node(100).overridden_fields.contains("mesh.dynamic_occlusion"));
    assert!(!mesh(&editor, 100).dynamic_occlusion);
    assert!(mesh(&editor, 200).dynamic_occlusion);
    editor.state.undo(&mut editor.app).unwrap();
    assert!(!editor.node(100).overridden_fields.contains("mesh.dynamic_occlusion"));
    assert!(mesh(&editor, 100).dynamic_occlusion);
}
