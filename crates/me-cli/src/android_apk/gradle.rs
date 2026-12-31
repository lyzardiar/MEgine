use super::{AndroidBuildError, AndroidOrientation, AndroidPackageRequest, AndroidProfile, AndroidToolchain, Result, canonical_abis,
    process::{absolute, command, run}, remove_tree, toolchain::java_property};
use std::{fs, io, path::{Path, PathBuf}};

const HINT: &str = "Provision the locked SDK, Gradle 8.10.2 and offline AGP 8.7.2 cache, then retry the Android build.";

pub(super) fn project_root(project: &Path) -> Result<PathBuf> {
    let library = directory(project, "Library").map_err(AndroidBuildError::io)?;
    directory(&library, "AndroidGradle").map_err(AndroidBuildError::io)
}

pub(super) fn prepare(root: &Path, tools: &AndroidToolchain, request: &AndroidPackageRequest<'_>) -> Result<(PathBuf, PathBuf)> {
    for name in ["meproject.ron", "build-manifest.ron", "asset-index.ron", "ProjectSettings/AndroidSettings.ron"] {
        if !request.payload.join(name).is_file() {
            return Err(AndroidBuildError::new(3, "AssetCookFailed", format!("Android payload is missing {name}"),
                "Generate the complete Android runtime payload and asset index before packaging."));
        }
    }
    let main = ["app", "src", "main"].into_iter().try_fold(root.to_owned(), |path, name| directory(&path, name)).map_err(AndroidBuildError::io)?;
    let assets = directory(&main, "assets").map_err(AndroidBuildError::io)?.join("mengine");
    let jni = main.join("jniLibs");
    let source = request.payload.canonicalize().map_err(AndroidBuildError::io)?;
    for generated in [&jni, &assets] {
        if generated.canonicalize().is_ok_and(|path| source.starts_with(&path) || path.starts_with(&source)) {
            return Err(AndroidBuildError::io("Android payload must be separate from the generated Gradle source tree"));
        }
        remove_tree(generated).map_err(AndroidBuildError::io)?;
        fs::create_dir_all(generated).map_err(AndroidBuildError::io)?;
    }
    copy_payload(request.payload, &assets).map_err(AndroidBuildError::io)?;

    write(root, "settings.gradle.kts", include_str!("templates/settings.gradle.kts"))?;
    write(root, "app/build.gradle.kts", include_str!("templates/build.gradle.kts"))?;
    write(root, "app/src/main/java/com/mengine/player/MEngineActivity.java", include_str!("templates/MEngineActivity.java"))?;
    let manifest = android_manifest(request.settings.screen_orientation, request.settings.permissions)?;
    write(root, "app/src/main/AndroidManifest.xml", &manifest)?;
    let label = resource_string(request.settings.app_label);
    write(root, "app/src/main/res/values/mengine.xml", &format!("<resources><string name=\"mengine_app_name\" formatted=\"false\">{label}</string></resources>\n"))?;

    let sdk = path_property(&tools.sdk)?;
    let ndk = path_property(&tools.ndk)?;
    let abis = canonical_abis(request.abis)?.into_iter().map(|abi| abi.name()).collect::<Vec<_>>().join(",");
    write(root, "local.properties", &format!("sdk.dir={sdk}\n"))?;
    write(root, "mengine.properties", &format!("applicationId={}\nversionCode={}\nversionName={}\nabis={abis}\nndkPath={ndk}\n",
        property(request.package_id), request.settings.version_code, property(request.settings.version_name)))?;
    Ok((assets, jni))
}

pub(super) fn assemble(root: &Path, tools: &AndroidToolchain, profile: AndroidProfile) -> Result<PathBuf> {
    let (variant, task) = match profile {
        AndroidProfile::Debug => ("debug", ":app:assembleDebug"),
        AndroidProfile::Release => ("release", ":app:assembleRelease"),
    };
    let output = root.join("app/build/outputs/apk").join(variant);
    let outputs = [output.join(format!("app-{variant}-unsigned.apk")), output.join(format!("app-{variant}.apk"))];
    for path in &outputs {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(AndroidBuildError::io(error)),
        }
    }
    let mut gradle = command(&tools.gradle);
    tools.java_env(&mut gradle);
    gradle.current_dir(root).env("ANDROID_HOME", &tools.sdk).env("ANDROID_SDK_ROOT", &tools.sdk)
        .args(["--offline", "--no-daemon", "--console=plain"]).arg(java_property(&tools.java_home)).arg(task);
    run(&mut gradle, 5, "GradleAssembleFailed", HINT)?;
    let produced: Vec<_> = outputs.into_iter().filter(|file| file.is_file()).collect();
    match produced.as_slice() {
        [apk] => Ok(apk.clone()),
        _ => Err(AndroidBuildError::new(5, "GradleAssembleFailed", format!("expected one APK from {task} in {}", output.display()), HINT)),
    }
}

