use me_base::Vec3;
use me_project::{ProjectError, Result};
use std::{ffi::OsString, path::Path};

pub(crate) fn run_targeted_capture(args: &[OsString]) -> bool {
    // This is the first CLI gate, before imports and other verifiers can consume mixed flags.
    if args.len() > 1 && args.iter().any(|arg| arg == super::chat::APPROVAL) {
        eprintln!("Expected --verify-chat-approval without arguments");
        std::process::exit(1);
    }
    let Some(flag) = [super::rig_preview::FLAG, super::animator_state::FLAG, super::animator_state::SCROLL, super::animator_state::GRAPH].into_iter().find(|flag| args.iter().any(|arg| arg == *flag)) else { return false; };
    if let Err(error) = validate_capture_mode(args, flag) { eprintln!("{error}"); std::process::exit(1); }
    run_capture_or_verify_m3(args)
}

fn validate_capture_mode(args: &[OsString], flag: &str) -> Result<()> {
    if !args.iter().any(|arg| arg == "--capture-editor") { return Err(ProjectError::new("InvalidArgument", format!("{flag} requires --capture-editor"))); }
    if args.iter().any(|arg| arg.as_encoded_bytes().starts_with(b"--verify-")) { return Err(ProjectError::new("InvalidArgument", format!("{flag} cannot be combined with a dedicated verifier"))); }
    Ok(())
}

pub(crate) fn run_capture_or_verify_m3(args: &[OsString]) -> bool {
    if args.iter().any(|a| a == "--verify-m3") {
        super::run_m3_verification();
        return true;
    }
    if let Some(i) = args.iter().position(|a| a == "--capture-editor") {
        let out = args.get(i + 1).filter(|arg| !arg.as_encoded_bytes().starts_with(b"--") && *arg != "-nographics")
            .map(Path::new).unwrap_or_else(|| Path::new("tmp/docs-artifacts/unity-realign/editor.png"));
        if let Err(error) = super::run_capture_editor(out, args) { eprintln!("{error}"); std::process::exit(1); }
        return true;
    }
    false
}

pub(super) fn script_arguments(args: &[String]) -> Result<Vec<&Path>> {
    let invalid = || ProjectError::new("InvalidArgument", "Provide an asset-relative path after each --open-script");
    let mut paths = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        if arg == "--open-script" {
            let value = args.get(index + 1).filter(|value| !value.is_empty() && !value.starts_with("--")).ok_or_else(invalid)?;
            paths.push(Path::new(value));
        }
    }
    if paths.is_empty() && args.iter().any(|arg| matches!(arg.as_str(), "--code-complete" | "--code-review")) { return Err(invalid()); }
    Ok(paths)
}

pub(super) fn capture_script_path(assets: &Path, relative: &Path) -> Result<std::path::PathBuf> {
    use std::path::Component;
    let invalid = || ProjectError::at("InvalidArgument", relative, "Expected a script file relative to the assets directory");
    if !relative.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) { return Err(invalid()); }
    let path = assets.join(relative);
    let root = assets.canonicalize().map_err(|error| ProjectError::at("ProjectUnreadable", assets, error))?;
    let target = path.canonicalize().map_err(|error| ProjectError::at("InvalidArgument", relative, error))?;
    if !target.starts_with(root) || !target.is_file() || !me_asset::is_script_asset(&path) { return Err(invalid()); }
    Ok(path)
}

pub(super) fn camera_override(args: &[String]) -> Option<(Vec3, Vec3)> {
    let parse3 = |s: &str| -> Option<Vec3> {
        let mut values = s.split(',').map(|x| x.trim().parse().ok());
        let point = Vec3::new(values.next()??, values.next()??, values.next()??);
        (values.next().is_none() && point.is_finite()).then_some(point)
    };
    let position = parse3(super::arg_value(args, "--cam-pos")?)?;
    let target = parse3(super::arg_value(args, "--cam-target")?)?;
    let distance = (target - position).length();
    (distance.is_finite() && distance > 0.0).then_some((position, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_capture_keeps_tab_order_and_requires_each_script_argument() {
        let args = ["--open-script", "a.ts", "--chat-tab", "--open-script", "b.js"].map(str::to_string);
        assert_eq!(script_arguments(&args).unwrap(), [Path::new("a.ts"), Path::new("b.js")]);
        assert!(script_arguments(&args[..4]).is_err());
        assert!(script_arguments(&["--open-script".into(), "--chat-tab".into()]).is_err());
        assert!(script_arguments(&["--code-review".into()]).is_err());
    }

    #[test]
    fn camera_coordinates_require_exactly_three_finite_values() {
        for position in ["1,2", "1,2,3,", "1,x,2,3", "1,NaN,3", "0,0,0", "2e38,0,0"] {
            let args = ["--cam-pos", position, "--cam-target", "0,0,0"].map(str::to_string);
            assert!(camera_override(&args).is_none(), "{position}");
        }
        let args = ["--cam-pos", "-2, 3, 4", "--cam-target", "0,0,0"].map(str::to_string);
        assert_eq!(camera_override(&args), Some((Vec3::new(-2.0, 3.0, 4.0), Vec3::ZERO)));
    }

    #[test]
    fn rig_preview_requires_exclusive_editor_capture() {
        let args = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
        for flag in [super::super::rig_preview::FLAG, super::super::animator_state::FLAG, super::super::animator_state::GRAPH] {
            assert!(validate_capture_mode(&args(&["--capture-editor", flag, "0.5"]), flag).is_ok());
            assert!(validate_capture_mode(&args(&[flag, "0.5"]), flag).unwrap_err().to_string().contains("requires --capture-editor"));
            assert!(validate_capture_mode(&args(&["--capture-editor", "--verify-m3", flag, "0.5"]), flag).unwrap_err().to_string().contains("dedicated verifier"));
        }
    }
}
