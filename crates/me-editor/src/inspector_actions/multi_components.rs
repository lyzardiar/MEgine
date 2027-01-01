//! Component commands shared by the Inspector and the Component menu.
use crate::canvas_ops::edit_op;
use crate::inspector_canvas_control_actions::{self as controls, Control as Canvas};
use crate::inspector_standard_control_actions::{self as standard, Kind as Control};
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{CompKind as Kind, EditorState, OpenMenu, audio};
use me_anim::{AnimatorController, TimelinePlayer};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_physics::{Collider2D, Collider3D, RigidBody2D, RigidBody3D};
use me_render::{Camera3D, DecalProjector, DirectionalLight, Light2D, MeshRenderer, PointLight, SpotLight, SpriteRenderer};
use me_scene::{CanvasComponentEdit as Edit, MaterialMaps, SceneOp, SerializedAudioListener, SerializedAudioSource, TransactionBatch, UiButton, UiImage, UiText, UiTextOverflow};

#[path = "components/selection.rs"]
mod selection;
pub(crate) use selection::{FLAGS, add, filter_menu, multi_command, remove_reason, replace_reason, targets};

#[derive(Clone, PartialEq)]
pub(crate) enum Value {
    Transform(LocalTransform),
    Sprite(Box<SpriteRenderer>),
    Image(Box<UiImage>),
    RawImage(Box<me_scene::UiRawImage>),
    Text(Box<UiText>, Option<UiTextOverflow>),
    Button(Box<UiButton>),
    UiCanvas(me_scene::UiCanvas),
    CanvasScaler(me_scene::CanvasScaler),
    CanvasGroup(me_scene::CanvasGroup),
    UiMask(me_scene::UiMask),
    GraphicEffect(crate::inspector_graphic_effects::Effect),
    LayoutElement(me_scene::UiLayoutElement),
    LayoutGroup(me_scene::UiLayoutGroup),
    ContentSizeFitter(me_scene::ContentSizeFitter),
    AspectRatioFitter(me_scene::AspectRatioFitter),
    Mask(me_scene::RectMask2D),
    Scroll(me_scene::ScrollRect),
    Input(Box<me_scene::UiInputField>),
    Slider(Box<me_scene::UiSlider>),
    Scrollbar(me_scene::UiScrollbar),
    Toggle(Box<me_scene::UiToggle>),
    ToggleGroup(me_scene::UiToggleGroup),
    Dropdown(Box<me_scene::UiDropdown>),
    Mesh(MeshRenderer, MaterialMaps),
    Decal(Box<DecalProjector>),
    Directional(DirectionalLight),
    Point(PointLight),
    Spot(SpotLight),
    Light2D(Box<Light2D>),
    Camera(Camera3D),
    Body3D(RigidBody3D),
    Collider3D(Collider3D),
    CharacterController3D(me_physics::CharacterController3D),
    Body2D(RigidBody2D),
    Collider2D(Collider2D),
    AudioSource(Box<SerializedAudioSource>),
    AudioListener(SerializedAudioListener),
    Timeline(Box<TimelinePlayer>),
    Animator(Box<AnimatorController>),
}

pub(crate) fn timeline() -> TimelinePlayer { TimelinePlayer { duration: 4.0, looping: true, ..Default::default() } }

pub(super) fn default_animator(app: &App, entity: Entity) -> AnimatorController {
    let mut controller = AnimatorController::idle();
    // An explicitly empty Motion means Bind Pose. Keep the mesh's chosen clip on first attachment.
    if let Some(skin) = app.world.get::<me_render::SkinnedMesh3D>(entity) {
        controller.states[0].motion.clone_from(&skin.clip_name);
    }
    controller
}

