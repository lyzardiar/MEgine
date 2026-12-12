use super::{EditorState, host};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use std::{
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

type Revision = super::super::inspection::Revision;

pub(super) struct Probe {
    path: PathBuf,
    index_revision: u64,
    revision: Revision,
    usable: bool,
}

pub(super) fn hover_asset(state: &mut EditorState, app: &App, path: &Path) -> bool {
    let revision = Revision::read(path);
    if let Some(probe) = &state.audio.drop_probe
        && probe.path == path
        && probe.index_revision == state.asset_index_revision
        && probe.revision == revision
    {
        return probe.usable;
    }
    let usable = validate_asset(state, app, path).is_ok();
    state.audio.drop_probe = Some(Probe {
        path: path.to_owned(),
        index_revision: state.asset_index_revision,
        revision,
        usable,
    });
    usable
}

// Only inspect the source header and sidecar during hover. Full decoding and
// publication run when the user releases over a current target.
pub(crate) fn validate_asset(state: &EditorState, app: &App, path: &Path) -> Result<(), String> {
    let host = host(app).ok_or("Audio engine is unavailable")?;
    if !super::super::is_audio(path) {
        return Err("Drop a WAV or Ogg Vorbis file".into());
    }
    let relative = path
        .strip_prefix(&state.project_root)
        .map_err(|_| "Audio source is outside the project")?;
    let root = state
        .project_root
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let source = me_project::contained_file(&root, relative, "AudioSourceMissing")
        .map_err(|error| error.to_string())?;
    if source != root.join(relative) {
        return Err("Audio drop requires a regular project source".into());
    }
    let mut file =
        me_project::open_plain_file(&source, false, false).map_err(|error| error.to_string())?;
    let mut prefix = [0; 12];
    file.read_exact(&mut prefix)
        .map_err(|_| "Audio container header is missing or truncated")?;
    let wav = source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"));
    if !(if wav {
        &prefix[..4] == b"RIFF" && &prefix[8..] == b"WAVE"
    } else {
        &prefix[..4] == b"OggS"
    }) {
        return Err("Audio container does not match its file extension".into());
    }

    let relative = relative.to_string_lossy().replace('\\', "/");
    let sidecar = AssetMeta::sidecar_path(&source);
    let meta = match fs::symlink_metadata(&sidecar) {
        Ok(_) => {
            let file = me_project::open_plain_file(&sidecar, false, false)
                .map_err(|error| error.to_string())?;
            if file.metadata().map_err(|error| error.to_string())?.len() > 1 << 20 {
                return Err("Audio sidecar exceeds 1 MiB".into());
            }
            AssetMeta::read(&source, &relative, ImporterKind::Audio)
                .map_err(|error| error.to_string())?
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            AssetMeta::for_path(&relative, ImporterKind::Audio)
        }
        Err(error) => return Err(error.to_string()),
    };
    if meta.guid.is_zero() || !matches!(meta.importer, ImporterKind::Audio | ImporterKind::Raw) {
        return Err("Invalid audio sidecar".into());
    }
    if let Some(catalog) = host.clip_catalog(app, &state.project_root)
        && catalog
            .candidates(meta.guid)
            .any(|candidate| candidate != path && candidate.is_file())
    {
        return Err(format!("Duplicate audio GUID {}", meta.guid));
    }
    Ok(())
}
