//! Authored shader references and optional validation of portable PBR hooks.
use me_base::AssetGuid;
use std::path::Path;

#[cfg(feature = "surface-shader")]
pub mod graph;
#[cfg(feature = "surface-shader")]
mod index;
#[cfg(feature = "surface-shader")]
mod program;
#[cfg(feature = "surface-shader")]
mod properties;
#[cfg(feature = "surface-shader")]
mod render_state;
#[cfg(feature = "surface-shader")]
pub use index::{Index, Source, SubGraphDependency};
#[cfg(feature = "surface-shader")]
pub use program::{MAX_BYTES, Program, validate, validate_with};
#[cfg(feature = "surface-shader")]
pub use properties::{
    CompileStats, GraphDiagnostic, GraphGroup, GraphKeyword, GraphProperty, GraphPropertyKind,
    MAX_PROPERTY_FLOATS, PropertyId, PropertyLayout, PropertySlot, StickyNote,
};
#[cfg(feature = "surface-shader")]
pub use render_state::{
    BlendMode, CullMode, DepthCompare, QUEUE_ALPHA_TEST, QUEUE_BACKGROUND, QUEUE_GEOMETRY,
    QUEUE_OVERLAY, QUEUE_TRANSPARENT, RenderState,
};

pub const SUBGRAPH_EXTENSION: &str = ".mgraph.ron";

pub fn is_shader(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("wgsl"))
}

pub fn is_subgraph(path: &str) -> bool {
    let ext = SUBGRAPH_EXTENSION.as_bytes();
    path.len() >= ext.len() && path.as_bytes()[path.len() - ext.len()..].eq_ignore_ascii_case(ext)
}

pub fn is_surface_asset(path: &str) -> bool {
    is_shader(path) || is_subgraph(path)
}

pub fn validate_reference(guid: Option<AssetGuid>, hint: &str) -> Result<(), String> {
    if guid.is_some_and(|id| id.is_zero()) || hint.is_empty() && guid.is_none() || !hint.is_empty() && !is_shader(hint) {
        return Err(format!("Invalid surface shader reference: {hint}"));
    }
    if !hint.is_empty() { normalize(hint, true)?; }
    Ok(())
}

pub fn validate_subgraph_reference(guid: Option<AssetGuid>, hint: &str) -> Result<(), String> {
    if guid.is_some_and(|id| id.is_zero()) || hint.is_empty() && guid.is_none() || !hint.is_empty() && !is_subgraph(hint) {
        return Err(format!("Invalid surface subgraph reference: {hint}"));
    }
    if !hint.is_empty() { normalize(hint, true)?; }
    Ok(())
}

fn normalize(path: &str, flat: bool) -> Result<String, String> {
    let path = path.replace('\\', "/");
    me_project::relative_path(Path::new(&path)).map_err(|error| error.to_string())?;
    let root = path.split('/').next().unwrap_or_default();
    if (!flat && root != "assets") || path.split('/').any(|part| part.starts_with('.'))
        || ["Library", "target", "tmp", "ProjectSettings"].iter().any(|dir| root.eq_ignore_ascii_case(dir))
    {
        return Err(format!("Invalid surface shader path: {path}"));
    }
    Ok(path)
}