fn copy_payload(source: &Path, destination: &Path) -> io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source = entry.path();
        let destination = destination.join(entry.file_name());
        let meta = fs::symlink_metadata(&source)?;
        if reparse(&meta) || !(meta.is_dir() || meta.is_file()) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("invalid APK payload entry {}", source.display())));
        }
        if meta.is_dir() {
            fs::create_dir(&destination)?;
            copy_payload(&source, &destination)?;
        } else {
            fs::copy(&source, &destination)?;
        }
    }
    Ok(())
}

fn reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        return meta.file_attributes() & 0x400 != 0;
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

fn directory(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let path = parent.join(name);
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(&path)?;
            if !meta.is_dir() || reparse(&meta) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("expected a regular Android build directory at {}", path.display())));
            }
        }
        Err(error) => return Err(error),
    }
    Ok(path)
}

fn write(root: &Path, relative: &str, contents: &str) -> Result<()> {
    let mut components = relative.split('/').peekable();
    let mut parent = root.to_owned();
    while let Some(name) = components.next() {
        if components.peek().is_none() {
            let path = parent.join(name);
            if fs::symlink_metadata(&path).is_ok_and(|meta| reparse(&meta)) {
                return Err(AndroidBuildError::io(format!("expected a regular Android build file at {}", path.display())));
            }
            return fs::write(path, contents).map_err(AndroidBuildError::io);
        }
        parent = directory(&parent, name).map_err(AndroidBuildError::io)?;
    }
    unreachable!("fixed Android template path")
}

fn android_manifest(orientation_setting: AndroidOrientation, permissions: &[String]) -> Result<String> {
    me_project::android_permissions::validate_android_permissions(permissions).map_err(|error| {
        AndroidBuildError::new(3, "InvalidAndroidSettings", error, "Fix the permission names in ProjectSettings/AndroidSettings.ron.")
    })?;
    let declarations: String = permissions.iter().map(|name| format!("    <uses-permission android:name=\"{name}\" />\n")).collect();
    Ok(include_str!("templates/AndroidManifest.xml").replace("@PERMISSIONS@", &declarations)
        .replace("@ORIENTATION@", orientation(orientation_setting)))
}

fn orientation(value: AndroidOrientation) -> &'static str {
    match value {
        AndroidOrientation::Landscape => "sensorLandscape",
        AndroidOrientation::Portrait => "sensorPortrait",
        AndroidOrientation::AutoRotate => "fullUser",
    }
}

fn path_property(path: &Path) -> Result<String> {
    let path = absolute(path);
    let value = path.to_str().ok_or_else(|| AndroidBuildError::io("non-Unicode Android toolchain path"))?;
    let value = match value.strip_prefix(r"\\?\UNC\") {
        Some(unc) => format!("//{}", unc.replace('\\', "/")),
        None => value.strip_prefix(r"\\?\").unwrap_or(value).replace('\\', "/"),
    };
    Ok(property(&value))
}

fn property(value: &str) -> String {
    use std::fmt::Write;
    let mut output = String::new();
    for unit in value.encode_utf16() {
        match unit {
            0x21..=0x7e if unit != b'\\' as u16 => output.push(unit as u8 as char),
            _ => write!(output, "\\u{unit:04x}").expect("write to String"),
        }
    }
    output
}

fn resource_string(label: &str) -> String {
    let mut output = String::from("\"");
    for character in label.chars() {
        output.push_str(match character {
            '\\' => "\\\\",
            '"' => "\\&quot;",
            '\n' => "\\n",
            '\r' => "\\u000d",
            '\t' => "\\t",
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            _ => { output.push(character); continue; }
        });
    }
    output.push('"');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_properties_preserve_unicode_and_escape_syntax() {
        assert_eq!(property(" a\\中\n🚀"), "\\u0020a\\u005c\\u4e2d\\u000a\\ud83d\\ude80");
        assert_eq!(resource_string(" @<日>&\"'\\\n"), "\" @&lt;日&gt;&amp;\\&quot;'\\\\\\n\"");
    }

    #[test]
    fn android_permissions_are_injected_as_manifest_children() {
        let empty = android_manifest(AndroidOrientation::Landscape, &[]).unwrap();
        assert!(!empty.contains("uses-permission"));
        let permissions = ["android.permission.CAMERA".to_owned(), "com.example.permission.SENSOR".to_owned()];
        let manifest = android_manifest(AndroidOrientation::Portrait, &permissions).unwrap();
        let (declarations, app) = manifest.split_once("<application").unwrap();
        for name in &permissions {
            assert_eq!(declarations.matches(&format!("<uses-permission android:name=\"{name}\" />")).count(), 1);
        }
        assert!(app.contains("android:screenOrientation=\"sensorPortrait\""));
        assert!(android_manifest(AndroidOrientation::Landscape, &["android.permission.\"/>".into()]).is_err());
    }
}