impl Value {
    pub(super) fn read(app: &App, e: Entity, kind: Kind) -> Option<Self> {
        let world = &app.world;
        Some(match kind {
            Kind::Transform => Self::Transform(*world.get(e)?),
            Kind::Sprite => Self::Sprite(Box::new(world.get::<SpriteRenderer>(e)?.clone())),
            Kind::UiImage => Self::Image(Box::new(world.get::<UiImage>(e)?.clone())),
            Kind::UiRawImage => Self::RawImage(Box::new(world.get::<me_scene::UiRawImage>(e)?.clone())),
            Kind::UiText => Self::Text(Box::new(world.get::<UiText>(e)?.clone()), world.get::<UiTextOverflow>(e).copied()),
            Kind::UiButton => Self::Button(Box::new(world.get::<UiButton>(e)?.clone())),
            Kind::UiCanvas => Self::UiCanvas(*world.get(e)?),
            Kind::CanvasScaler => Self::CanvasScaler(*world.get(e)?),
            Kind::CanvasGroup => Self::CanvasGroup(*world.get(e)?),
            Kind::UiMask => Self::UiMask(*world.get(e)?),
            Kind::GraphicEffect(kind) => Self::GraphicEffect(kind.read(world, e)?),
            Kind::LayoutElement => Self::LayoutElement(*world.get(e)?),
            Kind::LayoutGroup => Self::LayoutGroup(*world.get(e)?),
            Kind::ContentSizeFitter => Self::ContentSizeFitter(*world.get(e)?),
            Kind::AspectRatioFitter => Self::AspectRatioFitter(*world.get(e)?),
            Kind::CanvasControl(Canvas::Mask) => Self::Mask(*world.get(e)?),
            Kind::CanvasControl(Canvas::Scroll) => Self::Scroll(*world.get(e)?),
            Kind::CanvasControl(Canvas::Input) => Self::Input(Box::new(world.get::<me_scene::UiInputField>(e)?.clone())),
            Kind::Standard(Control::Slider) => Self::Slider(Box::new(world.get::<me_scene::UiSlider>(e)?.clone())),
            Kind::Standard(Control::Scrollbar) => Self::Scrollbar(*world.get(e)?),
            Kind::Standard(Control::Toggle) => Self::Toggle(Box::new(world.get::<me_scene::UiToggle>(e)?.clone())),
            Kind::Standard(Control::ToggleGroup) => Self::ToggleGroup(*world.get(e)?),
            Kind::Standard(Control::Dropdown) => Self::Dropdown(Box::new(world.get::<me_scene::UiDropdown>(e)?.clone())),
            Kind::MeshFilter | Kind::MeshRenderer | Kind::Material => Self::Mesh(*world.get(e)?, world.get::<MaterialMaps>(e).cloned().unwrap_or_default()),
            Kind::Decal => Self::Decal(Box::new(world.get::<DecalProjector>(e)?.clone())),
            Kind::DirectionalLight => Self::Directional(*world.get(e)?),
            Kind::PointLight => Self::Point(*world.get(e)?),
            Kind::SpotLight => Self::Spot(*world.get(e)?),
            Kind::Light2D => Self::Light2D(Box::new(world.get::<Light2D>(e)?.clone())),
            Kind::Camera => Self::Camera(*world.get(e)?),
            Kind::RigidBody => Self::Body3D(*world.get(e)?),
            Kind::Collider => Self::Collider3D(*world.get(e)?),
            Kind::CharacterController3D => Self::CharacterController3D(*world.get(e)?),
            Kind::RigidBody2D => Self::Body2D(*world.get(e)?),
            Kind::Collider2D => Self::Collider2D(world.get::<Collider2D>(e)?.clone()),
            Kind::AudioSource => Self::AudioSource(Box::new(audio::actions::authored_source(app, e)?)),
            Kind::AudioListener => Self::AudioListener((*world.get::<me_audio::AudioListener>(e)?).into()),
            Kind::Timeline => Self::Timeline(Box::new(world.get::<TimelinePlayer>(e)?.clone())),
            Kind::Animator => Self::Animator(Box::new(world.get::<AnimatorController>(e)?.clone())),
            _ => return None,
        })
    }

