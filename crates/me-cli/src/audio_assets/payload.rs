use me_base::AssetGuid;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

#[derive(Clone, Debug)]
pub(crate) struct CookedAudio {
    pub(super) guid: AssetGuid,
    pub(super) cache_relative: PathBuf,
    pub(super) streaming: bool,
}

pub(crate) fn validate(mut results: Vec<(String, Result<CookedAudio, String>)>) -> Result<Vec<CookedAudio>, String> {
    results.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut paths = BTreeMap::new();
    results.into_iter().map(|(path, result)| {
        let item = result.map_err(|error| format!("{path}: {error}"))?;
        if let Some(previous) = paths.insert(item.guid, path.clone()) {
            return Err(format!("duplicate Audio GUID {}: {previous}, {path}", item.guid));
        }
        Ok(item)
    }).collect()
}

impl CookedAudio {
    pub(crate) fn stream_cache_path(&self, cache: &Path) -> Option<PathBuf> {
        self.streaming.then(|| cache.join(&self.cache_relative))
    }
}

pub(crate) fn stage_windows(cache: &Path, output: &Path, clips: &[CookedAudio]) -> Result<(), String> {
    for clip in clips {
        let Some(from) = clip.stream_cache_path(cache) else { continue; };
        let dir = output.join("Library/AudioStreams");
        fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        let name = format!("{}.mcook", clip.guid);
        let stage = me_project::StagingDir::new(&dir).map_err(|error| error.to_string())?;
        let pending = stage.path().join(&name);
        fs::copy(&from, &pending).map_err(|error| format!("{}: {error}", from.display()))?;
        let to = dir.join(name);
        fs::rename(&pending, &to).map_err(|error| format!("{}: {error}", to.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_windows_stages_only_streams_by_guid() {
        let work = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let cache = work.path().join("Library/Cache");
        let output = work.path().join("package");
        let guid = AssetGuid::from_hash(b"stream");
        let streamed = CookedAudio { guid, cache_relative: "aa/stream.mcook".into(), streaming: true };
        let ordinary = CookedAudio { guid: AssetGuid::from_hash(b"static"), cache_relative: "aa/static.mcook".into(), streaming: false };
        fs::create_dir_all(cache.join("aa")).unwrap();
        fs::write(cache.join(&streamed.cache_relative), b"stream v1").unwrap();
        fs::write(cache.join(&ordinary.cache_relative), b"short").unwrap();
        let clips = [streamed, ordinary];
        assert!(clips[1].stream_cache_path(&cache).is_none());
        let streams = output.join("Library/AudioStreams");
        let destination = streams.join(format!("{guid}.mcook"));
        stage_windows(&cache, &output, &clips).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"stream v1");
        assert_eq!(fs::read_dir(&streams).unwrap().count(), 1);

        fs::write(cache.join(&clips[0].cache_relative), b"stream v2").unwrap();
        stage_windows(&cache, &output, &clips).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"stream v2");
        fs::remove_file(cache.join(&clips[0].cache_relative)).unwrap();
        assert!(stage_windows(&cache, &output, &clips).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"stream v2");
        assert_eq!(fs::read_dir(&streams).unwrap().count(), 1);
    }

    #[test]
    fn audio_payload_validates_guids_and_reports_sources_in_order() {
        let clip = CookedAudio { guid: AssetGuid::from_hash(b"collision"), cache_relative: "aa/a.mcook".into(), streaming: false };
        let error = validate(vec![("assets/Z.ogg".into(), Ok(clip.clone())), ("assets/A.wav".into(), Ok(clip.clone()))]).unwrap_err();
        assert_eq!(error, format!("duplicate Audio GUID {}: assets/A.wav, assets/Z.ogg", clip.guid));
        let invalid = validate(vec![("assets/Z.ogg".into(), Ok(clip)), ("assets/B.wav".into(), Err("invalid input".into()))]).unwrap_err();
        assert_eq!(invalid, "assets/B.wav: invalid input");
    }
}
