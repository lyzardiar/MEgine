use std::path::Path;

#[cfg(windows)]
pub(super) use self::windows::{local_game_command, start_creator};

#[cfg(not(windows))]
pub(super) fn start_creator(_: &Path, _: &Path) -> Result<u32, String> {
    Err("Launching CustomCreator 3.8.5 requires Windows.".into())
}

#[cfg(not(windows))]
pub(super) fn local_game_command(
    _: &str,
    _: &Path,
    _: [u32; 2],
) -> Result<std::process::Command, String> {
    Err("The local Edge game player requires Windows.".into())
}

#[cfg(windows)]
mod windows {
    use super::Path;
    use serde_json::Value;
    use sha2::{Digest, Sha256};
    use std::ffi::OsString;
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::{env, fs};

    const VERSION: &str = "3.8.5";
    const ENGINE_MANIFEST: &str = "resources/resources/3d/engine/package.json";

    fn manifest(path: &Path) -> Result<Value, String> {
        let file =
            fs::File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
        serde_json::from_reader(std::io::BufReader::new(file))
            .map_err(|e| format!("Invalid JSON in {}: {e}", path.display()))
    }

    // Node/Electron expects an ordinary drive or UNC path for its project argument.
    fn native_path(path: &Path) -> Result<PathBuf, String> {
        let canonical = fs::canonicalize(path)
            .map_err(|e| format!("Cannot resolve {}: {e}", path.display()))?;
        let value = canonical
            .to_str()
            .ok_or_else(|| format!("Invalid Unicode in {}", canonical.display()))?;
        let plain = if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{unc}"))
        } else if let Some(drive) = value.strip_prefix(r"\\?\") {
            if drive.as_bytes().get(1..3) != Some(b":\\") {
                return Err(format!("Unsupported Windows device path: {value}"));
            }
            PathBuf::from(drive)
        } else {
            canonical.clone()
        };
        if fs::canonicalize(&plain).as_ref().ok() != Some(&canonical) {
            return Err(format!("Path cannot be represented for Creator: {value}"));
        }
        Ok(plain)
    }

    fn project_root(project: &Path) -> Result<PathBuf, String> {
        let root = native_path(project)?;
        let package = manifest(&root.join("package.json"))?;
        if package.pointer("/creator/version").and_then(Value::as_str) != Some(VERSION)
            || !root.join("assets").is_dir()
        {
            return Err(format!(
                "Expected a Creator {VERSION} project with an assets folder at {}",
                root.display()
            ));
        }
        Ok(root)
    }

    fn creator_command(project: &Path, installation: &Path) -> Result<Command, String> {
        let project = project_root(project)?;
        let installation = native_path(installation)?;
        let engine = manifest(&installation.join(ENGINE_MANIFEST))?;
        if engine["name"].as_str() != Some("cocos-creator")
            || engine["version"].as_str() != Some(VERSION)
        {
            return Err(format!(
                "Expected cocos-creator {VERSION} in {}",
                installation.display()
            ));
        }
        let exe = installation.join("CocosCreator.exe");
        if !exe.is_file() {
            return Err(format!("Creator executable missing: {}", exe.display()));
        }
        let mut command = Command::new(exe);
        command
            .current_dir(installation)
            .arg("--project")
            .arg(project);
        Ok(command)
    }

    pub(in super::super) fn start_creator(
        project: &Path,
        installation: &Path,
    ) -> Result<u32, String> {
        creator_command(project, installation)?
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|child| child.id())
            .map_err(|e| format!("Could not start CustomCreator {VERSION}: {e}"))
    }

    fn validate_url(url: &str) -> Result<(), String> {
        let invalid = || "Expected a local HTTP preview URL with an explicit port.".to_owned();
        if url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"'))
        {
            return Err(invalid());
        }
        let tail = url.strip_prefix("http://").ok_or_else(invalid)?;
        let authority = tail.split(['/', '?', '#']).next().ok_or_else(invalid)?;
        let (host, port) = authority.rsplit_once(':').ok_or_else(invalid)?;
        let local = host.eq_ignore_ascii_case("localhost")
            || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
            || host
                .strip_prefix('[')
                .and_then(|h| h.strip_suffix(']'))
                .and_then(|h| h.parse::<Ipv6Addr>().ok())
                .is_some_and(|ip| ip.is_loopback());
        if !local
            || !port.bytes().all(|b| b.is_ascii_digit())
            || !port.parse::<u16>().is_ok_and(|p| p > 0)
        {
            return Err(invalid());
        }
        Ok(())
    }

    fn player_command(
        edge: &Path,
        local_data: &Path,
        project: &Path,
        url: &str,
        [width, height]: [u32; 2],
        saved_project: Option<&Path>,
    ) -> Result<Command, String> {
        validate_url(url)?;
        let project = project_root(project)?;
        if !local_data.is_absolute() {
            return Err("LOCALAPPDATA must be an absolute directory.".into());
        }
        let digest = Sha256::digest(project.as_os_str().as_encoded_bytes());
        // The launcher can opt one project into normal Web storage. The
        // profile location is always derived locally, never supplied by it.
        let keep = saved_project
            .filter(|path| path.is_absolute())
            .and_then(|path| native_path(path).ok())
            .is_some_and(|path| path == project);
        let mut profile = local_data.join("MEngine/CreatorPlayers");
        if keep {
            profile.push("Saved");
        }
        profile.push(format!("{digest:x}"));
        let mut profile_arg = OsString::from("--user-data-dir=");
        profile_arg.push(profile);
        let mut command = Command::new(edge);
        command.arg(profile_arg);
        if !keep {
            command.arg("--inprivate");
        }
        command
            .args([
                "--disable-background-mode",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-sync",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-component-update",
                // Creator waits for a visible frame to start. On a secondary
                // desktop an occluded app can otherwise stall on a gray canvas.
                "--disable-features=CalculateNativeWinOcclusion",
                "--disable-quic",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
                // Keep test play on loopback. Avoid a DNS override, which also
                // causes Edge to display an unsupported-flags banner.
                "--proxy-server=http://127.0.0.1:9",
                "--proxy-bypass-list=<-loopback>;localhost;127.0.0.0/8;[::1]",
            ])
            .arg(format!("--window-size={width},{height}"))
            .arg(format!("--app={url}"));
        Ok(command)
    }

    pub(in super::super) fn local_game_command(
        url: &str,
        project: &Path,
        size: [u32; 2],
    ) -> Result<Command, String> {
        let local_data = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or("LOCALAPPDATA unavailable for the local Edge player.")?;
        let edge = [
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramFiles",
            "LOCALAPPDATA",
        ]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("Microsoft/Edge/Application/msedge.exe"))
        .find(|exe| exe.is_file())
        .ok_or("Microsoft Edge was not found in the system or user installation directories.")?;
        let saved = env::var_os("MENGINE_CREATOR_SAVED_PROJECT").map(PathBuf::from);
        let mut command = player_command(&edge, &local_data, project, url, size, saved.as_deref())?;
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(command)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn accepts_only_unambiguous_loopback_http_with_port() {
            for url in [
                "http://localhost:8011/",
                "http://127.3.2.1:8090/?q=a&x=b",
                "http://[::1]:1234",
            ] {
                assert!(validate_url(url).is_ok(), "{url}");
            }
            for url in [
                "https://localhost:8011/",
                "http://localhost/",
                "http://localhost:0",
                "http://localhost:65536",
                "http://example.org:8011/",
                "http://127.1:8011",
                "http://0177.0.0.1:8011",
                "http://localhost.:8011",
                "http://::1:8011",
                "http://name:pass@localhost:8011",
                "http://elsewhere\\@localhost:8011",
                "http://127.0.0.1:8011/\r\n",
                "http://localhost:8011/\" --switch",
            ] {
                assert!(validate_url(url).is_err(), "{url:?}");
            }
        }

        #[test]
        fn validates_layout_and_builds_individual_native_arguments() {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let temp =
                env::temp_dir().join(format!("MEngine launch {} {unique}", std::process::id()));
            let project = temp.join("我的 game & test");
            let installation = temp.join("Creator");
            fs::create_dir_all(project.join("assets")).unwrap();
            fs::write(
                project.join("package.json"),
                r#"{"creator":{"version":"3.8.5"}}"#,
            )
            .unwrap();
            let package = installation.join(ENGINE_MANIFEST);
            fs::create_dir_all(package.parent().unwrap()).unwrap();
            fs::write(&package, r#"{"name":"cocos-creator","version":"3.8.5"}"#).unwrap();
            assert!(creator_command(&project, &installation).is_err());
            fs::write(installation.join("CocosCreator.exe"), []).unwrap();
            let command = creator_command(&project, &installation).unwrap();
            let root = native_path(&project).unwrap();
            assert!(!root.to_string_lossy().starts_with(r"\\?\"));
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                ["--project".as_ref(), root.as_os_str()]
            );
            let url = "http://localhost:8011/game?x=1&y=2";
            let player = player_command(
                Path::new("msedge.exe"),
                &temp,
                &project,
                url,
                [480, 850],
                None,
            )
            .unwrap();
            let args: Vec<_> = player.get_args().map(|a| a.to_string_lossy()).collect();
            assert!(args.iter().any(|a| a.as_ref() == format!("--app={url}")));
            assert!(args.iter().any(|a| a.as_ref() == "--window-size=480,850"));
            assert!(
                args.iter()
                    .any(|a| a.as_ref() == "--proxy-server=http://127.0.0.1:9")
            );
            assert!(!args.iter().any(|a| a.starts_with("--host-resolver-rules")));
            assert!(
                args.iter()
                    .any(|a| a.as_ref() == "--disable-features=CalculateNativeWinOcclusion")
            );
            let prefix = format!(
                "--user-data-dir={}\\",
                temp.join("MEngine/CreatorPlayers").display()
            );
            assert!(args.iter().any(|a| a.starts_with(&prefix)));
            assert!(args.iter().any(|a| a.as_ref() == "--inprivate"));
            for saved in [Some(&project), Some(&installation), None] {
                let launch = player_command(
                    Path::new("msedge.exe"),
                    &temp,
                    &project,
                    url,
                    [480, 850],
                    saved.map(PathBuf::as_path),
                )
                .unwrap();
                let active: Vec<_> = launch.get_args().map(|a| a.to_string_lossy()).collect();
                let keep = saved == Some(&project);
                assert_eq!(active.iter().any(|a| a.as_ref() == "--inprivate"), !keep);
                assert_eq!(active[0].starts_with(&format!("{prefix}Saved\\")), keep);
                assert_eq!(active[0] == args[0], !keep);
                assert!(
                    active
                        .iter()
                        .any(|a| a.as_ref() == "--disable-background-mode")
                );
                assert!(active.iter().any(|a| a.as_ref() == "--disable-sync"));
                assert!(
                    active
                        .iter()
                        .any(|a| a.as_ref() == "--proxy-server=http://127.0.0.1:9")
                );
            }
            fs::write(&package, r#"{"name":"other","version":"3.8.5"}"#).unwrap();
            assert!(creator_command(&project, &installation).is_err());
            fs::write(
                project.join("package.json"),
                r#"{"creator":{"version":"3.8.4"}}"#,
            )
            .unwrap();
            assert!(project_root(&project).is_err());
            fs::remove_dir_all(temp).unwrap();
        }
    }
}
