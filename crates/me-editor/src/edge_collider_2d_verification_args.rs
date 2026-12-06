use std::{ffi::OsString, path::PathBuf};

pub const FLAG: &str = "--verify-edge-collider-2d";
pub const PROOF: &str = "tmp/docs-artifacts/edge-collider-2d";

pub struct Options {
    pub output: PathBuf,
    pub case: Option<String>,
    pub fixtures: Option<PathBuf>,
    pub authored: Option<PathBuf>,
    pub capture: bool,
}

pub fn parse(args: &[OsString], editor: bool) -> Option<Result<Options, String>> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{FLAG} requires --nographics")); }
        let value = |index: usize| args.get(index).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"));
        let output = value(index + 1).map(PathBuf::from).ok_or("missing Edge Collider 2D report directory")?;
        let mut options = Options { output, case: None, fixtures: None, authored: None, capture: false };
        let mut index = 0;
        while index < args.len() {
            let option = args[index].to_str().unwrap_or("");
            match option {
                "--nographics" => {}
                "--edge-collider-capture" if editor => options.capture = true,
                FLAG | "--edge-collider-case" | "--edge-collider-fixtures" | "--edge-collider-authored-scene" => {
                    index += 1;
                    let value = value(index).ok_or_else(|| format!("missing value for {option}"))?;
                    match option {
                        "--edge-collider-case" => options.case = Some(value.to_str().ok_or("Edge case ID must be UTF-8")?.to_owned()),
                        "--edge-collider-fixtures" => options.fixtures = Some(PathBuf::from(value)),
                        "--edge-collider-authored-scene" => options.authored = Some(PathBuf::from(value)),
                        _ => {}
                    }
                }
                _ => return Err(format!("unknown Edge Collider 2D argument {:?}", args[index])),
            }
            index += 1;
        }
        Ok(options)
    })())
}
