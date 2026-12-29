use crate::{build_cmd::WindowsBuildOptions, export::ExportTarget, web_build::WebBuildError};
use std::path::PathBuf;

pub(crate) const USAGE: &str = "me-cli build <project> --target windows --out <dir> [--exe-name <name>] [--player <path.exe>] [--runtime <path.dll>]...";

pub(crate) fn invalid(message: impl Into<String>) -> WebBuildError {
    WebBuildError::new(2, "InvalidCliArguments", message, USAGE)
}

pub(crate) fn parse(args: &[String]) -> Result<(PathBuf, PathBuf, WindowsBuildOptions), WebBuildError> {
    let value = |arg: &&String| !arg.is_empty() && !arg.starts_with("--");
    let mut args = args.iter();
    let project = args.next().filter(value).ok_or_else(|| invalid("missing <project>"))?;
    let mut options = WindowsBuildOptions::default();
    let mut output = None;
    let mut target = false;
    while let Some(flag) = args.next() {
        let arg = args.next().filter(value).ok_or_else(|| invalid(format!("{flag} requires a value")))?;
        match flag.as_str() {
            "--target" if !target && ExportTarget::parse(arg) == Ok(ExportTarget::Windows) => target = true,
            "--out" if output.is_none() => output = Some(PathBuf::from(arg)),
            "--exe-name" if options.exe_name.is_none() => options.exe_name = Some(arg.clone()),
            "--player" if options.player.is_none() => options.player = Some(PathBuf::from(arg)),
            "--runtime" => options.runtime.push(PathBuf::from(arg)),
            _ => return Err(invalid(format!("unknown, duplicate or invalid Windows build argument {flag:?}"))),
        }
    }
    Ok((project.into(), output.unwrap_or_else(|| "tmp/docs-artifacts/M6/player-build".into()), options))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_player_arguments_preserve_paths_and_repeated_runtimes() {
        let args = ["My Project", "--target", "win64", "--player", "Tools/LAN Player.exe", "--runtime", "a.dll",
            "--exe-name", "TPS Arena", "--out", "Game Build", "--runtime", "b.dll"].map(String::from);
        let (project, out, options) = parse(&args).unwrap();
        assert_eq!(project, PathBuf::from("My Project"));
        assert_eq!(out, PathBuf::from("Game Build"));
        assert_eq!(options.exe_name.as_deref(), Some("TPS Arena"));
        assert_eq!(options.player, Some(PathBuf::from("Tools/LAN Player.exe")));
        assert_eq!(options.runtime, [PathBuf::from("a.dll"), PathBuf::from("b.dll")]);
    }

    #[test]
    fn invalid_options_never_fall_back_to_a_different_player() {
        for tail in ["--player", "--runtime --out Game", "--exe-name A --exe-name B", "--player a.exe --player b.exe",
                     "--target windows --target web", "--out --player a.exe", "--plyer a.exe"] {
            let args = format!("Project {tail}").split_whitespace().map(String::from).collect::<Vec<_>>();
            assert!(parse(&args).is_err(), "{tail}");
        }
    }
}
