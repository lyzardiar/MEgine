use crate::{PROJECT_FILE, Project, ProjectError, ProjectManifest, Result, ron_fields};
use std::path::Path;

const UNSUPPORTED: &str = "Cannot locate the engine binding safely. Edit meproject.ron directly.";
const ANNOTATED: &str = "The engine build contains comments. Edit meproject.ron directly to preserve them.";

impl Project {
    /// Patch the engine binding in a validated manifest revision without touching the filesystem.
    pub fn edit_engine_binding(expected: &[u8], version: &str, build: Option<&str>) -> Result<Vec<u8>> {
        let original = ProjectManifest::from_ron_bytes(expected)?;
        if original.engine_version == version && original.engine_build.as_deref() == build { return Ok(expected.to_vec()); }
        let path = Path::new(PROJECT_FILE);
        let next = edit_fields(expected, &original, version, build).map_err(|error| ProjectError::at("CannotPreserveManifest", path, error))?;
        let parsed = ProjectManifest::from_ron_bytes(&next)?;
        if parsed.engine_version != version || parsed.engine_build.as_deref() != build {
            return Err(ProjectError::at("CannotPreserveManifest", path, "The edited engine binding did not round-trip."));
        }
        Ok(next)
    }
}

fn edit_fields(source: &[u8], original: &ProjectManifest, version: &str, build: Option<&str>) -> std::result::Result<Vec<u8>, String> {
    let source = std::str::from_utf8(source).map_err(|error| error.to_string())?;
    let fields = ron_fields::top_level_fields(source, ["engine_version", "engine_build"]).map_err(|_| UNSUPPORTED)?;
    let [version_field, build_field] = &fields.values;
    let mut edits = Vec::new();
    if original.engine_version != version {
        let field = version_field.as_ref().filter(|field| !field.comment).ok_or(UNSUPPORTED)?;
        edits.push((field.range.clone(), ron::to_string(&version).map_err(|error| error.to_string())?));
    }
    if original.engine_build.as_deref() != build {
        match (build_field, original.engine_build.as_ref(), build) {
            (Some(field), Some(_), Some(build)) => {
                let start = field.range.start;
                let payload = ron_fields::option_payload(&source[field.range.clone()]).map_err(|_| UNSUPPORTED)?;
                edits.push((start + payload.start..start + payload.end, ron::to_string(&build).map_err(|error| error.to_string())?));
            }
            (Some(field), _, _) => {
                if field.comment { return Err(ANNOTATED.into()); }
                edits.push((field.range.clone(), ron::to_string(&build).map_err(|error| error.to_string())?));
            }
            (None, None, Some(_)) => {
                let text = ron::to_string(&build).map_err(|error| error.to_string())?;
                fields.insert(&mut edits, source, "engine_build", &text);
            }
            _ => return Err(UNSUPPORTED.into()),
        }
    }
    Ok(ron_fields::apply(source, edits))
}

#[cfg(test)]
mod tests;
