//! PinK × Unity workspace design tokens + editor layout/tool/menu enums + Euler <-> Quaternion helpers.

use me_base::Quat;
use me_ecs::bevy_ecs;
use me_ui::Theme;

/// sRGB hex -> `[r, g, b, a]` in 0..1 (UI colors are authored as display values).
pub const fn hex(rgb: u32) -> [f32; 4] {
    [
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        1.0,
    ]
}

pub const fn with_alpha(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a]
}

/// PinK design tokens (neutral dark greys + crisp Pink accent + Unity semantic accents).
pub mod pk {
    pub const PREFAB_BLUE: [f32; 4] = hex(0x4CA6FF);
    pub const PREFAB_BG: [f32; 4] = with_alpha(PREFAB_BLUE, 0.14);
    pub const IC_FONT: [f32; 4] = hex(0xA78BFA);
    pub const IC_CANVAS: [f32; 4] = hex(0x38BDF8);
    pub const IC_UI_WIDGET: [f32; 4] = [0.38, 0.65, 0.98, 1.0];
    pub const RECT_OUTLINE: [f32; 4] = [1.0, 0.56, 0.15, 1.0];
    use super::{hex, with_alpha};

    pub const TITLE: [f32; 4] = hex(0x181818);
    pub const TITLE_PLAY: [f32; 4] = hex(0x281720);
    pub const SIDE: [f32; 4] = hex(0x1F1F1F);
    pub const EDITOR: [f32; 4] = hex(0x1F1F1F);
    pub const CANVAS: [f32; 4] = hex(0x262626);
    pub const LINE: [f32; 4] = hex(0x2B2B2B);
    pub const INPUT: [f32; 4] = hex(0x2A2A2A);
    pub const INPUT_BORDER: [f32; 4] = hex(0x3A3A3A);
    pub const HOVER: [f32; 4] = hex(0x2A2D2E);
    pub const PRESSED: [f32; 4] = hex(0x37373D);
    pub const POPOVER: [f32; 4] = hex(0x252526);
    pub const TITLE_BOX: [f32; 4] = hex(0x222222);
    pub const CLOSE_HOVER: [f32; 4] = hex(0xC42B1C);
    pub const FLOAT_BG: [f32; 4] = hex(0x1E1E1E);
    pub const FLOAT_BORDER: [f32; 4] = hex(0x38383E);
    pub const COMPOSER: [f32; 4] = hex(0x252525);
    pub const ZEBRA: [f32; 4] = hex(0x1B1B1B);
    pub const TEXT: [f32; 4] = hex(0xCCCCCC);
    pub const HI: [f32; 4] = hex(0xE7E7E7);
    pub const MUTED: [f32; 4] = hex(0x8B8B8B);
    pub const DIM: [f32; 4] = hex(0x5E5E5E);
    pub const ACTIVITY_ICON: [f32; 4] = hex(0x858585);

    pub const PINK: [f32; 4] = hex(0xF0507A);
    pub const SEL: [f32; 4] = with_alpha(PINK, 0.22);
    pub const SEL_BORDER: [f32; 4] = with_alpha(PINK, 0.62);
    pub const SEL_UNFOCUSED: [f32; 4] = hex(0x2C2C2C);
    pub const DOCK_PREVIEW: [f32; 4] = with_alpha(PINK, 0.24);

    pub const AXIS_X: [f32; 4] = hex(0xE5484D);
    pub const AXIS_Y: [f32; 4] = hex(0x3DAA5C);
    pub const AXIS_Z: [f32; 4] = hex(0x3E7BFA);