    fn defaults(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::Transform => Self::Transform(LocalTransform::IDENTITY),
            Kind::Sprite => Self::Sprite(Box::default()),
            Kind::UiImage => Self::Image(Box::default()),
            Kind::UiRawImage => Self::RawImage(Box::default()),
            Kind::UiText => Self::Text(Box::default(), None),
            Kind::UiButton => Self::Button(Box::default()),
            Kind::UiCanvas => Self::UiCanvas(Default::default()),
            Kind::CanvasScaler => Self::CanvasScaler(Default::default()),
            Kind::CanvasGroup => Self::CanvasGroup(Default::default()),
            Kind::UiMask => Self::UiMask(Default::default()),
            Kind::GraphicEffect(kind) => Self::GraphicEffect(kind.default_value()),
            Kind::LayoutElement => Self::LayoutElement(Default::default()),
            Kind::LayoutGroup => Self::LayoutGroup(Default::default()),
            Kind::ContentSizeFitter => Self::ContentSizeFitter(Default::default()),
            Kind::AspectRatioFitter => Self::AspectRatioFitter(Default::default()),
            Kind::CanvasControl(Canvas::Mask) => Self::Mask(Default::default()),
            Kind::CanvasControl(Canvas::Scroll) => Self::Scroll(Default::default()),
            Kind::CanvasControl(Canvas::Input) => Self::Input(Box::default()),
            Kind::Standard(Control::Slider) => Self::Slider(Box::default()),
            Kind::Standard(Control::Scrollbar) => Self::Scrollbar(Default::default()),
            Kind::Standard(Control::Toggle) => Self::Toggle(Box::default()),
            Kind::Standard(Control::ToggleGroup) => Self::ToggleGroup(Default::default()),
            Kind::Standard(Control::Dropdown) => Self::Dropdown(Box::default()),
            Kind::MeshFilter | Kind::MeshRenderer | Kind::Material => Self::Mesh(Default::default(), MaterialMaps::default()),
            Kind::DirectionalLight => Self::Directional(Default::default()),
            Kind::PointLight => Self::Point(Default::default()),
            Kind::SpotLight => Self::Spot(Default::default()),
            Kind::Light2D => Self::Light2D(Box::default()),
            Kind::Camera => Self::Camera(Camera3D { active: false, ..Default::default() }),
            Kind::RigidBody => Self::Body3D(Default::default()),
            Kind::Collider => Self::Collider3D(Default::default()),
            Kind::CharacterController3D => Self::CharacterController3D(Default::default()),
            Kind::RigidBody2D => Self::Body2D(Default::default()),
            Kind::Collider2D => Self::Collider2D(Default::default()),
            Kind::AudioSource => Self::AudioSource(Box::default()),
            Kind::AudioListener => Self::AudioListener(Default::default()),
            Kind::Timeline => Self::Timeline(Box::new(timeline())),
            _ => return None,
        })
    }

    fn section(self, kind: Kind, app: &App, e: Entity) -> Self {
        if matches!(kind, Kind::Standard(_) | Kind::CanvasControl(_)) { return standard::selection::local_bindings(self, &app.world, e); }
        if let Self::UiCanvas(source) = self {
            let local = app.world.get::<me_scene::UiCanvas>(e).copied().unwrap_or_default();
            return Self::UiCanvas(me_scene::UiCanvas { camera_binding: local.camera_binding, first_selected: local.first_selected, ..source });
        }
        // The three Mesh sections share one ECS component. Only replace the visible section.
        let Self::Mesh(source, maps) = self else { return self; };
        let maps = if kind == Kind::Material { maps } else { app.world.get::<MaterialMaps>(e).cloned().unwrap_or_default() };
        let live = app.world.get::<MeshRenderer>(e).copied().unwrap_or_default();
        let with_renderer = |renderer: MeshRenderer, material| MeshRenderer {
            mesh_id: live.mesh_id, enabled: renderer.enabled, cast_shadows: renderer.cast_shadows,
            receive_shadows: renderer.receive_shadows, dynamic_occlusion: renderer.dynamic_occlusion, ..material
        };
        Self::Mesh(match kind {
            Kind::MeshFilter => MeshRenderer { mesh_id: source.mesh_id, ..live },
            Kind::MeshRenderer => with_renderer(source, live),
            Kind::Material => with_renderer(live, source),
            _ => live,
        }, maps)
    }

    pub(super) fn op(self, e: Entity) -> SceneOp {
        let edit = match self {
            Self::Transform(tr) => return SceneOp::SetTransform { entity_bits: e.to_bits(), translation: tr.translation, rotation: tr.rotation, scale: tr.scale },
            Self::Sprite(v) => Edit::Sprite(Some(*v)),
            Self::Image(v) => Edit::Image(Some(*v)),
            Self::RawImage(v) => Edit::RawImage(Some(*v)),
            Self::Text(v, _) => Edit::Text(Some(*v)),
            Self::Button(v) => Edit::Button(Some(*v)),
            Self::UiCanvas(v) => Edit::Canvas(Some(v)),
            Self::CanvasScaler(v) => Edit::Scaler(Some(v)),
            Self::CanvasGroup(v) => Edit::CanvasGroup(Some(v)),
            Self::UiMask(v) => Edit::UiMask(Some(v)),
            Self::GraphicEffect(v) => v.kind().edit(Some(v)),
            Self::LayoutElement(v) => Edit::LayoutElement(Some(v)),
            Self::LayoutGroup(v) => Edit::LayoutGroup(Some(v)),
            Self::ContentSizeFitter(v) => Edit::ContentSizeFitter(Some(v)),
            Self::AspectRatioFitter(v) => Edit::AspectRatioFitter(Some(v)),
            Self::Mask(v) => Edit::RectMask2D(Some(v)),
            Self::Scroll(v) => Edit::ScrollRect(Some(v)),
            Self::Input(v) => Edit::InputField(Some(*v)),
            Self::Slider(v) => Edit::Slider(Some(*v)),
            Self::Scrollbar(v) => Edit::Scrollbar(Some(v)),
            Self::Toggle(v) => Edit::Toggle(Some(*v)),
            Self::ToggleGroup(v) => Edit::ToggleGroup(Some(v)),
            Self::Dropdown(v) => Edit::Dropdown(Some(*v)),
            Self::Mesh(v, maps) => Edit::Mesh(Some(v), (!maps.is_empty()).then(|| Box::new(maps))),
            Self::Decal(decal) => return SceneOp::SetDecalProjector { entity_bits: e.to_bits(), decal: Some(decal) },
            Self::Directional(v) => Edit::DirectionalLight(Some(v)),
            Self::Point(v) => Edit::PointLight(Some(v)),
            Self::Spot(v) => Edit::SpotLight(Some(v)),
            Self::Light2D(v) => return SceneOp::UpdateLight2D { entity_bits: e.to_bits(), light: *v },
            Self::Camera(v) => Edit::Camera(Some(v)),
            Self::Body3D(body) => return SceneOp::SetRigidBody3D { entity_bits: e.to_bits(), body: Some(body) },
            Self::Collider3D(collider) => return SceneOp::SetCollider3D { entity_bits: e.to_bits(), collider: Some(collider) },
            Self::CharacterController3D(controller) => return SceneOp::SetCharacterController3D { entity_bits: e.to_bits(), controller: Some(controller) },
            Self::Body2D(body) => Edit::RigidBody2D(Some(body)),
            Self::Collider2D(collider) => Edit::Collider2D(Some(collider)),
            Self::AudioSource(value) => return SceneOp::SetAudioSource { entity_bits: e.to_bits(), value: Some(*value) },
            Self::AudioListener(value) => return SceneOp::SetAudioListenerState { entity_bits: e.to_bits(), value: Some(value) },
            Self::Timeline(v) => Edit::Timeline(Some(v)),
            Self::Animator(v) => Edit::Animator(Some(v)),
        };
        edit_op(e, edit)
    }
}

