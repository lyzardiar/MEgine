use me_asset::packages::{Action, PreviewAction, apply, preview};
use std::{ffi::OsString, path::Path};

pub const USAGE: &str = "me-cli packages <install|update|rollback> <project> [--offline (install only)]\nme-cli packages status <project>\nme-cli packages plan <install|update|rollback> <project> [--offline (install only)]";

fn parse(args: &[OsString]) -> Option<(Action, &Path)> {
    let [command, project, options @ ..] = args else { return None; };
    let action = match (command.to_str()?, options) {
        ("install", []) => Action::Install { offline: false },
        ("install", [flag]) if flag == "--offline" => Action::Install { offline: true },
        ("update", []) => Action::Update,
        ("rollback", []) => Action::Rollback,
        _ => return None,
    };
    Some((action, Path::new(project)))
}

fn parse_preview(args: &[OsString]) -> Option<(PreviewAction, &Path)> {
    match args {
        [command, project] if command == "status" => Some((PreviewAction::Status, Path::new(project))),
        [command, rest @ ..] if command == "plan" => parse(rest).map(|(action, project)| (PreviewAction::Plan(action), project)),
        _ => None,
    }
}

pub fn run(args: &[OsString]) -> Result<(), (i32, String)> {
    if args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return Ok(());
    }
    if let Some((query, project)) = parse_preview(args) {
        let report = preview(project, query).map_err(|err| (3, err))?;
        println!("{}", serde_json::to_string(&report).map_err(|err| (3, err.to_string()))?);
        return report.blockers.first().map_or(Ok(()), |blocker| Err((3, blocker.message.clone())));
    }
    let (action, project) = parse(args).ok_or_else(|| (2, USAGE.to_owned()))?;
    let report = apply(project, action).map_err(|err| (3, err))?;
    println!("{}", serde_json::to_string(&report).map_err(|err| (3, err.to_string()))?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_parses_status_and_plan() {
        let project = Path::new("sample");
        let status = ["status", "sample"].map(OsString::from);
        assert_eq!(parse_preview(&status), Some((PreviewAction::Status, project)));
        let install = ["plan", "install", "sample", "--offline"].map(OsString::from);
        assert_eq!(parse_preview(&install), Some((PreviewAction::Plan(Action::Install { offline: true }), project)));
        let rollback = ["plan", "rollback", "sample"].map(OsString::from);
        assert_eq!(parse_preview(&rollback), Some((PreviewAction::Plan(Action::Rollback), project)));
        let update = ["plan", "update", "sample"].map(OsString::from);
        assert_eq!(parse_preview(&update), Some((PreviewAction::Plan(Action::Update), project)));
        for invalid in [vec!["status", "sample", "--offline"], vec!["plan", "update", "sample", "--offline"], vec!["plan", "status", "sample"], vec!["plan"]] {
            assert!(parse_preview(&invalid.into_iter().map(OsString::from).collect::<Vec<_>>()).is_none());
        }
    }

    #[test]
    fn packages_only_install_accepts_offline() {
        let args = ["install", "sample", "--offline"].map(OsString::from);
        assert_eq!(parse(&args), Some((Action::Install { offline: true }, Path::new("sample"))));
        for command in ["update", "rollback", "unknown"] {
            let args = [command, "sample", "--offline"].map(OsString::from);
            assert!(parse(&args).is_none());
        }
    }
}