    pub const IC_CAMERA: [f32; 4] = hex(0xE8A33D);
    pub const IC_LIGHT: [f32; 4] = hex(0xE8C547);
    pub const IC_MESH: [f32; 4] = hex(0xC792EA);
    pub const IC_NODE: [f32; 4] = hex(0xB0B0B0);
    pub const IC_PHYSICS: [f32; 4] = hex(0x4FC1A6);
    pub const IC_AUDIO: [f32; 4] = hex(0xF5A524);
    pub const IC_ANIM: [f32; 4] = hex(0x56B8F5);
    pub const IC_FOLDER: [f32; 4] = hex(0x3E9BFA);
    pub const IC_FOLDER_TEX: [f32; 4] = hex(0x5BBF5B);
    pub const IC_DB: [f32; 4] = hex(0xE8B53D);
    pub const IC_MODEL: [f32; 4] = hex(0x56B8F5);
    pub const IC_IMAGE: [f32; 4] = hex(0x4FC1A6);

    pub const INFO: [f32; 4] = hex(0x5AA9FF);
    pub const WARN: [f32; 4] = hex(0xF5A524);
    pub const ERR: [f32; 4] = hex(0xF04D58);
    pub const OK: [f32; 4] = hex(0x2FBF71);
    pub const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
    pub const CLEAR: [f32; 4] = [0.0; 4];
}

/// Unity workspace layout presets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EditorLayout {
    #[default]
    Default,
    TwoByThree,
    Tall,
    Wide,
    Custom,
}

impl EditorLayout {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::TwoByThree => "2 by 3",
            Self::Tall => "Tall",
            Self::Wide => "Wide",
            Self::Custom => "Custom",
        }
    }
}

/// Active viewport tab fallback when switching to Play Mode.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ViewportTab {
    #[default]
    Scene,
    Game,
}

/// Dual-mode 3D Preview drawer at the bottom of the Inspector (`Mesh` geometry vs `Material` sphere).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PreviewMode {
    #[default]
    Mesh,
    Material,
}

/// Inspector component identifier for the `⋮` / right-click Component Context Menu.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompKind {
    ScriptSlot(u32),
    Transform,
    Sprite,
    UiImage,
    UiRawImage,
    Standard(crate::canvas_ops::standard_controls::StandardControl),
    CanvasControl(crate::inspector_canvas_control_actions::Control),
    UiText,
    UiButton,
    UiCanvas,
    CanvasScaler,
    CanvasGroup,
    UiMask,
    LayoutElement,
    LayoutGroup,
    ContentSizeFitter,
    AspectRatioFitter,
    MeshFilter,
    MeshRenderer,
    Material,
    DirectionalLight,
    PointLight,
    SpotLight,
    Light2D,
    ShadowCaster2D,
    GraphicEffect(crate::inspector_graphic_effects::Kind),
    Camera,
    RigidBody,
    Collider,
    RigidBody2D,
    Collider2D,
    AudioSource,
    AudioListener,
    Timeline,
    Animator,
    NavSurface3D,
    NavAgent3D,
    NavLink3D,
}

impl CompKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ScriptSlot(_) => "Script Slot",
            Self::Transform => "Transform",
            Self::Sprite => "Sprite Renderer",
            Self::UiImage => "Image",
            Self::UiRawImage => "Raw Image",
            Self::Standard(control) => control.title(),
            Self::CanvasControl(control) => control.title(),
            Self::UiText => "Text",
            Self::UiButton => "Button",
            Self::UiCanvas => "Canvas",
            Self::CanvasScaler => "Canvas Scaler",
            Self::CanvasGroup => "Canvas Group",
            Self::UiMask => "Mask",
            Self::LayoutElement => "Layout Element",
            Self::LayoutGroup => "Layout Group",
            Self::ContentSizeFitter => "Content Size Fitter",
            Self::AspectRatioFitter => "Aspect Ratio Fitter",
            Self::MeshFilter => "Mesh Filter",
            Self::MeshRenderer => "Mesh Renderer",
            Self::Material => "Material",
            Self::DirectionalLight => "Directional Light",
            Self::PointLight => "Point Light",
            Self::SpotLight => "Spot Light",
            Self::Light2D => "Light 2D",
            Self::ShadowCaster2D => "Shadow Caster 2D",
            Self::GraphicEffect(kind) => kind.title(),
            Self::Camera => "Camera",
            Self::RigidBody => "Rigidbody 3D",
            Self::Collider => "Collider 3D",
            Self::RigidBody2D => "Rigidbody 2D",
            Self::Collider2D => "Collider 2D",
            Self::AudioSource => "Audio Source",
            Self::AudioListener => "Audio Listener",
            Self::Timeline => "Timeline Player",
            Self::Animator => "Animator Controller",
            Self::NavSurface3D => "NavMesh Surface 3D",
            Self::NavAgent3D => "NavMesh Agent 3D",
            Self::NavLink3D => "NavMesh Link 3D",
        }
    }
}

