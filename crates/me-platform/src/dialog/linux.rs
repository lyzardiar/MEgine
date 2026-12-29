use super::{Kind, process_output};
use std::{env, path::{Path, PathBuf}, process::Command};

pub(super) fn choose(kind: Kind<'_>, title: &str) -> Result<Option<PathBuf>, String> {
    if !["WAYLAND_DISPLAY", "DISPLAY"].into_iter().any(|key| env::var_os(key).is_some_and(|value| !value.is_empty())) {
        return Err("No Linux desktop display is available. Enter the full path if the dialog provides a path field.".into());
    }
    let kde = env::var("XDG_CURRENT_DESKTOP").is_ok_and(|value| value.split(':').any(|name| name.eq_ignore_ascii_case("KDE")));
    let tools = if kde { ["kdialog", "zenity"] } else { ["zenity", "kdialog"] };
    let search = env::var_os("PATH").unwrap_or_default();
    for tool in tools {
        let Some(program) = env::split_paths(&search).filter(|directory| directory.is_absolute()).map(|directory| directory.join(tool)).find(|path| path.is_file()) else { continue; };
        let mut command = if tool == "zenity" { zenity(&program, kind, title) } else { kdialog(&program, kind, title) };
        let output = command.output().map_err(|error| format!("Could not start the {tool} file chooser: {error}"))?;
        return process_output(output, tool, Some(1));
    }
    Err("Linux file selection requires zenity or kdialog. Enter the full path if the dialog provides a path field.".into())
}

fn zenity(program: &Path, kind: Kind<'_>, title: &str) -> Command {
    let mut command = Command::new(program);
    command.args(["--file-selection", "--title", title]);
    let filter = match kind {
        Kind::Folder => { command.arg("--directory"); None }
        Kind::Open(filter) => filter,
        Kind::Save { name, filter } => {
            command.args(["--save", "--confirm-overwrite", "--filename", name]);
            filter
        }
    };
    if let Some(filter) = filter { command.arg("--file-filter").arg(format!("{} | {}", filter.label, filter.patterns.join(" "))); }
    command
}

fn kdialog(program: &Path, kind: Kind<'_>, title: &str) -> Command {
    let mut command = Command::new(program);
    command.args(["--title", title]);
    let filter = match kind {
        Kind::Folder => { command.args(["--getexistingdirectory", "."]); None }
        Kind::Open(filter) => { command.args(["--getopenfilename", "."]); filter }
        Kind::Save { name, filter } => { command.args(["--getsavefilename", name]); filter }
    };
    if let Some(filter) = filter { command.arg(format!("{}|{}", filter.patterns.join(" "), filter.label)); }
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::Filter;

    #[test]
    fn desktop_commands_keep_titles_filters_and_save_names_in_single_arguments() {
        let kind = Kind::Save { name: "项目 Report.json", filter: Some(Filter { label: "JSON report", patterns: &["*.json"] }) };
        let args = |command: Command| command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(args(zenity(Path::new("/usr/bin/zenity"), kind, "Export Report")),
            ["--file-selection", "--title", "Export Report", "--save", "--confirm-overwrite", "--filename", "项目 Report.json", "--file-filter", "JSON report | *.json"]);
        assert_eq!(args(kdialog(Path::new("/usr/bin/kdialog"), kind, "Export Report")),
            ["--title", "Export Report", "--getsavefilename", "项目 Report.json", "*.json|JSON report"]);
    }
}
