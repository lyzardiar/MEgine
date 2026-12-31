use super::{Path, disk};

pub(super) fn visit(name: &str, path: &Path, remaining: &mut u64, mut emit: impl FnMut(&str) -> Result<(), String>) -> Result<(), String> {
    let bytes = disk::read_document(path, remaining)?;
    let source = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
    me_script::visit_script_imports(name, source, |module| {
        if !module.starts_with("assets/") { return Err(format!("Script import escapes assets/ · {module}")); }
        emit(module)
    })
}
