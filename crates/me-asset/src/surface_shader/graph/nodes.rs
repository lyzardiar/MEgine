//! Node metadata, version classification, port signatures, and required-input rules.
use super::{Channel, CustomPort, Kind, Port, PropertyLayout, Slot};
use std::borrow::Cow;

impl Kind {
    pub(super) fn extended(&self) -> bool {
        matches!(
            self,
            Self::Sample(_) | Self::Channel(Channel::R | Channel::G | Channel::B) | Self::Time | Self::Sin | Self::Vec2 | Self::Pbr
                | Self::TilingAndOffset | Self::OneMinus | Self::Saturate | Self::Subtract | Self::ValueNoise | Self::Fresnel
        )
    }

    pub(super) fn is_v3(&self) -> bool {
        matches!(self, Self::Custom(_) | Self::SubGraph(_) | Self::SubGraphInput(_) | Self::SubGraphOutput)
    }

    pub fn is_v4(&self) -> bool {
        matches!(
            self,
            Self::Channel(Channel::A)
                | Self::Property(_) | Self::KeywordBranch(_) | Self::Vec3Const(_) | Self::Vec4Const(_) | Self::BoolConst(_)
                | Self::WorldPos | Self::WorldNormal | Self::ViewDir | Self::CameraPos | Self::ScreenPos | Self::Facing
                | Self::SinTime | Self::CosTime
                | Self::Divide | Self::Power | Self::Sqrt | Self::Abs | Self::Negate | Self::Sign
                | Self::Floor | Self::Ceil | Self::Round | Self::Fract | Self::Modulo | Self::Min | Self::Max
                | Self::Clamp | Self::Lerp | Self::InverseLerp | Self::Smoothstep | Self::Step | Self::Remap
                | Self::Posterize | Self::Exp | Self::Log2 | Self::Cos | Self::Tan | Self::Atan2
                | Self::Vec3 | Self::Vec4 | Self::Dot | Self::Cross | Self::Normalize | Self::Length
                | Self::Distance | Self::Reflect | Self::Ddx | Self::Ddy | Self::Reroute(_)
                | Self::RotateUv | Self::PolarCoordinates | Self::RadialShear | Self::Twirl | Self::Flipbook
                | Self::Spherize | Self::ParallaxOffset | Self::TriplanarSample(_) | Self::GradientNoise
                | Self::Voronoi | Self::FbmNoise | Self::Checkerboard | Self::Brick | Self::CircleSdf | Self::RoundedRectSdf
                | Self::HsvToRgb | Self::RgbToHsv | Self::HueShift | Self::Saturation | Self::Contrast
                | Self::Luminance | Self::BlendColor(_) | Self::NormalStrength | Self::NormalBlend
                | Self::NormalFromHeight | Self::Branch | Self::Compare(_) | Self::Unlit
        )
    }

    pub fn uses_v2_runtime(&self) -> bool {
        self.extended() || matches!(self, Self::Custom(_) | Self::SubGraph(_)) || self.is_v4()
    }

