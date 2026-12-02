use std::{collections::BTreeSet, fs::File};

use me_audio::{AudioClipRef, AudioEngine, AudioFileClip, AudioListener, AudioSource};
use me_ecs::{Entity, World, With, bevy_ecs::query::Or};
use me_platform::{VfsMount, vfs_android::AndroidAssetMount};

use crate::{BootAssets, BootError, BootStage, ErrorCode};

pub fn bind(world: &mut World, boot: &BootAssets, apk: &AndroidAssetMount) -> Result<(), BootError> {
    let required: BTreeSet<_> = world.query::<&AudioSource>().iter(world).filter_map(|source| match &source.clip {
        AudioClipRef::Asset { guid, .. } => Some(*guid),
        _ => None,
    }).collect();
    let hosts: Vec<_> = world.query_filtered::<Entity, Or<(With<AudioSource>, With<AudioListener>)>>().iter(world)
        .filter_map(|entity| me_scene::scene_record_id(world, entity).map(|id| (entity, id))).collect();
    let mut audio = world.non_send_mut::<AudioEngine>();
    for (entity, id) in hosts { audio.set_listener_record_id(entity, id); }
    for guid in required {
        let key = guid.to_string();
        let stream = format!("Library/AudioStreams/{key}.mcook");
        let cached = if !boot.vfs.exists(&stream) {
            let locator = format!("Library/Cache/audio-index/{key}.key");
            match boot.vfs.read_bytes(&locator) {
                Ok(bytes) => {
                    let cook_key = <[u8; 32]>::try_from(bytes).map_err(|_| {
                        BootError::new(BootStage::SceneRestore, ErrorCode::AssetIntegrityMismatch, "invalid audio cache key length").at(&locator)
                    })?;
                    let hex = me_asset::CookKey(cook_key).hex();
                    Some(format!("Library/Cache/{}/{hex}.mcook", &hex[..2]))
                }
                Err(me_platform::VfsError::NotFound(_)) => None,
                Err(error) => return Err(BootError::new(BootStage::SceneRestore, ErrorCode::AssetMissing, error).at(&locator)),
            }
        } else { None };
        let path = cached.as_deref().unwrap_or(&stream);
        let error = |detail: &dyn std::fmt::Display| BootError::new(BootStage::SceneRestore, ErrorCode::AssetIntegrityMismatch, detail).at(path);
        if !boot.vfs.exists(path) {
            return Err(BootError::new(BootStage::SceneRestore, ErrorCode::AssetMissing, format!("audio asset {guid} has no packaged backing")).at(path));
        }
        let (header, offset, region) = {
            let region = apk.open_fd(path).map_err(|cause| error(&cause))?;
            let mut source = apk.open_reader(path).map_err(|cause| error(&cause))?;
            let (header, offset) = me_asset::cooker::audio::read_portable_audio_header(&mut source, region.byte_len)
                .map_err(|cause| error(&cause))?;
            if header.guid != guid { return Err(error(&format!("expected audio GUID {guid}, found {}", header.guid))); }
            (header, offset, region)
        };
        let start = region.start_offset.checked_add(offset).ok_or_else(|| error(&"APK audio offset overflow"))?;
        audio.register_file_clip(AudioFileClip::from_apk(header, path, File::from(region.fd), start)).map_err(|cause| error(&cause))?;
    }
    Ok(())
}
