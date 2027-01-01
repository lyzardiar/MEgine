//! Searchable catalog of Shader Graph v4 nodes for editor fuzzy-search menus.
use super::{Channel, ColorBlendMode, CompareOp, CustomFunctionSpec, Kind, Port, Slot};

#[derive(Clone, Copy)]
pub struct NodeCatalogEntry {
    pub category: &'static str,
    pub label: &'static str,
    pub keywords: &'static str,
    pub kind: fn() -> Kind,
}

static CATALOG: &[NodeCatalogEntry] = &[
    // Input
    NodeCatalogEntry { category: "Input", label: "UV", keywords: "uv texcoord", kind: || Kind::Uv },
    NodeCatalogEntry { category: "Input", label: "Time", keywords: "time clock seconds", kind: || Kind::Time },
    NodeCatalogEntry { category: "Input", label: "Sin Time", keywords: "time sin wave", kind: || Kind::SinTime },
    NodeCatalogEntry { category: "Input", label: "Cos Time", keywords: "time cos wave", kind: || Kind::CosTime },
    NodeCatalogEntry { category: "Input", label: "World Position", keywords: "world pos position", kind: || Kind::WorldPos },
    NodeCatalogEntry { category: "Input", label: "World Normal", keywords: "world normal", kind: || Kind::WorldNormal },
    NodeCatalogEntry { category: "Input", label: "View Direction", keywords: "view dir camera", kind: || Kind::ViewDir },
    NodeCatalogEntry { category: "Input", label: "Camera Position", keywords: "camera pos eye", kind: || Kind::CameraPos },
    NodeCatalogEntry { category: "Input", label: "Screen Position", keywords: "screen pos ndc", kind: || Kind::ScreenPos },
    NodeCatalogEntry { category: "Input", label: "Front Facing", keywords: "facing front back", kind: || Kind::Facing },
    NodeCatalogEntry { category: "Input", label: "Fresnel", keywords: "fresnel rim edge", kind: || Kind::Fresnel },
    // Constant
    NodeCatalogEntry { category: "Constant", label: "Float", keywords: "float scalar number const", kind: || Kind::Float(0.0) },
    NodeCatalogEntry { category: "Constant", label: "Color", keywords: "color rgb const", kind: || Kind::Color([1.0, 1.0, 1.0]) },
    NodeCatalogEntry { category: "Constant", label: "Vec3", keywords: "vec3 vector const", kind: || Kind::Vec3Const([0.0, 0.0, 0.0]) },
    NodeCatalogEntry { category: "Constant", label: "Vec4", keywords: "vec4 vector rgba const", kind: || Kind::Vec4Const([0.0, 0.0, 0.0, 1.0]) },
    NodeCatalogEntry { category: "Constant", label: "Bool", keywords: "bool boolean flag const", kind: || Kind::BoolConst(false) },
    // Texture
    NodeCatalogEntry { category: "Texture", label: "Sample Albedo", keywords: "texture sample albedo base", kind: || Kind::Sample(Slot::Albedo) },
    NodeCatalogEntry { category: "Texture", label: "Sample Normal", keywords: "texture sample normal bump", kind: || Kind::Sample(Slot::Normal) },
    NodeCatalogEntry { category: "Texture", label: "Sample ORM", keywords: "texture sample orm roughness metallic", kind: || Kind::Sample(Slot::Orm) },
    NodeCatalogEntry { category: "Texture", label: "Sample Emissive", keywords: "texture sample emissive glow", kind: || Kind::Sample(Slot::Emissive) },
    NodeCatalogEntry { category: "Texture", label: "Triplanar Albedo", keywords: "triplanar world projection albedo", kind: || Kind::TriplanarSample(Slot::Albedo) },
    NodeCatalogEntry { category: "Texture", label: "Triplanar Normal", keywords: "triplanar world projection normal", kind: || Kind::TriplanarSample(Slot::Normal) },
    NodeCatalogEntry { category: "Texture", label: "Triplanar ORM", keywords: "triplanar world projection orm", kind: || Kind::TriplanarSample(Slot::Orm) },
    NodeCatalogEntry { category: "Texture", label: "Triplanar Emissive", keywords: "triplanar world projection emissive", kind: || Kind::TriplanarSample(Slot::Emissive) },
    // Math
    NodeCatalogEntry { category: "Math", label: "Add", keywords: "add plus sum", kind: || Kind::Add },
    NodeCatalogEntry { category: "Math", label: "Subtract", keywords: "sub subtract minus", kind: || Kind::Subtract },
    NodeCatalogEntry { category: "Math", label: "Multiply", keywords: "mul multiply times", kind: || Kind::Multiply },
    NodeCatalogEntry { category: "Math", label: "Divide", keywords: "div divide", kind: || Kind::Divide },
    NodeCatalogEntry { category: "Math", label: "Power", keywords: "pow power exponent", kind: || Kind::Power },
    NodeCatalogEntry { category: "Math", label: "Sqrt", keywords: "sqrt root", kind: || Kind::Sqrt },
    NodeCatalogEntry { category: "Math", label: "Abs", keywords: "abs absolute", kind: || Kind::Abs },
    NodeCatalogEntry { category: "Math", label: "Negate", keywords: "neg negate minus", kind: || Kind::Negate },
    NodeCatalogEntry { category: "Math", label: "Sign", keywords: "sign", kind: || Kind::Sign },
    NodeCatalogEntry { category: "Math", label: "Floor", keywords: "floor", kind: || Kind::Floor },
    NodeCatalogEntry { category: "Math", label: "Ceil", keywords: "ceil ceiling", kind: || Kind::Ceil },
    NodeCatalogEntry { category: "Math", label: "Round", keywords: "round", kind: || Kind::Round },
    NodeCatalogEntry { category: "Math", label: "Fract", keywords: "fract frac", kind: || Kind::Fract },
    NodeCatalogEntry { category: "Math", label: "Modulo", keywords: "mod modulo remainder", kind: || Kind::Modulo },
    NodeCatalogEntry { category: "Math", label: "Min", keywords: "min minimum", kind: || Kind::Min },
    NodeCatalogEntry { category: "Math", label: "Max", keywords: "max maximum", kind: || Kind::Max },
    NodeCatalogEntry { category: "Math", label: "Clamp", keywords: "clamp range limit", kind: || Kind::Clamp },
    NodeCatalogEntry { category: "Math", label: "Saturate", keywords: "saturate clamp 01", kind: || Kind::Saturate },
    NodeCatalogEntry { category: "Math", label: "One Minus", keywords: "one minus invert 1-x", kind: || Kind::OneMinus },
    NodeCatalogEntry { category: "Math", label: "Lerp", keywords: "lerp mix interpolate", kind: || Kind::Lerp },
    NodeCatalogEntry { category: "Math", label: "Inverse Lerp", keywords: "inverse lerp unlerp", kind: || Kind::InverseLerp },
    NodeCatalogEntry { category: "Math", label: "Smoothstep", keywords: "smoothstep hermite", kind: || Kind::Smoothstep },
    NodeCatalogEntry { category: "Math", label: "Step", keywords: "step threshold", kind: || Kind::Step },
    NodeCatalogEntry { category: "Math", label: "Remap", keywords: "remap fit range", kind: || Kind::Remap },
    NodeCatalogEntry { category: "Math", label: "Posterize", keywords: "posterize quantize toon", kind: || Kind::Posterize },
    NodeCatalogEntry { category: "Math", label: "Exp", keywords: "exp exponential", kind: || Kind::Exp },
    NodeCatalogEntry { category: "Math", label: "Log2", keywords: "log log2 logarithm", kind: || Kind::Log2 },
    NodeCatalogEntry { category: "Math", label: "Sin", keywords: "sin sine trig", kind: || Kind::Sin },
    NodeCatalogEntry { category: "Math", label: "Cos", keywords: "cos cosine trig", kind: || Kind::Cos },
    NodeCatalogEntry { category: "Math", label: "Tan", keywords: "tan tangent trig", kind: || Kind::Tan },
    NodeCatalogEntry { category: "Math", label: "Atan2", keywords: "atan atan2 angle trig", kind: || Kind::Atan2 },
    // Vector
    NodeCatalogEntry { category: "Vector", label: "Combine Vec2", keywords: "vec2 split combine uv", kind: || Kind::Vec2 },
    NodeCatalogEntry { category: "Vector", label: "Combine Vec3", keywords: "vec3 rgb combine", kind: || Kind::Vec3 },
    NodeCatalogEntry { category: "Vector", label: "Combine Vec4", keywords: "vec4 rgba combine", kind: || Kind::Vec4 },
    NodeCatalogEntry { category: "Vector", label: "Split U", keywords: "u x split", kind: || Kind::U },
    NodeCatalogEntry { category: "Vector", label: "Split V", keywords: "v y split", kind: || Kind::V },
    NodeCatalogEntry { category: "Vector", label: "Channel R", keywords: "r red split channel", kind: || Kind::Channel(Channel::R) },
    NodeCatalogEntry { category: "Vector", label: "Channel G", keywords: "g green split channel", kind: || Kind::Channel(Channel::G) },
    NodeCatalogEntry { category: "Vector", label: "Channel B", keywords: "b blue split channel", kind: || Kind::Channel(Channel::B) },
    NodeCatalogEntry { category: "Vector", label: "Channel A", keywords: "a alpha split channel", kind: || Kind::Channel(Channel::A) },
    NodeCatalogEntry { category: "Vector", label: "Dot", keywords: "dot product", kind: || Kind::Dot },
    NodeCatalogEntry { category: "Vector", label: "Cross", keywords: "cross product", kind: || Kind::Cross },
    NodeCatalogEntry { category: "Vector", label: "Normalize", keywords: "normalize unit", kind: || Kind::Normalize },
    NodeCatalogEntry { category: "Vector", label: "Length", keywords: "length magnitude", kind: || Kind::Length },
    NodeCatalogEntry { category: "Vector", label: "Distance", keywords: "distance dist", kind: || Kind::Distance },
    NodeCatalogEntry { category: "Vector", label: "Reflect", keywords: "reflect mirror", kind: || Kind::Reflect },
    NodeCatalogEntry { category: "Vector", label: "DDX", keywords: "ddx dpdx derivative", kind: || Kind::Ddx },
    NodeCatalogEntry { category: "Vector", label: "DDY", keywords: "ddy dpdy derivative", kind: || Kind::Ddy },
    NodeCatalogEntry { category: "Vector", label: "Reroute", keywords: "reroute knot dot wire", kind: || Kind::Reroute(Port::Float) },
    // UV
    NodeCatalogEntry { category: "UV", label: "Tiling and Offset", keywords: "uv tiling offset scale pan", kind: || Kind::TilingAndOffset },
    NodeCatalogEntry { category: "UV", label: "Rotate UV", keywords: "uv rotate angle spin", kind: || Kind::RotateUv },
    NodeCatalogEntry { category: "UV", label: "Polar Coordinates", keywords: "uv polar radial", kind: || Kind::PolarCoordinates },
    NodeCatalogEntry { category: "UV", label: "Radial Shear", keywords: "uv radial shear warp", kind: || Kind::RadialShear },
    NodeCatalogEntry { category: "UV", label: "Twirl", keywords: "uv twirl swirl spiral", kind: || Kind::Twirl },
    NodeCatalogEntry { category: "UV", label: "Flipbook", keywords: "uv flipbook sprite sheet anim", kind: || Kind::Flipbook },
    NodeCatalogEntry { category: "UV", label: "Spherize", keywords: "uv spherize bulge lens", kind: || Kind::Spherize },
    NodeCatalogEntry { category: "UV", label: "Parallax Offset", keywords: "uv parallax height depth", kind: || Kind::ParallaxOffset },
    // Procedural
    NodeCatalogEntry { category: "Procedural", label: "Value Noise", keywords: "noise value procedural", kind: || Kind::ValueNoise },
    NodeCatalogEntry { category: "Procedural", label: "Gradient Noise", keywords: "noise gradient perlin procedural", kind: || Kind::GradientNoise },
    NodeCatalogEntry { category: "Procedural", label: "Voronoi", keywords: "noise voronoi cellular worley", kind: || Kind::Voronoi },
    NodeCatalogEntry { category: "Procedural", label: "FBM Noise", keywords: "noise fbm fractal octaves", kind: || Kind::FbmNoise },
    NodeCatalogEntry { category: "Procedural", label: "Checkerboard", keywords: "checker pattern grid procedural", kind: || Kind::Checkerboard },
    NodeCatalogEntry { category: "Procedural", label: "Brick", keywords: "brick wall tile pattern", kind: || Kind::Brick },
    NodeCatalogEntry { category: "Procedural", label: "Circle SDF", keywords: "sdf circle shape disc", kind: || Kind::CircleSdf },
    NodeCatalogEntry { category: "Procedural", label: "Rounded Rect SDF", keywords: "sdf rect box rounded shape", kind: || Kind::RoundedRectSdf },
    // Color
    NodeCatalogEntry { category: "Color", label: "Add RGB", keywords: "color rgb add", kind: || Kind::AddRgb },
    NodeCatalogEntry { category: "Color", label: "Multiply RGB", keywords: "color rgb multiply tint", kind: || Kind::MultiplyRgb },
    NodeCatalogEntry { category: "Color", label: "Scale RGB", keywords: "color rgb scale brightness", kind: || Kind::Scale },
    NodeCatalogEntry { category: "Color", label: "Mix RGB", keywords: "color rgb mix lerp blend", kind: || Kind::Mix },
    NodeCatalogEntry { category: "Color", label: "HSV to RGB", keywords: "hsv rgb color convert", kind: || Kind::HsvToRgb },
    NodeCatalogEntry { category: "Color", label: "RGB to HSV", keywords: "rgb hsv color convert", kind: || Kind::RgbToHsv },
    NodeCatalogEntry { category: "Color", label: "Hue Shift", keywords: "hue shift color rotate", kind: || Kind::HueShift },
    NodeCatalogEntry { category: "Color", label: "Saturation", keywords: "saturation desaturate color", kind: || Kind::Saturation },
    NodeCatalogEntry { category: "Color", label: "Contrast", keywords: "contrast color", kind: || Kind::Contrast },
    NodeCatalogEntry { category: "Color", label: "Luminance", keywords: "luminance grayscale luma", kind: || Kind::Luminance },
    NodeCatalogEntry { category: "Color", label: "Blend Overlay", keywords: "blend overlay color", kind: || Kind::BlendColor(ColorBlendMode::Overlay) },
    NodeCatalogEntry { category: "Color", label: "Blend Screen", keywords: "blend screen color", kind: || Kind::BlendColor(ColorBlendMode::Screen) },
    NodeCatalogEntry { category: "Color", label: "Blend Soft Light", keywords: "blend soft light color", kind: || Kind::BlendColor(ColorBlendMode::SoftLight) },
    NodeCatalogEntry { category: "Color", label: "Blend Hard Light", keywords: "blend hard light color", kind: || Kind::BlendColor(ColorBlendMode::HardLight) },
    NodeCatalogEntry { category: "Color", label: "Blend Darken", keywords: "blend darken color", kind: || Kind::BlendColor(ColorBlendMode::Darken) },
    NodeCatalogEntry { category: "Color", label: "Blend Lighten", keywords: "blend lighten color", kind: || Kind::BlendColor(ColorBlendMode::Lighten) },
    NodeCatalogEntry { category: "Color", label: "Blend Difference", keywords: "blend difference color", kind: || Kind::BlendColor(ColorBlendMode::Difference) },
    NodeCatalogEntry { category: "Color", label: "Blend Color Burn", keywords: "blend color burn", kind: || Kind::BlendColor(ColorBlendMode::ColorBurn) },
    NodeCatalogEntry { category: "Color", label: "Blend Color Dodge", keywords: "blend color dodge", kind: || Kind::BlendColor(ColorBlendMode::ColorDodge) },
    // Normal
    NodeCatalogEntry { category: "Normal", label: "Normal Strength", keywords: "normal strength bump", kind: || Kind::NormalStrength },
    NodeCatalogEntry { category: "Normal", label: "Normal Blend", keywords: "normal blend rnm", kind: || Kind::NormalBlend },
    NodeCatalogEntry { category: "Normal", label: "Normal From Height", keywords: "normal height derivative bump", kind: || Kind::NormalFromHeight },
    // Logic
    NodeCatalogEntry { category: "Logic", label: "Branch", keywords: "branch if select bool", kind: || Kind::Branch },
    NodeCatalogEntry { category: "Logic", label: "Compare Equal", keywords: "compare equal eq ==", kind: || Kind::Compare(CompareOp::Equal) },
    NodeCatalogEntry { category: "Logic", label: "Compare Less", keywords: "compare less lt <", kind: || Kind::Compare(CompareOp::Less) },
    NodeCatalogEntry { category: "Logic", label: "Compare Greater", keywords: "compare greater gt >", kind: || Kind::Compare(CompareOp::Greater) },
    NodeCatalogEntry { category: "Logic", label: "Keyword Branch", keywords: "keyword branch static toggle", kind: || Kind::KeywordBranch("KEYWORD".into()) },
    // Custom / Output
    NodeCatalogEntry { category: "Utility", label: "Custom Function", keywords: "custom wgsl code expr", kind: || Kind::Custom(CustomFunctionSpec::default_preset()) },
    NodeCatalogEntry { category: "Output", label: "PBR Master", keywords: "output pbr master", kind: || Kind::Pbr },
    NodeCatalogEntry { category: "Output", label: "Unlit Master", keywords: "output unlit master", kind: || Kind::Unlit },
    NodeCatalogEntry { category: "Output", label: "Tint Output", keywords: "output tint legacy", kind: || Kind::Tint },
];

pub fn node_catalog() -> &'static [NodeCatalogEntry] {
    CATALOG
}

pub fn search_catalog(query: &str) -> Vec<&'static NodeCatalogEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return CATALOG.iter().collect();
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    CATALOG
        .iter()
        .filter(|entry| {
            let cat = entry.category.to_ascii_lowercase();
            let lbl = entry.label.to_ascii_lowercase();
            let kw = entry.keywords.to_ascii_lowercase();
            terms.iter().all(|t| lbl.contains(t) || kw.contains(t) || cat.contains(t))
        })
        .collect()
}