fn requires_rect(kind: Kind) -> bool {
    matches!(kind, Kind::UiCanvas | Kind::CanvasScaler | Kind::UiImage | Kind::UiRawImage | Kind::UiText | Kind::UiButton | Kind::CanvasGroup | Kind::UiMask | Kind::GraphicEffect(_) | Kind::LayoutElement | Kind::LayoutGroup | Kind::ContentSizeFitter | Kind::AspectRatioFitter | Kind::CanvasControl(_) | Kind::Standard(Control::Slider | Control::Scrollbar | Control::Toggle | Control::Dropdown))
}

pub(crate) fn supports(kind: Kind) -> bool {
    if matches!(kind, Kind::Standard(_)) { return true; }
    requires_rect(kind) || matches!(kind, Kind::Transform | Kind::Sprite | Kind::MeshFilter | Kind::MeshRenderer | Kind::Material | Kind::DirectionalLight | Kind::PointLight | Kind::SpotLight | Kind::Camera | Kind::RigidBody | Kind::Collider | Kind::CharacterController3D | Kind::RigidBody2D | Kind::Collider2D | Kind::AudioSource | Kind::AudioListener | Kind::Timeline | Kind::Animator)
}

pub(crate) fn exists(app: &App, e: Entity, kind: Kind) -> bool {
    match kind {
        Kind::Decal => app.world.get::<DecalProjector>(e).is_some(),
        Kind::Sprite => app.world.get::<SpriteRenderer>(e).is_some(),
        Kind::UiImage => app.world.get::<UiImage>(e).is_some(),
        Kind::UiRawImage => app.world.get::<me_scene::UiRawImage>(e).is_some(),
        Kind::UiText => app.world.get::<UiText>(e).is_some(),
        Kind::UiButton => app.world.get::<UiButton>(e).is_some(),
        Kind::UiCanvas => app.world.get::<me_scene::UiCanvas>(e).is_some(),
        Kind::CanvasScaler => app.world.get::<me_scene::CanvasScaler>(e).is_some(),
        Kind::CanvasGroup => app.world.get::<me_scene::CanvasGroup>(e).is_some(),
        Kind::UiMask => app.world.get::<me_scene::UiMask>(e).is_some(),
        Kind::GraphicEffect(kind) => kind.read(&app.world, e).is_some(),
        Kind::LayoutElement => app.world.get::<me_scene::UiLayoutElement>(e).is_some(),
        Kind::LayoutGroup => app.world.get::<me_scene::UiLayoutGroup>(e).is_some(),
        Kind::ContentSizeFitter => app.world.get::<me_scene::ContentSizeFitter>(e).is_some(),
        Kind::AspectRatioFitter => app.world.get::<me_scene::AspectRatioFitter>(e).is_some(),
        Kind::Standard(k) => k.present(&app.world, e),
        Kind::CanvasControl(k) => k.present(&app.world, e),
        Kind::MeshRenderer | Kind::MeshFilter | Kind::Material => app.world.get::<MeshRenderer>(e).is_some(),
        Kind::Camera => app.world.get::<Camera3D>(e).is_some(),
        Kind::RigidBody => app.world.get::<RigidBody3D>(e).is_some(),
        Kind::Collider => app.world.get::<Collider3D>(e).is_some(),
        Kind::CharacterController3D => app.world.get::<me_physics::CharacterController3D>(e).is_some(),
        Kind::RigidBody2D => app.world.get::<RigidBody2D>(e).is_some(),
        Kind::Collider2D => app.world.get::<Collider2D>(e).is_some(),
        Kind::AudioSource => app.world.get::<me_audio::AudioSource>(e).is_some(),
        Kind::AudioListener => app.world.get::<me_audio::AudioListener>(e).is_some(),
        Kind::DirectionalLight => app.world.get::<DirectionalLight>(e).is_some(),
        Kind::PointLight => app.world.get::<PointLight>(e).is_some(),
        Kind::SpotLight => app.world.get::<SpotLight>(e).is_some(),
        Kind::Light2D => app.world.get::<Light2D>(e).is_some(),
        Kind::Timeline => app.world.get::<TimelinePlayer>(e).is_some(),
        Kind::Animator => app.world.get::<AnimatorController>(e).is_some(),
        Kind::Transform => app.world.get::<LocalTransform>(e).is_some(),
        _ => false,
    }
}

