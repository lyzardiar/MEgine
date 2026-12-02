use me_asset::{AssetMeta, AudioAssetIndex, AudioLoadType, CookCache, ImporterKind, cook_audio_portable, probe_audio_file};
use me_audio::AudioClipRef;
use std::{collections::BTreeMap, fs, io::Read, path::{Path, PathBuf}};

pub(super) struct Audio(BTreeMap<String, (PathBuf, AssetMeta)>);

impl Audio {
    pub(super) fn collect<'a>(root: &Path, scenes: impl Iterator<Item = &'a me_scene::SceneAsset>) -> Result<Self, String> {
        let mut references = scenes.flat_map(|scene| &scene.entities).filter_map(|entity| entity.audio_source.as_ref())
            .filter_map(|audio| if let AudioClipRef::Asset { guid, path } = &audio.clip { Some((*guid, path)) } else { None }).peekable();
        if references.peek().is_none() { return Ok(Self(BTreeMap::new())); }
        let index = AudioAssetIndex::scan(root).map_err(|error| error.to_string())?;
        let mut files = BTreeMap::new();
        for (guid, hint) in references {
            let source = index.resolve(guid, hint).map_err(|error| error.to_string())?;
            if files.contains_key(&source.relative) { continue; }
            probe_audio_file(&source.path).map_err(|error| format!("{}: {error}", source.relative))?;
            let meta = AssetMeta::read(&source.path, &source.relative, ImporterKind::Audio).map_err(|error| error.to_string())?;
            files.insert(source.relative.clone(), (source.path.clone(), meta));
        }
        Ok(Self(files))
    }

    pub(super) fn stage(&self, cache: &Path, payload: &Path) -> Result<(), String> {
        if self.0.is_empty() { return Ok(()); }
        let cook = CookCache::new(cache, 4 * 1024 * 1024 * 1024).map_err(|error| error.to_string())?;
        for (relative, (source, meta)) in &self.0 {
            let clip = cook_audio_portable(&cook, source, meta).map_err(|error| format!("{relative}: {error}"))?;
            let mut magic = [0; 8];
            fs::File::open(&clip.path).and_then(|mut file| file.read_exact(&mut magic)).map_err(|error| format!("{relative}: {error}"))?;
            if &magic != b"MECOOK2R" || clip.header.payload_compression != me_asset::AudioPayloadCompression::None {
                return Err(format!("{relative}: Android requires an uncompressed MECOOK2R audio payload"));
            }
            if meta.audio.load_type == AudioLoadType::Streaming {
                copy(&clip.path, &me_asset::audio_stream_path(payload, meta.guid))?;
            } else {
                let artifact = clip.path.strip_prefix(cache).map_err(|error| error.to_string())?;
                copy(&clip.path, &payload.join("Library/Cache").join(artifact))?;
                let locator = PathBuf::from("audio-index").join(format!("{}.key", meta.guid));
                copy(&cache.join(&locator), &payload.join("Library/Cache").join(locator))?;
            }
        }
        Ok(())
    }
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to.parent().expect("audio destination parent")).map_err(|error| error.to_string())?;
    fs::copy(from, to).map(|_| ()).map_err(|error| format!("{}: {error}", from.display()))
}
