use super::{Kind, process_output};
use std::{path::PathBuf, process::Command};

const SCRIPT: &str = r#"
on run argv
    set mode to item 1 of argv
    set titleText to item 2 of argv
    try
        if mode is "folder" then
            set chosen to choose folder with prompt titleText
        else if mode is "save" then
            set chosen to choose file name with prompt titleText default name (item 3 of argv)
        else if (count of argv) > 3 then
            set chosen to choose file with prompt titleText of type (items 4 thru -1 of argv)
        else
            set chosen to choose file with prompt titleText
        end if
        return POSIX path of chosen
    on error messageText number errorCode
        if errorCode is -128 then return ""
        error messageText number errorCode
    end try
end run
"#;

pub(super) fn choose(kind: Kind<'_>, title: &str) -> Result<Option<PathBuf>, String> {
    let (mode, name, filter) = match kind {
        Kind::Folder => ("folder", "", None),
        Kind::Open(filter) => ("open", "", filter),
        Kind::Save { name, .. } => ("save", name, None),
    };
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-e", SCRIPT, "--", mode, title, name]);
    if let Some(filter) = filter {
        command.args(filter.patterns.iter().filter_map(|pattern| pattern.rsplit_once('.').map(|(_, ext)| ext)));
    }
    let output = command.output().map_err(|error| format!("Could not start the macOS file chooser: {error}"))?;
    let selected = process_output(output, "macOS", None)?;
    // Standard Additions filters by extension, so check full names and compound suffixes here.
    if let (Some(filter), Some(name)) = (filter, selected.as_deref().and_then(std::path::Path::file_name)) {
        let name = name.as_encoded_bytes();
        let allowed = filter.patterns.iter().any(|pattern| match pattern.strip_prefix('*') {
            Some(suffix) => name.get(name.len().saturating_sub(suffix.len())..).is_some_and(|tail| tail.eq_ignore_ascii_case(suffix.as_bytes())),
            None => name.eq_ignore_ascii_case(pattern.as_bytes()),
        });
        if !allowed { return Err(format!("Choose a file matching {}.", filter.patterns.join(", "))); }
    }
    Ok(selected)
}