const LIGHTS: [Kind; 3] = [Kind::DirectionalLight, Kind::PointLight, Kind::SpotLight];

pub(crate) fn editable(state: &EditorState, e: Entity, kind: Kind) -> bool {
    if state.locked_entities.contains(&e.to_bits()) { return false; }
    if !state.is_playing && !state.is_paused { return true; }
    if kind == Kind::AspectRatioFitter { return !state.is_paused && state.inspected_entities() == [e]; }
    !requires_rect(kind) && !matches!(kind, Kind::Standard(_) | Kind::Sprite | Kind::Decal | Kind::Light2D | Kind::RigidBody | Kind::Collider | Kind::CharacterController3D | Kind::RigidBody2D | Kind::Collider2D | Kind::AudioSource | Kind::AudioListener)
}

pub(crate) fn can_paste_new(state: &EditorState, app: &App) -> bool {
    state.copied_multi_component.as_ref().is_some_and(|(kind, _)| selection::reason(state, app, state.inspected_entities(), *kind).is_empty())
}

pub(crate) fn kind_for_add(id: &str) -> Option<Kind> {
    Some(match id {
        "Add2D_Sprite" => Kind::Sprite,
        "Add2D_Image" => Kind::UiImage,
        "Add2D_RawImage" => Kind::UiRawImage,
        "Add2D_Text" => Kind::UiText,
        "Add2D_Button" => Kind::UiButton,
        "Add2D_Canvas" => Kind::UiCanvas,
        "Add2D_CanvasScaler" => Kind::CanvasScaler,
        "Add2D_CanvasGroup" => Kind::CanvasGroup,
        crate::inspector_2d::inspector_ui_mask_actions::ADD => Kind::UiMask,
        "Add2D_LayoutElement" => Kind::LayoutElement,
        "Add2D_LayoutHorizontal" | "Add2D_LayoutVertical" | "Add2D_LayoutGrid" => Kind::LayoutGroup,
        crate::canvas_layout_actions::content_fit::ADD => Kind::ContentSizeFitter,
        crate::canvas_layout_actions::aspect::ADD => Kind::AspectRatioFitter,
        _ if id.starts_with("Add2D_") => return crate::inspector_graphic_effects::Kind::ALL.into_iter().find(|kind| kind.add() == id).map(Kind::GraphicEffect),
        "AddComp_Mesh" | "mesh" => Kind::MeshRenderer,
        "AddComp_Camera" | "camera" => Kind::Camera,
        "AddComp_DirLight" | "dir_light" => Kind::DirectionalLight,
        "AddComp_Light" | "light" | "point_light" => Kind::PointLight,
        "AddComp_SpotLight" | "spot_light" => Kind::SpotLight,
        "AddComp_RigidBody" | "rigidbody" | "rigidbody_static" => Kind::RigidBody,
        crate::inspector_components::physics_3d::advanced::ADD => Kind::CharacterController3D,
        "AddComp_BoxCollider3D" | "AddComp_SphereCollider3D" | "AddComp_CapsuleCollider3D" | "collider_box" | "collider_sphere" | "collider_capsule" => Kind::Collider,
        "P2AddBody" => Kind::RigidBody2D,
        "P2AddBox" | "P2AddCircle" | "P2AddCapsule" | "P2AddPolygon" | "P2AddEdge" => Kind::Collider2D,
        "AddComp_AudioSrc" | "audio_source" => Kind::AudioSource,
        "AddComp_AudioLst" | "audio_listener" => Kind::AudioListener,
        "AddComp_Timeline" | "timeline" => Kind::Timeline,
        "AddComp_Animator" | "AddComp_AnimatorExample" | "animator" => Kind::Animator,
        _ if id.starts_with("AddComp_") => return Canvas::ALL.into_iter().find(|k| k.add_id() == id).map(Kind::CanvasControl)
            .or_else(|| Control::ALL.into_iter().find(|k| k.add_id() == id).map(Kind::Standard)),
        _ => return None,
    })
}

pub(crate) fn target(state: &EditorState) -> Option<Entity> {
    targets(state).last().copied()
}

pub(crate) fn entry(state: &EditorState, app: &App, id: &str, icon: char, kind: Kind) -> MenuEntry {
    entry_for(state, app, targets(state), id, icon, kind)
}

pub(crate) fn entry_for(state: &EditorState, app: &App, entities: &[Entity], id: &str, icon: char, kind: Kind) -> MenuEntry {
    let mut reason = selection::reason(state, app, entities, kind);
    if kind == Kind::LayoutElement && entities.len() == 1 && reason == "Already added" { reason = ""; }
    let label = if kind == Kind::MeshRenderer { "Mesh Filter + Mesh Renderer" } else { kind.label() };
    item_ex(id, Some(icon), label, reason, reason.is_empty(), false)
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, e: Entity, kind: Kind, value: Value, verb: &str) {
    commit_values(state, app, kind, vec![(e, value)], verb);
}