/// Unity Game View aspect ratio presets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, me_ecs::Resource)]
pub enum GameAspect {
    #[default]
    Free,
    Ratio16x9,
    Ratio16x10,
    Ratio4x3,
    Ratio9x16,
    Fixed([u32; 2]),
}

impl GameAspect {
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free Aspect",
            Self::Ratio16x9 => "16:9",
            Self::Ratio16x10 => "16:10",
            Self::Ratio4x3 => "4:3",
            Self::Ratio9x16 => "9:16",
            Self::Fixed(_) => "Fixed",
        }
    }

    pub fn ratio(self) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Ratio16x9 => Some(16.0 / 9.0),
            Self::Ratio16x10 => Some(16.0 / 10.0),
            Self::Ratio4x3 => Some(4.0 / 3.0),
            Self::Ratio9x16 => Some(9.0 / 16.0),
            Self::Fixed([width, height]) if width > 0 && height > 0 => Some(width as f32 / height as f32),
            Self::Fixed(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HandleSpace {
    #[default]
    Global,
    Local,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HandlePivot {
    #[default]
    Pivot,
    Center,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OpenMenu {
    #[default]
    None,
    File,
    Edit,
    Assets,
    GameObject,
    Component,
    Window,
    Help,
    Layout,
    Create,
    HierContext,
    ProjectContext,
    SceneContext,
    CompContext,
    InspectorFolds,
    DockTabContext,
    ConsoleContext,
    AnimatorContext,
    AddComponent,
    MeshPick,
    ShaderPick,
    ShadowModePick,
    LightTypePick,
    MaterialPick,
    AnimationPick(CompKind),
    AlbedoTexPick,
    NormalTexPick,
    TexturePick(crate::asset_db::MaterialMap),
    TagPick,
    LayerPick,
    PhysicsLayers,
    PhysicsAreaMenu,
    ParticleCollisionLayers,
    CameraStack2D,
    Physics3dLayers,
    PhysicsBodies,
    Composite2DPicker,
    ColorPicker,
    BodyKindPick,
    ColliderShapePick,
    AudioClipPick,
    AudioBusPick,
    AudioLoadTypePick,
    ProjectCreate,
    ProjectTypeFilter,
    ProjectFavorites,
    Shading,
    SceneGizmoTypes,
    GameAspect,
    GameCamera,
    GameCanvasWarnings,
    LocalePreview,
    CanvasPicker,
    Skin3dPicker,
    AnchorPreset,
    ScriptAssetPick,
    ScriptEntityPick,
    ScriptSlotMenu,
    ScriptDebugPopover,
    PrefabOverrides,
    PrefabRevertAll,
    PrefabFieldContext,
    PrefabComponentContext,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ColorTarget {
    BaseColor,
    Emissive,
    LightColor(me_ecs::Entity, crate::inspector_actions::light3d::LightKind),
    DirectionalColor,
    SpotColor,
    CameraClear(me_ecs::Entity),
    SunColor(me_ecs::Entity),
    SkyColor(me_ecs::Entity),
    FogColor,
    Canvas(crate::canvas_color::CanvasColor),
    GraphicEffect(crate::inspector_graphic_effects::Kind),
    ImageGradient(crate::inspector_image_fill::gradient::Endpoint),
    Timeline2dRgb,
    ScriptField { slot_id: u32, field_name: String },
    Trail(crate::inspector_panel::trail::Field),
    LineRenderer2D,
    ParticleStart,
    ParticleGradient,
    RuleTileTint,
    TileTint,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ActiveModal {
    #[default]
    None,
    ProjectSettings,
    BuildSettings,
    UndoHistory,
    AssetDelete,
    AssetReferences,
    SpriteDraftLeave,
    SceneOpen,
    SceneSaveAs,
    GameResolution,
    SceneLeave,
    AudioMixerLeave,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SettingsCategory {
    InputActions,
    AudioMixer,
    TextFonts,
    Localization,
    #[default]
    QualityUrp,
    Physics,
    Time,
    Editor,
    TagsLayers,
    Scenes,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BuildTarget {
    #[default]
    WindowsX64,
    WebWasm,
    AndroidApk,
}

impl BuildTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsX64 => "Windows x64 (Standalone)",
            Self::WebWasm => "WebAssembly (WebGPU)",
            Self::AndroidApk => "Android (APK / Vulkan)",
        }
    }

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows",
            Self::WebWasm => "web-wasm",
            Self::AndroidApk => "android-apk",
        }
    }

    pub fn supports_profile(self) -> bool { self != Self::WindowsX64 }
}

pub const UNITY_TAGS: &[&str] = &[
    "Untagged",
    "MainCamera",
    "Player",
    "Respawn",
    "Finish",
    "EditorOnly",
    "GameController",
];

pub const UNITY_LAYERS: &[(u8, &str)] = &[
    (0, "Default"),
    (1, "TransparentFX"),
    (2, "Ignore Raycast"),
    (4, "Water"),
    (5, "UI"),
    (6, "Environment"),
    (7, "Player"),
    (8, "Enemy"),
];

pub fn layer_name(layer: u8) -> &'static str {
    UNITY_LAYERS
        .iter()
        .find(|(id, _)| *id == layer)
        .map(|(_, n)| *n)
        .unwrap_or("Default")
}

#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AssetFavorite {
    AllFonts,
    AllModels,
    AllTextures,
    AllScenes,
    AllMaterials,
    AllScripts,
    AllAudio,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AssetTypeFilter {
    Fonts,
    Localization,
    #[default]
    All,
    Models,
    Textures,
    Sprites,
    Scenes,
    Materials,
    Scripts,
    Audio,
}

impl AssetTypeFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Models => "Models",
            Self::Textures => "Textures",
            Self::Sprites => "Sprites",
            Self::Scenes => "Scenes",
            Self::Materials => "Materials",
            Self::Scripts => "Scripts",
            Self::Audio => "Audio",
            Self::Fonts => "Fonts",
            Self::Localization => "Localization",
        }
    }
}

pub fn build_ide_theme() -> Theme {
    Theme {
        bg_canvas: pk::TITLE,
        bg_panel: pk::SIDE,
        bg_surface: pk::INPUT,
        border: pk::LINE,
        accent: pk::PINK,
        text_primary: pk::HI,
        text_muted: pk::MUTED,
        corner_radius: 4.0,
    }
}

pub fn quat_to_euler_deg(q: [f32; 4]) -> [f32; 3] {
    let rotation = Quat::from_array(q);
    if !rotation.is_finite() || rotation.length_squared() <= f32::EPSILON { return [0.0; 3]; }
    let (y, x, z) = rotation.normalize().to_euler(me_base::EulerRot::YXZ);
    [x.to_degrees(), y.to_degrees(), z.to_degrees()]
}

pub fn euler_deg_to_quat(deg: [f32; 3]) -> [f32; 4] {
    let q = Quat::from_rotation_y(deg[1].to_radians())
        * Quat::from_rotation_x(deg[0].to_radians())
        * Quat::from_rotation_z(deg[2].to_radians());
    q.to_array()
}
