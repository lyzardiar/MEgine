use me_asset::packages::{Action, apply};
use std::{ffi::OsString, path::Path};

pub const USAGE: &str = "me-cli packages <install|update|rollback> <project> [--offline (install only)]";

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

pub fn run(args: &[OsString]) -> Result<(), (i32, String)> {
    if args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return Ok(());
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
    fn packages_only_install_accepts_offline() {
        let args = ["install", "sample", "--offline"].map(OsString::from);
        assert_eq!(parse(&args), Some((Action::Install { offline: true }, Path::new("sample"))));
        for command in ["update", "rollback", "unknown"] {
            let args = [command, "sample", "--offline"].map(OsString::from);
            assert!(parse(&args).is_none());
        }
    }
}