pub(crate) fn commit_values(state: &mut EditorState, app: &mut App, kind: Kind, values: Vec<(Entity, Value)>, verb: &str) -> bool {
    if let Kind::Standard(control) = kind { return standard::selection::replace(state, app, control, values, verb); }
    if let Kind::CanvasControl(control) = kind { return controls::selection::replace(state, app, control, values, verb); }
    commit_components(state, app, kind, values, verb)
}

fn commit_components(state: &mut EditorState, app: &mut App, kind: Kind, values: Vec<(Entity, Value)>, verb: &str) -> bool {
    let mut ops = Vec::with_capacity(values.len());
    let mut audio_before = None;
    let mut added = false;
    for (e, value) in values {
        if !editable(state, e, kind) || app.world.get_entity(e).is_err() { return false; }
        let before = Value::read(app, e, kind);
        if before.as_ref() == Some(&value) { continue; }
        if let Value::Camera(camera) = &value && !crate::inspector_camera_stack_2d::replacement_allowed(&app.world, e, camera) {
            state.status_message = "Camera Stack requires an active orthographic camera".into();
            return false;
        }
        let add_canvas = before.is_none() && kind == Kind::CanvasScaler && !exists(app, e, Kind::UiCanvas);
        if before.is_none() {
            added = true;
            if requires_rect(kind) && app.world.get::<me_scene::RectTransform>(e).is_none() {
                let rect = if matches!(kind, Kind::UiCanvas | Kind::CanvasScaler) { crate::canvas_ops::stretch_rect() } else { Default::default() };
                ops.push(edit_op(e, Edit::Rect(Some(rect))));
            }
            // Record required components before Canvas so Undo also removes implicit ECS additions.
            if kind == Kind::UiCanvas && !exists(app, e, Kind::CanvasScaler) { ops.push(edit_op(e, Edit::Scaler(Some(Default::default())))); }
            if kind == Kind::UiButton && !exists(app, e, Kind::UiImage) { ops.push(edit_op(e, Edit::Image(Some(UiImage::default())))); }
        }
        if let Value::Text(_, overflow) = &value && *overflow != app.world.get::<UiTextOverflow>(e).copied() {
            ops.push(edit_op(e, Edit::TextOverflow(*overflow)));
        }
        if let Some(Value::AudioSource(old)) = before && state.audio.preview_owner == Some(audio::Owner::Source(e)) { audio_before = Some((e, old)); }
        ops.push(value.op(e));
        if add_canvas { ops.push(edit_op(e, Edit::Canvas(Some(Default::default())))); }
    }
    if ops.is_empty() || state.commit_tx(app, TransactionBatch { label: format!("{verb} {}", kind.label()), ops }).is_none() { return false; }
    if let Some((e, old)) = audio_before { audio::actions::sync_source_edit(state, app, e, &old); }
    if added { selection::expand(state, kind); }
    true
}

pub(crate) fn apply_animation(state: &mut EditorState, app: &mut App, targets: &[Entity], kind: Kind, value: Value) -> Result<(), String> {
    let mut ops = Vec::with_capacity(targets.len());
    for &e in targets {
        if state.locked_entities.contains(&e.to_bits()) || app.world.get_entity(e).is_err() { return Err("Target is locked or missing".into()); }
        match &value {
            Value::Timeline(tl) => {
                let before = app.world.get::<LocalTransform>(e).ok_or("Timeline requires a Transform")?;
                if app.world.get::<TimelinePlayer>(e) == Some(tl.as_ref()) { continue; }
                let mut tr = *before;
                tl.apply_to_transform(&mut tr);
                if tr != *before { ops.push(Value::Transform(tr).op(e)); }
            }
            Value::Animator(ctrl) => if app.world.get::<AnimatorController>(e) == Some(ctrl.as_ref()) { continue; },
            _ => return Err("Unsupported animation asset".into()),
        }
        ops.push(value.clone().op(e));
    }
    if ops.is_empty() { return Ok(()); }
    state.commit_tx(app, TransactionBatch { label: format!("Apply {}", kind.label()), ops }).ok_or("Unable to apply animation")?;
    Ok(())
}