    pub fn is_master_output(&self) -> bool {
        matches!(self, Self::Tint | Self::Pbr | Self::Unlit)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Uv => "UV",
            Self::U => "U",
            Self::V => "V",
            Self::Float(_) => "Float",
            Self::Color(_) => "Color",
            Self::Rgb => "RGB",
            Self::Add => "Add",
            Self::Multiply => "Multiply",
            Self::AddRgb => "Add RGB",
            Self::MultiplyRgb => "Multiply RGB",
            Self::Scale => "Scale",
            Self::Mix => "Mix",
            Self::Tint => "Tint",
            Self::Sample(slot) => match slot {
                Slot::Albedo => "Sample Albedo",
                Slot::Normal => "Sample Normal",
                Slot::Orm => "Sample ORM",
                Slot::Emissive => "Sample Emissive",
            },
            Self::Channel(channel) => match channel {
                Channel::R => "Channel R",
                Channel::G => "Channel G",
                Channel::B => "Channel B",
                Channel::A => "Channel A",
            },
            Self::Time => "Time",
            Self::Sin => "Sin",
            Self::Vec2 => "Vec2",
            Self::Pbr => "PBR",
            Self::TilingAndOffset => "UV Tiling and Offset",
            Self::OneMinus => "One Minus",
            Self::Saturate => "Saturate",
            Self::Subtract => "Subtract",
            Self::ValueNoise => "Value Noise",
            Self::Fresnel => "Fresnel",
            Self::Custom(_) => "Custom",
            Self::SubGraph(_) => "SubGraph",
            Self::SubGraphInput(_) => "Input",
            Self::SubGraphOutput => "Output",
            Self::Property(_) => "Property",
            Self::KeywordBranch(_) => "Keyword Branch",
            Self::Vec3Const(_) => "Vec3",
            Self::Vec4Const(_) => "Vec4",
            Self::BoolConst(_) => "Bool",
            Self::WorldPos => "World Position",
            Self::WorldNormal => "World Normal",
            Self::ViewDir => "View Direction",
            Self::CameraPos => "Camera Position",
            Self::ScreenPos => "Screen Position",
            Self::Facing => "Front Facing",
            Self::SinTime => "Sin Time",
            Self::CosTime => "Cos Time",
            Self::Divide => "Divide",
            Self::Power => "Power",
            Self::Sqrt => "Sqrt",
            Self::Abs => "Abs",
            Self::Negate => "Negate",
            Self::Sign => "Sign",
            Self::Floor => "Floor",
            Self::Ceil => "Ceil",
            Self::Round => "Round",
            Self::Fract => "Fract",
            Self::Modulo => "Modulo",
            Self::Min => "Min",
            Self::Max => "Max",
            Self::Clamp => "Clamp",
            Self::Lerp => "Lerp",
            Self::InverseLerp => "Inverse Lerp",
            Self::Smoothstep => "Smoothstep",
            Self::Step => "Step",
            Self::Remap => "Remap",
            Self::Posterize => "Posterize",
            Self::Exp => "Exp",
            Self::Log2 => "Log2",
            Self::Cos => "Cos",
            Self::Tan => "Tan",
            Self::Atan2 => "Atan2",
            Self::Vec3 => "Combine Vec3",
            Self::Vec4 => "Combine Vec4",
            Self::Dot => "Dot",
            Self::Cross => "Cross",
            Self::Normalize => "Normalize",
            Self::Length => "Length",
            Self::Distance => "Distance",
            Self::Reflect => "Reflect",
            Self::Ddx => "DDX",
            Self::Ddy => "DDY",
            Self::Reroute(_) => "Reroute",
            Self::RotateUv => "Rotate UV",
            Self::PolarCoordinates => "Polar Coordinates",
            Self::RadialShear => "Radial Shear",
            Self::Twirl => "Twirl",
            Self::Flipbook => "Flipbook",
            Self::Spherize => "Spherize",
            Self::ParallaxOffset => "Parallax Offset",
            Self::TriplanarSample(slot) => match slot {
                Slot::Albedo => "Triplanar Albedo",
                Slot::Normal => "Triplanar Normal",
                Slot::Orm => "Triplanar ORM",
                Slot::Emissive => "Triplanar Emissive",
            },
            Self::GradientNoise => "Gradient Noise",
            Self::Voronoi => "Voronoi",
            Self::FbmNoise => "FBM Noise",
            Self::Checkerboard => "Checkerboard",
            Self::Brick => "Brick",
            Self::CircleSdf => "Circle SDF",
            Self::RoundedRectSdf => "Rounded Rect SDF",
            Self::HsvToRgb => "HSV to RGB",
            Self::RgbToHsv => "RGB to HSV",
            Self::HueShift => "Hue Shift",
            Self::Saturation => "Saturation",
            Self::Contrast => "Contrast",
            Self::Luminance => "Luminance",
            Self::BlendColor(mode) => mode.label(),
            Self::NormalStrength => "Normal Strength",
            Self::NormalBlend => "Normal Blend",
            Self::NormalFromHeight => "Normal From Height",
            Self::Branch => "Branch",
            Self::Compare(op) => op.label(),
            Self::Unlit => "Unlit",
        }
    }

    pub fn display_title(&self) -> String {
        match self {
            Self::Custom(spec) => spec.name.clone(),
            Self::SubGraph(r) => {
                if r.name.is_empty() {
                    r.path.rsplit('/').next().unwrap_or(&r.path).to_owned()
                } else {
                    r.name.clone()
                }
            }
            Self::SubGraphInput(i) => format!("Input {i}"),
            Self::SubGraphOutput => "Output".into(),
            Self::Property(name) => name.clone(),
            Self::KeywordBranch(name) => format!("Keyword: {name}"),
            _ => self.label().into(),
        }
    }

    pub fn input_specs(&self, subgraph_output: Option<Port>) -> Vec<(Cow<'_, str>, Port)> {
        let b = |slice: &'static [(&'static str, Port)]| -> Vec<(Cow<'_, str>, Port)> {
            slice.iter().map(|&(n, p)| (Cow::Borrowed(n), p)).collect()
        };
        match self {
            Self::Uv | Self::Time | Self::Float(_) | Self::Color(_) | Self::SubGraphInput(_)
            | Self::Property(_) | Self::Vec3Const(_) | Self::Vec4Const(_) | Self::BoolConst(_)
            | Self::WorldPos | Self::WorldNormal | Self::ViewDir | Self::CameraPos
            | Self::ScreenPos | Self::Facing | Self::SinTime | Self::CosTime => Vec::new(),

            Self::U | Self::V | Self::Sample(_) => b(&[("UV", Port::Vec2)]),
            Self::Rgb | Self::Vec3 => b(&[("R", Port::Float), ("G", Port::Float), ("B", Port::Float)]),
            Self::Vec4 => b(&[("X", Port::Float), ("Y", Port::Float), ("Z", Port::Float), ("W", Port::Float)]),
            Self::Add | Self::Multiply | Self::Subtract | Self::Divide | Self::Power
            | Self::Modulo | Self::Min | Self::Max | Self::Atan2 => b(&[("A", Port::Float), ("B", Port::Float)]),
            Self::Step => b(&[("Edge", Port::Float), ("X", Port::Float)]),
            Self::AddRgb | Self::MultiplyRgb | Self::Cross | Self::Distance | Self::NormalBlend => {
                b(&[("A", Port::Rgb), ("B", Port::Rgb)])
            }
            Self::Dot => b(&[("A", Port::Rgb), ("B", Port::Rgb)]),
            Self::Reflect => b(&[("Incident", Port::Rgb), ("Normal", Port::Rgb)]),
            Self::Scale => b(&[("RGB", Port::Rgb), ("Factor", Port::Float)]),
            Self::Mix => b(&[("A", Port::Rgb), ("B", Port::Rgb), ("Factor", Port::Float)]),
            Self::Tint | Self::Channel(Channel::R | Channel::G | Channel::B)
            | Self::Normalize | Self::Length | Self::HsvToRgb | Self::RgbToHsv | Self::Luminance => {
                b(&[("RGB", Port::Rgb)])
            }
            Self::Channel(Channel::A) => b(&[("RGBA", Port::Vec4)]),
            Self::Sin | Self::Cos | Self::Tan => b(&[("Radians", Port::Float)]),
            Self::Vec2 => b(&[("U", Port::Float), ("V", Port::Float)]),
            Self::TilingAndOffset => b(&[("UV", Port::Vec2), ("Tiling", Port::Vec2), ("Offset", Port::Vec2)]),
            Self::ValueNoise | Self::GradientNoise => b(&[("UV", Port::Vec2), ("Scale", Port::Float)]),
            Self::FbmNoise => b(&[("UV", Port::Vec2), ("Scale", Port::Float), ("Octaves", Port::Float)]),
            Self::Voronoi => b(&[("UV", Port::Vec2), ("Angle Offset", Port::Float), ("Cell Density", Port::Float)]),
            Self::Fresnel => b(&[("Power", Port::Float)]),
            Self::OneMinus | Self::Saturate | Self::Sqrt | Self::Abs | Self::Negate | Self::Sign
            | Self::Floor | Self::Ceil | Self::Round | Self::Fract | Self::Exp | Self::Log2
            | Self::Ddx | Self::Ddy => b(&[("Value", Port::Float)]),
            Self::Clamp => b(&[("Value", Port::Float), ("Min", Port::Float), ("Max", Port::Float)]),
            Self::Lerp => b(&[("A", Port::Float), ("B", Port::Float), ("T", Port::Float)]),
            Self::InverseLerp => b(&[("A", Port::Float), ("B", Port::Float), ("Value", Port::Float)]),
            Self::Smoothstep => b(&[("Edge0", Port::Float), ("Edge1", Port::Float), ("X", Port::Float)]),
            Self::Remap => b(&[
                ("Value", Port::Float), ("In Min", Port::Float), ("In Max", Port::Float),
                ("Out Min", Port::Float), ("Out Max", Port::Float),
            ]),
            Self::Posterize => b(&[("Color", Port::Rgb), ("Steps", Port::Float)]),
            Self::Reroute(port) => vec![(Cow::Borrowed("In"), *port)],
            Self::RotateUv => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Angle", Port::Float)]),
            Self::PolarCoordinates => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Radial Scale", Port::Float), ("Length Scale", Port::Float)]),
            Self::RadialShear => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Strength", Port::Vec2), ("Offset", Port::Vec2)]),
            Self::Twirl => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Strength", Port::Float), ("Offset", Port::Vec2)]),
            Self::Flipbook => b(&[("UV", Port::Vec2), ("Width", Port::Float), ("Height", Port::Float), ("Tile", Port::Float)]),
            Self::Spherize => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Strength", Port::Float), ("Offset", Port::Vec2)]),
            Self::ParallaxOffset => b(&[("UV", Port::Vec2), ("Height", Port::Float), ("Amplitude", Port::Float)]),
            Self::TriplanarSample(_) => b(&[("Position", Port::Rgb), ("Normal", Port::Rgb), ("Tile", Port::Float), ("Blend", Port::Float)]),
            Self::Checkerboard => b(&[("UV", Port::Vec2), ("Frequency", Port::Vec2), ("Color A", Port::Rgb), ("Color B", Port::Rgb)]),
            Self::Brick => b(&[
                ("UV", Port::Vec2), ("Scale", Port::Vec2), ("Mortar", Port::Float),
                ("Brick A", Port::Rgb), ("Brick B", Port::Rgb), ("Mortar Color", Port::Rgb),
            ]),
            Self::CircleSdf => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Radius", Port::Float)]),
            Self::RoundedRectSdf => b(&[("UV", Port::Vec2), ("Center", Port::Vec2), ("Size", Port::Vec2), ("Radius", Port::Float)]),
            Self::HueShift => b(&[("Color", Port::Rgb), ("Offset", Port::Float)]),
            Self::Saturation => b(&[("Color", Port::Rgb), ("Saturation", Port::Float)]),
            Self::Contrast => b(&[("Color", Port::Rgb), ("Contrast", Port::Float)]),
            Self::BlendColor(_) => b(&[("Base", Port::Rgb), ("Blend", Port::Rgb), ("Opacity", Port::Float)]),
            Self::NormalStrength => b(&[("Normal", Port::Rgb), ("Strength", Port::Float)]),
            Self::NormalFromHeight => b(&[("Height", Port::Float), ("Strength", Port::Float)]),
            Self::Branch => b(&[("Predicate", Port::Bool), ("True", Port::Rgb), ("False", Port::Rgb)]),
            Self::Compare(_) => b(&[("A", Port::Float), ("B", Port::Float)]),
            Self::KeywordBranch(_) => b(&[("True", Port::Rgb), ("False", Port::Rgb)]),
            Self::Pbr => b(&[
                ("Base Color", Port::Rgb), ("Metallic", Port::Float), ("Roughness", Port::Float),
                ("Normal", Port::Rgb), ("Emission", Port::Rgb), ("Occlusion", Port::Float),
                ("Clearcoat", Port::Float), ("Clearcoat Roughness", Port::Float),
                ("Anisotropy", Port::Float), ("Subsurface", Port::Float),
                ("Alpha", Port::Float), ("Alpha Clip", Port::Float),
                ("Specular", Port::Float), ("Anisotropy Rotation", Port::Float),
                ("Vertex Offset", Port::Rgb), ("Subsurface Color", Port::Rgb),
            ]),
            Self::Unlit => b(&[
                ("Color", Port::Rgb), ("Alpha", Port::Float),
                ("Alpha Clip", Port::Float), ("Vertex Offset", Port::Rgb),
            ]),
            Self::Custom(spec) => spec.inputs.iter().map(|p| (Cow::Borrowed(p.name.as_str()), p.port)).collect(),
            Self::SubGraph(r) => r.inputs.iter().map(|p| (Cow::Borrowed(p.name.as_str()), p.port)).collect(),
            Self::SubGraphOutput => subgraph_output.into_iter().map(|p| (Cow::Borrowed("Output"), p)).collect(),
        }
    }

    pub fn inputs(&self) -> Vec<(Cow<'_, str>, Port)> {
        self.input_specs(None)
    }

    pub fn output_port_with_props(&self, subgraph_inputs: &[CustomPort], props: &PropertyLayout) -> Option<Port> {
        match self {
            Self::Property(name) => props.slot_by_name(name).map(|s| s.port),
            _ => self.output_port(subgraph_inputs),
        }
    }

    pub fn output_port(&self, subgraph_inputs: &[CustomPort]) -> Option<Port> {
        match self {
            Self::Uv | Self::Vec2 | Self::TilingAndOffset | Self::ScreenPos
            | Self::RotateUv | Self::PolarCoordinates | Self::RadialShear | Self::Twirl
            | Self::Flipbook | Self::Spherize | Self::ParallaxOffset => Some(Port::Vec2),

            Self::U | Self::V | Self::Float(_) | Self::Add | Self::Multiply | Self::Time | Self::Sin
            | Self::Channel(_) | Self::OneMinus | Self::Saturate | Self::Subtract
            | Self::ValueNoise | Self::Fresnel | Self::Facing | Self::SinTime | Self::CosTime
            | Self::Divide | Self::Power | Self::Sqrt | Self::Abs | Self::Negate | Self::Sign
            | Self::Floor | Self::Ceil | Self::Round | Self::Fract | Self::Modulo | Self::Min | Self::Max
            | Self::Clamp | Self::Lerp | Self::InverseLerp | Self::Smoothstep | Self::Step | Self::Remap
            | Self::Exp | Self::Log2 | Self::Cos | Self::Tan | Self::Atan2
            | Self::Dot | Self::Length | Self::Distance | Self::Ddx | Self::Ddy
            | Self::GradientNoise | Self::Voronoi | Self::FbmNoise | Self::CircleSdf | Self::RoundedRectSdf
            | Self::Luminance => Some(Port::Float),

            Self::Color(_) | Self::Rgb | Self::AddRgb | Self::MultiplyRgb | Self::Scale | Self::Sample(_) | Self::Mix
            | Self::Vec3Const(_) | Self::WorldPos | Self::WorldNormal | Self::ViewDir | Self::CameraPos
            | Self::Posterize | Self::Vec3 | Self::Cross | Self::Normalize | Self::Reflect
            | Self::TriplanarSample(_) | Self::Checkerboard | Self::Brick
            | Self::HsvToRgb | Self::RgbToHsv | Self::HueShift | Self::Saturation | Self::Contrast
            | Self::BlendColor(_) | Self::NormalStrength | Self::NormalBlend | Self::NormalFromHeight
            | Self::Branch | Self::KeywordBranch(_) => Some(Port::Rgb),

            Self::Vec4Const(_) | Self::Vec4 => Some(Port::Vec4),
            Self::BoolConst(_) | Self::Compare(_) => Some(Port::Bool),
            Self::Reroute(port) => Some(*port),
            Self::Custom(spec) => Some(spec.output),
            Self::SubGraph(r) => Some(r.output),
            Self::SubGraphInput(i) => subgraph_inputs.get(usize::from(*i)).map(|p| p.port),
            Self::Property(_) | Self::Tint | Self::Pbr | Self::Unlit | Self::SubGraphOutput => None,
        }
    }

    pub fn output(&self) -> Option<Port> {
        self.output_port(&[])
    }

    pub fn required(&self, input: usize) -> bool {
        match self {
            Self::Pbr | Self::Unlit => input == 0,
            Self::Sample(_) | Self::Fresnel | Self::TriplanarSample(_) => false,
            Self::RotateUv | Self::PolarCoordinates | Self::RadialShear | Self::Twirl
            | Self::Flipbook | Self::Spherize | Self::ParallaxOffset
            | Self::GradientNoise | Self::Voronoi | Self::FbmNoise
            | Self::Checkerboard | Self::Brick | Self::CircleSdf | Self::RoundedRectSdf => input == 0,
            _ => true,
        }
    }
}
