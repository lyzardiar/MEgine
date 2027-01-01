//! Precompile staged runtime configs and sidecars into versioned rkyv binaries.

use crate::{web_build::WebBuildError, web_manifest::slash};
use me_anim::{anim2d::AnimationClip2D, controller::AnimatorController};
use me_asset::{AssetMeta, RenderTextureAsset};
use me_base::MEBIN_MAGIC;
use me_platform::action_model::{INPUT_ACTIONS_PATH, InputActionAsset};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings};
use me_scene::animation_2d::encode_controller_bin;
use std::{fs, path::Path};

pub(super) fn precompile_stage(stage: &Path) -> Result<(), WebBuildError> {
    visit(stage, stage)
}

fn visit(root: &Path, dir: &Path) -> Result<(), WebBuildError> {
    for entry in fs::read_dir(dir).map_err(WebBuildError::io)? {
        let path = entry.map_err(WebBuildError::io)?.path();
        if path.is_dir() {
            if path.strip_prefix(root).ok().is_some_and(|rel| slash(rel) == "pkg") { continue; }
            visit(root, &path)?;
        } else if path.is_file() {
            let relative = slash(path.strip_prefix(root).expect("staged path in root"));
            precompile_file(&path, &relative)?;
        }
    }
    Ok(())
}

fn precompile_file(path: &Path, relative: &str) -> Result<(), WebBuildError> {
    let lower = relative.to_ascii_lowercase();
    let kind = if relative == PROJECT_FONT_SETTINGS_REL_PATH {
        Kind::FontSettings
    } else if relative == INPUT_ACTIONS_PATH {
        Kind::InputActions
    } else if lower.ends_with(".meta") {
        Kind::Meta
    } else if lower.ends_with(".rendertexture.ron") {
        Kind::RenderTexture
    } else if lower.ends_with(".anim2d.ron") {
        Kind::AnimClip2D
    } else if lower.ends_with(".controller.ron") {
        Kind::AnimController2D
    } else {
        return Ok(());
    };
    let bytes = fs::read(path).map_err(WebBuildError::io)?;
    if bytes.starts_with(MEBIN_MAGIC) || matches!(kind, Kind::AnimController2D) && me_anim::controller::binary::is_controller_binary(&bytes) {
        return Ok(());
    }
    let encoded = match kind {
        Kind::FontSettings => {
            let settings = ProjectFontSettings::from_bytes(&bytes)
                .map_err(|err| WebBuildError::scene("InvalidFontSettings", format!("{relative}: {err}")))?;
            settings.encode_bin()
                .map_err(|err| WebBuildError::scene("InvalidFontSettings", format!("{relative}: {err}")))?
        }
        Kind::InputActions => {
            let asset = InputActionAsset::decode_bytes(&bytes)
                .map_err(|err| WebBuildError::scene("InvalidInputActions", format!("{relative}: {err}")))?;
            asset.encode_bin()
                .map_err(|err| WebBuildError::scene("InvalidInputActions", format!("{relative}: {err}")))?
        }
        Kind::Meta => {
            let meta = AssetMeta::parse_bytes(&bytes)
                .map_err(|err| WebBuildError::scene("InvalidAssetMeta", format!("{relative}: {err}")))?;
            meta.encode_bin()
                .map_err(|err| WebBuildError::scene("InvalidAssetMeta", format!("{relative}: {err}")))?
        }
        Kind::RenderTexture => {
            let asset = RenderTextureAsset::parse_bytes(&bytes)
                .map_err(|err| WebBuildError::scene("RenderTexturePreflightFailed", format!("{relative}: {err}")))?;
            asset.encode_bin()
                .map_err(|err| WebBuildError::scene("RenderTexturePreflightFailed", format!("{relative}: {err}")))?
        }
        Kind::AnimClip2D => {
            let (clip, _) = AnimationClip2D::from_bytes(&bytes)
                .map_err(|err| WebBuildError::scene("AnimationAssetPreflightFailed", format!("{relative}: {err}")))?;
            clip.encode_bin()
                .map_err(|err| WebBuildError::scene("AnimationAssetPreflightFailed", format!("{relative}: {err}")))?
        }
        Kind::AnimController2D => {
            let text = std::str::from_utf8(&bytes)
                .map_err(|err| WebBuildError::scene("AnimationAssetPreflightFailed", format!("{relative}: {err}")))?;
            let controller: AnimatorController = ron::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|err| WebBuildError::scene("AnimationAssetPreflightFailed", format!("{relative}: {err}")))?;
            encode_controller_bin(&controller)
                .map_err(|err| WebBuildError::scene("AnimationAssetPreflightFailed", format!("{relative}: {err}")))?
        }
    };
    fs::write(path, encoded).map_err(WebBuildError::io)
}

enum Kind {
    FontSettings,
    InputActions,
    Meta,
    RenderTexture,
    AnimClip2D,
    AnimController2D,
}