fn remove_op(e: Entity, kind: Kind) -> Option<SceneOp> {
    let edit = match kind {
        Kind::Sprite => Edit::Sprite(None),
        Kind::UiImage => Edit::Image(None),
        Kind::UiRawImage => Edit::RawImage(None),
        Kind::UiText => Edit::Text(None),
        Kind::UiButton => Edit::Button(None),
        Kind::UiCanvas => Edit::Canvas(None),
        Kind::CanvasScaler => Edit::Scaler(None),
        Kind::CanvasGroup => Edit::CanvasGroup(None),
        Kind::UiMask => Edit::UiMask(None),
        Kind::GraphicEffect(kind) => kind.edit(None),
        Kind::LayoutElement => Edit::LayoutElement(None),
        Kind::LayoutGroup => Edit::LayoutGroup(None),
        Kind::ContentSizeFitter => Edit::ContentSizeFitter(None),
        Kind::AspectRatioFitter => Edit::AspectRatioFitter(None),
        Kind::CanvasControl(Canvas::Mask) => Edit::RectMask2D(None),
        Kind::CanvasControl(Canvas::Scroll) => Edit::ScrollRect(None),
        Kind::CanvasControl(Canvas::Input) => Edit::InputField(None),
        Kind::Standard(Control::Slider) => Edit::Slider(None),
        Kind::Standard(Control::Scrollbar) => Edit::Scrollbar(None),
        Kind::Standard(Control::Toggle) => Edit::Toggle(None),
        Kind::Standard(Control::ToggleGroup) => Edit::ToggleGroup(None),
        Kind::Standard(Control::Dropdown) => Edit::Dropdown(None),
        Kind::DirectionalLight => Edit::DirectionalLight(None),
        Kind::PointLight => Edit::PointLight(None),
        Kind::SpotLight => Edit::SpotLight(None),
        Kind::Light2D => return Some(SceneOp::RemoveLight2D { entity_bits: e.to_bits() }),
        Kind::Camera => return Some(SceneOp::RemoveCamera3D { entity_bits: e.to_bits() }),
        Kind::RigidBody => return Some(SceneOp::SetRigidBody3D { entity_bits: e.to_bits(), body: None }),
        Kind::Collider => return Some(SceneOp::SetCollider3D { entity_bits: e.to_bits(), collider: None }),
        Kind::CharacterController3D => return Some(SceneOp::SetCharacterController3D { entity_bits: e.to_bits(), controller: None }),
        Kind::RigidBody2D => Edit::RigidBody2D(None),
        Kind::Collider2D => Edit::Collider2D(None),
        Kind::AudioSource => return Some(SceneOp::SetAudioSource { entity_bits: e.to_bits(), value: None }),
        Kind::AudioListener => return Some(SceneOp::SetAudioListenerState { entity_bits: e.to_bits(), value: None }),
        Kind::Timeline => Edit::Timeline(None),
        Kind::Animator => Edit::Animator(None),
        _ => return None,
    };
    Some(edit_op(e, edit))
}

