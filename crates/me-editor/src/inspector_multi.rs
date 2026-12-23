//! Components common to all inspected GameObjects. Each field has a selection-aware action.
use super::*;
use crate::{insp_widgets::property_rows, inspector_actions::components, state::CompKind as Kind};

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, content: UiNodeId, width: f32) {
    let folded = |id| state.canvas_fields_folded.contains(id);
    let targets = state.inspected_entities();
    for (kind, fold, menu, closed, icon, tint) in [
        (Kind::MeshFilter, "Fold_MeshFilter", "CompMenu_MeshFilter", state.fold_mesh_filter, ic::HEXAGON, pk::IC_MESH),
        (Kind::MeshRenderer, "Fold_Mesh", "CompMenu_MeshRenderer", state.fold_mesh, ic::LAYERS, pk::IC_MODEL),
        (Kind::Material, "Fold_Material", "CompMenu_Material", state.fold_material, ic::CIRCLE, pk::PINK),
        (Kind::DirectionalLight, "Fold_Light", "CompMenu_DirLight", state.fold_light, ic::SUN, pk::IC_LIGHT),
        (Kind::PointLight, "Fold_PointLight", "CompMenu_PointLight", folded("Fold_PointLight"), ic::LIGHTBULB, pk::IC_LIGHT),
        (Kind::SpotLight, "Fold_SpotLight", "CompMenu_SpotLight", folded("Fold_SpotLight"), ic::LIGHTBULB, pk::IC_LIGHT),
        (Kind::Camera, "Fold_Camera", "CompMenu_Camera", state.fold_camera, ic::VIDEO, pk::IC_CAMERA),
        (Kind::RigidBody, "Fold_RigidBody", "CompMenu_RigidBody", state.fold_rigidbody, ic::BOX, pk::IC_PHYSICS),
        (Kind::Collider, "Fold_Collider", "CompMenu_Collider", state.fold_collider, ic::HEXAGON, pk::IC_PHYSICS),
        (Kind::RigidBody2D, "P2FoldBody", "P2BodyMenu", folded("P2FoldBody"), ic::SQUARE, pk::IC_PHYSICS),
        (Kind::Collider2D, "P2FoldCollider", "P2ColliderMenu", folded("P2FoldCollider"), ic::CIRCLE, pk::IC_PHYSICS),
        (Kind::Timeline, "Fold_Timeline", "CompMenu_Timeline", state.fold_timeline, ic::ACTIVITY, pk::IC_ANIM),
        (Kind::Animator, "Fold_Animator", "CompMenu_Animator", state.fold_animator, ic::GIT_BRANCH, pk::IC_ANIM),
        (Kind::AudioSource, "Fold_Audio", "CompMenu_AudioSrc", state.fold_audio, ic::MUSIC, pk::IC_AUDIO),
        (Kind::AudioListener, "Fold_AudioLst", "CompMenu_AudioLst", state.audio.fold_listener, ic::BELL, pk::IC_AUDIO),
    ] {
        if !targets.iter().all(|&e| components::exists(app, e, kind)) { continue; }
        let label = if width < 240.0 && kind == Kind::Animator { "Animator" } else { kind.label() };
        component_header(tree, state, content, fold, Some((icon, tint)), label, !closed, Some((menu, ic::MORE_VERTICAL)));
        if closed { continue; }
        let sec = section_body(tree, &format!("{fold}Body"));
        tree.add_child(content, sec);
        let enabled = targets.iter().all(|&e| components::editable(state, e, kind));
        for flag in components::FLAGS.iter().filter(|flag| flag.kind == kind) {
            let row = property_rows(tree, sec, &format!("{}Row", flag.id), flag.label, 20.0, 4.0).1;
            let value = header::common(state, app, flag.read).flatten();
            let control = checkbox_value(tree, flag.id, value, enabled);
            tree.add_child(row, control);
        }
        match kind {
            Kind::MeshFilter => {
                let mesh = header::common(state, app, |a, e| a.world.get::<MeshRenderer>(e).unwrap().mesh_id);
                summary(tree, sec, "MultiMesh", "Mesh", mesh.map(|id| resolve_mesh_meta(state, id).name));
            }
            Kind::PointLight => {
                let intensity = header::common(state, app, |a, e| a.world.get::<PointLight>(e).unwrap().intensity);
                summary(tree, sec, "MultiLight", "Intensity", intensity.map(|v| v.to_string()));
            }
            Kind::Animator => {
                let name = header::common(state, app, |a, e| a.world.get::<me_anim::AnimatorController>(e).unwrap().controller_name.as_str());
                summary(tree, sec, "MultiAnimator", "Controller", name.map(|s| if s.is_empty() { "None" } else { s }.into()));
            }
            _ => {}
        }
    }
}

fn summary(tree: &mut UiTree, sec: UiNodeId, id: &str, label: &str, value: Option<String>) {
    let row = property_rows(tree, sec, &format!("{id}Row"), label, 70.0, 4.0).1;
    let text = kit::text_grow(tree, id, value.as_deref().unwrap_or("—"), 12.0, pk::MUTED, FontKind::Sans);
    tree.add_child(row, text);
}
