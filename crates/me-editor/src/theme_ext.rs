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

/// Unity Editor Dark Theme design tokens (neutral dark-slate greys + Unity Blue accent + semantic colors).
pub mod pk {
    pub const PREFAB_BLUE: [f32; 4] = hex(0x529CEB);
    pub const PREFAB_BG: [f32; 4] = with_alpha(PREFAB_BLUE, 0.14);
    pub const IC_FONT: [f32; 4] = hex(0xA79BE0);
    pub const IC_CANVAS: [f32; 4] = hex(0x58B4E8);
    pub const IC_UI_WIDGET: [f32; 4] = [0.38, 0.65, 0.98, 1.0];
    pub const RECT_OUTLINE: [f32; 4] = [1.0, 0.56, 0.15, 1.0];
    use super::{hex, with_alpha};

    pub const TITLE: [f32; 4] = hex(0x191919);
    pub const MENU_BAR: [f32; 4] = hex(0x1F1F1F);
    pub const TAB_BAR: [f32; 4] = hex(0x282828);
    pub const TITLE_PLAY: [f32; 4] = hex(0x23303E);
    pub const SIDE: [f32; 4] = hex(0x383838);
    pub const EDITOR: [f32; 4] = hex(0x383838);
    pub const SUB_BAR: [f32; 4] = hex(0x3C3C3C);
    pub const SCENE_HDR: [f32; 4] = hex(0x424242);
    pub const CANVAS: [f32; 4] = hex(0x2E2E2E);
    pub const LINE: [f32; 4] = hex(0x232323);
    pub const INPUT: [f32; 4] = hex(0x2A2A2A);
    pub const INPUT_BORDER: [f32; 4] = hex(0x212121);
    pub const BTN: [f32; 4] = hex(0x505050);
    pub const BTN_HOVER: [f32; 4] = hex(0x5F5F5F);
    pub const BTN_BORDER: [f32; 4] = hex(0x232323);
    pub const TOOLBAR_BTN: [f32; 4] = hex(0x4C4C4C);
    pub const TOOLBAR_BTN_HOVER: [f32; 4] = hex(0x5A5A5A);
    pub const HOVER: [f32; 4] = hex(0x444444);
    pub const PRESSED: [f32; 4] = hex(0x4E4E4E);
    pub const POPOVER: [f32; 4] = hex(0x323232);
    pub const TITLE_BOX: [f32; 4] = hex(0x2A2A2A);
    pub const CLOSE_HOVER: [f32; 4] = hex(0xC42B1C);
    pub const FLOAT_BG: [f32; 4] = with_alpha(hex(0x2B2B2B), 0.92);
    pub const FLOAT_BORDER: [f32; 4] = hex(0x191919);
    pub const COMPOSER: [f32; 4] = hex(0x303030);
    pub const ZEBRA: [f32; 4] = hex(0x333333);
    pub const TEXT: [f32; 4] = hex(0xD2D2D2);
    pub const HI: [f32; 4] = hex(0xE6E6E6);
    pub const MUTED: [f32; 4] = hex(0xA0A0A0);
    pub const DIM: [f32; 4] = hex(0x767676);
    pub const ACTIVITY_ICON: [f32; 4] = hex(0x9E9E9E);

    pub const ACCENT: [f32; 4] = hex(0x5CA2F2);
    pub const ACCENT_FILL: [f32; 4] = hex(0x3A79BB);
    pub const PINK: [f32; 4] = ACCENT;
    pub const SEL: [f32; 4] = hex(0x2C5D87);
    pub const SEL_BORDER: [f32; 4] = hex(0x3E75A8);
    pub const SEL_UNFOCUSED: [f32; 4] = hex(0x4D4D4D);
    pub const DOCK_PREVIEW: [f32; 4] = with_alpha(ACCENT_FILL, 0.28);

    pub const AXIS_X: [f32; 4] = hex(0xE5484D);
    pub const AXIS_Y: [f32; 4] = hex(0x3DAA5C);
    pub const AXIS_Z: [f32; 4] = hex(0x3E7BFA);

    pub const IC_CAMERA: [f32; 4] = hex(0xC8C8C8);
    pub const IC_LIGHT: [f32; 4] = hex(0xE6C65C);
    pub const IC_MESH: [f32; 4] = hex(0xB8C4D4);
    pub const IC_NODE: [f32; 4] = hex(0xC4C4C4);
    pub const IC_PHYSICS: [f32; 4] = hex(0x63C29B);
    pub const IC_AUDIO: [f32; 4] = hex(0xE0A854);
    pub const IC_ANIM: [f32; 4] = hex(0x66B4E8);
    pub const IC_FOLDER: [f32; 4] = hex(0xB4B4B4);
    pub const IC_FOLDER_TEX: [f32; 4] = hex(0x9FB2C4);
    pub const IC_DB: [f32; 4] = hex(0xC8B068);
    pub const IC_MODEL: [f32; 4] = hex(0x7AB4E0);
    pub const IC_IMAGE: [f32; 4] = hex(0x68BFA8);

    pub const INFO: [f32; 4] = hex(0xC8C8C8);
    pub const WARN: [f32; 4] = hex(0xE6B830);
    pub const ERR: [f32; 4] = hex(0xE35252);
    pub const OK: [f32; 4] = hex(0x4CC07A);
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
    CodeChat,
    Custom,
}