pub(crate) fn context(name: &str, state: &mut EditorState, app: &mut App, e: Entity) -> bool {
    if name == "CompCtx_PasteNew" {
        let mut ops = Vec::new();
        let mut added = Vec::new();
        let Some(kind) = super::components::paste_as_new::batch_plan(state, app, |owner, op| {
            added.push(owner);
            ops.push(op);
        }) else { return true; };
        if ops.is_empty() {
            if let Some((_, copy)) = state.copied_multi_component.clone() {
                selection::insert(state, app, state.inspected_entities().to_vec(), kind, copy, "Paste New");
            }
        } else if state.commit_tx(app, TransactionBatch { label: format!("Paste {} As New", kind.label()), ops }).is_some() {
            if kind == Kind::Camera { for owner in added { super::camera::clear_pixel_cache(app, owner); } }
            selection::expand(state, kind);
        }
        return true;
    }
    let Some(kind) = state.context_comp.filter(|kind| supports(*kind)) else { return false; };
    if matches!(kind, Kind::GraphicEffect(_)) { crate::inspector_graphic_effects::cancel(state); }
    let targets = state.inspected_entities();
    if targets.is_empty() || !targets.iter().all(|&t| exists(app, t, kind)) { return true; }
    if kind == Kind::MeshFilter && targets.iter().any(|&t| app.world.get::<me_render::SkinnedMesh3D>(t).is_some()) {
        state.status_message = "Mesh is bound to Skinned Mesh 3D. Use Rebind Model.".into();
        return true;
    }
    if matches!(name, "CompCtx_Reset" | "CompCtx_Paste" | "CompCtx_Copy" | "CompCtx_Remove") {
        let reason = replace_reason(state, app, kind);
        if !reason.is_empty() { state.status_message = reason.into(); return true; }
    }
    if name == "CompCtx_Copy" {
        if targets.len() == 1 {
            super::components::paste_as_new::begin_copy(state, kind);
            state.copied_multi_component = Value::read(app, e, kind).map(|value| (kind, value));
            state.log("INFO", format!("Copied {}", kind.label()));
        }
        return true;
    }
    if !targets.iter().all(|&t| editable(state, t, kind)) { return true; }
    let mesh_action = matches!(kind, Kind::MeshFilter | Kind::MeshRenderer | Kind::Material) && matches!(name, "CompCtx_Reset" | "CompCtx_Remove");
    if mesh_action || name == "CompCtx_Paste" && kind != Kind::Transform && super::components::handles(kind) {
        return super::components::context(state, app, e, name);
    }
    match name {
        "CompCtx_ResetPosition" | "CompCtx_ResetRotation" | "CompCtx_ResetScale" if kind == Kind::Transform => {
            super::transforms::edit(state, app, name, |mut tr| {
                match name {
                    "CompCtx_ResetPosition" => tr.translation = [0.0; 3],
                    "CompCtx_ResetRotation" => tr.rotation = LocalTransform::IDENTITY.rotation,
                    _ => tr.scale = [1.0; 3],
                }
                Some(tr)
            });
        }
        "CompCtx_Reset" if kind == Kind::Animator => {
            let edits = targets.iter().map(|&e| (e, Value::Animator(Box::new(default_animator(app, e))))).collect();
            commit_values(state, app, kind, edits, "Reset");
        }
        "CompCtx_Reset" | "CompCtx_Paste" => {
            let reset = name == "CompCtx_Reset";
            let Some(source) = (if reset { Value::defaults(kind) } else {
                state.copied_multi_component.as_ref().filter(|(k, _)| *k == kind).map(|(_, v)| v.clone())
            }) else { return true; };
            let verb = if reset { "Reset" } else { "Paste" };
            if let Value::Transform(tr) = source {
                super::transforms::edit(state, app, verb, |_| Some(tr));
                return true;
            }
            let edits = targets.iter().map(|&entity| {
                let mut value = source.clone().section(kind, app, entity);
                if reset && let Value::LayoutGroup(group) = &mut value && let Some(before) = app.world.get::<me_scene::UiLayoutGroup>(entity) {
                    group.kind = crate::canvas_layout_actions::default_kind(crate::canvas_layout_actions::kind_index(before.kind));
                }
                if reset && let Value::Camera(camera) = &mut value && let Some(before) = app.world.get::<Camera3D>(entity) {
                    camera.active = before.active;
                    camera.projection = before.projection;
                }
                (entity, value)
            }).collect();
            commit_values(state, app, kind, edits, verb);
        }
        "CompCtx_Remove" => {
            let reason = remove_reason(state, app, kind);
            if !reason.is_empty() { state.status_message = reason.into(); return true; }
            if kind == Kind::Standard(Control::Toggle) { standard::selection::remove_toggles(state, app); return true; }
            let mut ops = Vec::new();
            let mut stop_audio = false;
            for &entity in targets {
                let Some(op) = remove_op(entity, kind) else { return true; };
                if kind == Kind::UiText && app.world.get::<UiTextOverflow>(entity).is_some() { ops.push(edit_op(entity, Edit::TextOverflow(None))); }
                if kind == Kind::Camera && app.world.get::<me_render::CameraStack2D>(entity).is_some() {
                    ops.push(SceneOp::SetCameraStack2D { entity_bits: entity.to_bits(), stack: None });
                }
                stop_audio |= kind == Kind::AudioSource && state.audio.preview_owner == Some(audio::Owner::Source(entity));
                ops.push(op);
            }
            if state.commit_tx(app, TransactionBatch { label: format!("Remove {}", kind.label()), ops }).is_some() && stop_audio {
                audio::importer::invalidate_preview(state, app);
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn light_types(state: &EditorState, app: &App, current: Kind) -> Vec<MenuEntry> {
    LIGHTS.iter().map(|&kind| {
        let (id, label) = match kind {
            Kind::DirectionalLight => ("LightType_Directional", "Directional"),
            Kind::PointLight => ("LightType_Point", "Point"),
            _ => ("LightType_Spot", "Spot"),
        };
        let enabled = state.inspected_entities().iter().all(|&e| editable(state, e, current) && exists(app, e, current) && (kind == current || !exists(app, e, kind)));
        item_ex(id, None, label, "", enabled, kind == current)
    }).collect()
}

pub(super) fn change_light(name: &str, state: &mut EditorState, app: &mut App) {
    let to = match name {
        "LightType_Directional" => Kind::DirectionalLight,
        "LightType_Point" => Kind::PointLight,
        "LightType_Spot" => Kind::SpotLight,
        _ => return,
    };
    let Some(from) = state.context_comp.filter(|k| LIGHTS.contains(k)) else { return; };
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        if exists(app, e, to) || !editable(state, e, from) { return; }
        let (color, intensity, range, cast_shadows) = match Value::read(app, e, from) {
            Some(Value::Directional(v)) => (v.color, v.intensity, PointLight::default().range, v.cast_shadows),
            Some(Value::Point(v)) => (v.color, v.intensity, v.range, true),
            Some(Value::Spot(v)) => (v.color, v.intensity, v.range, v.cast_shadows),
            _ => return,
        };
        let next = match to {
            Kind::DirectionalLight => Value::Directional(DirectionalLight { color, intensity, cast_shadows, ..Default::default() }),
            Kind::PointLight => Value::Point(PointLight { color, intensity, range }),
            _ => Value::Spot(SpotLight { color, intensity, range, cast_shadows, ..Default::default() }.normalized()),
        };
        let Some(remove) = remove_op(e, from) else { return; };
        ops.extend([remove, next.op(e)]);
    }
    if !ops.is_empty() && state.commit_tx(app, TransactionBatch { label: "Change Light Type".into(), ops }).is_some() {
        state.context_comp = Some(to);
        selection::expand(state, to);
    }
}
