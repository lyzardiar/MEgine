use crate::{ScriptEntityRef, ScriptFieldValue as Field};

macro_rules! field_types {
    ($($scalar:ident, $list:ident, $name:literal, $pattern:pat, $default:expr;)+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum ScriptFieldType { $($scalar,)+ $($list,)+ }

        impl ScriptFieldType {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$scalar => $name, Self::$list => concat!($name, "[]"),)+ }
            }

            pub fn parse(name: &str) -> Option<Self> {
                match name { $($name => Some(Self::$scalar), concat!($name, "[]") => Some(Self::$list),)+ _ => None }
            }

            pub fn of(value: &Field) -> Self {
                match value { $($pattern => Self::$scalar, Field::$list(_) => Self::$list,)+ }
            }

            pub fn element_type(self) -> Option<Self> {
                match self { $(Self::$list => Some(Self::$scalar),)+ _ => None }
            }

            pub fn list_type(self) -> Option<Self> {
                match self { $(Self::$scalar => Some(Self::$list),)+ _ => None }
            }

            pub fn empty_value(self) -> Field {
                match self { $(Self::$scalar => $default, Self::$list => Field::$list(Vec::new()),)+ }
            }
        }
    };
}

field_types! {
    Bool, BoolList, "bool", Field::Bool(_), Field::Bool(false);
    I32, I32List, "i32", Field::I32(_), Field::I32(0);
    F32, F32List, "f32", Field::F32(_), Field::F32(0.0);
    Vec2, Vec2List, "vec2", Field::Vec2(_), Field::Vec2([0.0; 2]);
    Vec3, Vec3List, "vec3", Field::Vec3(_), Field::Vec3([0.0; 3]);
    Color, ColorList, "color", Field::Color(_), Field::Color([1.0; 4]);
    String, StringList, "string", Field::Str(_), Field::Str(String::new());
    Entity, EntityList, "entity", Field::EntityRef(_), Field::EntityRef(ScriptEntityRef::Unassigned);
    Asset, AssetList, "asset", Field::AssetRef { .. }, Field::AssetRef { guid: None, path: String::new() };
}

impl ScriptFieldType {
    pub(crate) fn valid_list_number(self, value: f64) -> bool {
        match self {
            Self::I32 => (i32::MIN as f64..=i32::MAX as f64).contains(&value) && value.fract() == 0.0,
            Self::F32 => (value as f32).is_finite(),
            _ => true,
        }
    }

    pub fn supports_hdr(self) -> bool {
        matches!(self, Self::Color | Self::ColorList)
    }
}

macro_rules! components {
    ($($kind:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum ScriptComponentType { $($kind,)+ }

        impl ScriptComponentType {
            pub(crate) const ALL: [Self; 19] = [$(Self::$kind,)+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$kind => stringify!($kind),)+ }
            }

            pub fn parse(name: &str) -> Option<Self> {
                match name { $(stringify!($kind) => Some(Self::$kind),)+ _ => None }
            }
        }
    };
}

components!(CharacterController3D, Text, Image, Button, AudioSource, Animator, Camera, Rigidbody3D, Light, ParticleSystem3D, MeshRenderer, Canvas, RectTransform, CanvasGroup, Slider, Toggle, InputField, ProgressBar, Dropdown);