impl EditorLayout {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::TwoByThree => "2 by 3",
            Self::Tall => "Tall",
            Self::Wide => "Wide",
            Self::CodeChat => "Code + Chat",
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
    Decal,
    AdvancedPbr3D,
    ReflectionProbe3D,
    PostProcessVolume3D,
    VirtualCamera2D,
    AnimationPlayer2D,
    TimelineDirector,
    HumanoidAvatar3D,
    Tilemap,
    SpriteSkin2D,
    WaterSurface3D,
    FoliageSway3D,
    InstancedFoliage3D,
    Terrain3D,
    BakedLightmap3D,
    BehaviorTreeAgent3D,
    AiPerception3D,
    AiStimulusSource3D,
    Vehicle3D,
    Cloth3D,
    SoftBody3D,
    NetworkObject3D,
    NetworkTransform3D,
    TilemapCollider2D,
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
    CharacterController3D,
    RigidBody2D,
    Collider2D,
    AudioSource,
    AudioListener,
    Timeline,
    Animator,
    NavSurface3D,
    NavAgent3D,
    NavLink3D,
    NavObstacle3D,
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
            Self::Decal => "Decal Projector",
            Self::AdvancedPbr3D => "Advanced PBR 3D",
            Self::ReflectionProbe3D => "Reflection Probe",
            Self::PostProcessVolume3D => "Post-Process Volume 3D",
            Self::VirtualCamera2D => "Virtual Camera 2D",
            Self::AnimationPlayer2D => "Animation Player 2D",
            Self::TimelineDirector => "Timeline Director",
            Self::HumanoidAvatar3D => "Humanoid Avatar 3D",
            Self::Tilemap => "Tilemap",
            Self::SpriteSkin2D => "Sprite Skin 2D",
            Self::WaterSurface3D => "Water Surface 3D",
            Self::FoliageSway3D => "Foliage Sway 3D",
            Self::InstancedFoliage3D => "Instanced Foliage 3D",
            Self::Terrain3D => "Terrain 3D",
            Self::BakedLightmap3D => "Baked Lightmap 3D",
            Self::BehaviorTreeAgent3D => "Behavior Tree Agent 3D",
            Self::AiPerception3D => "AI Perception 3D",
            Self::AiStimulusSource3D => "AI Stimulus Source 3D",
            Self::Vehicle3D => "Vehicle 3D",
            Self::Cloth3D => "Cloth 3D",
            Self::SoftBody3D => "Soft Body 3D",
            Self::NetworkObject3D => "Network Object 3D",
            Self::NetworkTransform3D => "Network Transform 3D",
            Self::TilemapCollider2D => "Tilemap Collider 2D",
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
            Self::CharacterController3D => me_scene::physics_3d_inspector::CHARACTER_CONTROLLER_3D.label,
            Self::RigidBody2D => "Rigidbody 2D",
            Self::Collider2D => "Collider 2D",
            Self::AudioSource => "Audio Source",
            Self::AudioListener => "Audio Listener",
            Self::Timeline => "Timeline Player",
            Self::Animator => "Animator Controller",
            Self::NavSurface3D => "NavMesh Surface 3D",
            Self::NavAgent3D => "NavMesh Agent 3D",
            Self::NavLink3D => "NavMesh Link 3D",
            Self::NavObstacle3D => "NavMesh Obstacle 3D",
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
    SurfaceShaderPick,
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
    StaticFlagsPick,
    FieldContext,
    #[allow(dead_code)]
    ComponentPresets,
    InspectorPanelMenu,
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
    AssetPackages,
    AssetTransfer,
    SpriteDraftLeave,
    QuickSearch,
    SceneOpen,
    SceneSaveAs,
    SceneRecovery,
    GameResolution,
    GameSafeArea,
    LayoutProfiles,
    Extensions,
    SceneLeave,
    AudioMixerLeave,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SettingsCategory {
    Player,
    InputActions,
    AudioMixer,
    TextFonts,
    Localization,
    #[default]
    QualityUrp,
    Physics,
    Navigation,
    Time,
    Editor,
    TagsLayers,
    Scenes,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuildTarget {
    WindowsX64,
    Linux,
    MacOs,
    WebWasm,
    AndroidApk,
}

impl Default for BuildTarget {
    fn default() -> Self {
        if cfg!(target_os = "linux") { Self::Linux }
        else if cfg!(target_os = "macos") { Self::MacOs }
        else { Self::WindowsX64 }
    }
}

impl BuildTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsX64 => "Windows x64 (Standalone)",
            Self::Linux => "Linux (Standalone)",
            Self::MacOs => "macOS (App Bundle)",
            Self::WebWasm => "WebAssembly (WebGPU)",
            Self::AndroidApk => "Android (APK / Vulkan)",
        }
    }

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::WindowsX64 => "windows",
            Self::Linux => "linux",
            Self::MacOs => "macos",
            Self::WebWasm => "web-wasm",
            Self::AndroidApk => "android-apk",
        }
    }

    pub fn is_desktop(self) -> bool { matches!(self, Self::WindowsX64 | Self::Linux | Self::MacOs) }

    pub fn supports_profile(self) -> bool { !self.is_desktop() }

    pub(crate) fn desktop_card(self) -> &'static str {
        match self {
            Self::Linux => "BuildTarget_Linux",
            Self::MacOs => "BuildTarget_MacOs",
            _ => "BuildTarget_Win",
        }
    }

    pub(crate) fn host_issue(self) -> Option<&'static str> {
        match self {
            Self::WindowsX64 if !cfg!(all(windows, target_arch = "x86_64")) => Some("Windows x64 packaging requires a Windows x64 editor."),
            Self::Linux if !cfg!(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))) => Some("Linux packaging requires a Linux x86_64 or arm64 editor."),
            Self::MacOs if !cfg!(all(target_os = "macos", any(target_arch = "x86_64", target_arch = "aarch64"))) => Some("macOS packaging requires an Intel or Apple silicon macOS editor."),
            _ => None,
        }
    }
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
        accent: pk::ACCENT,
        text_primary: pk::HI,
        text_muted: pk::MUTED,
        corner_radius: 3.0,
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
