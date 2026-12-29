use me_render::{SceneEnvironment, SceneRenderer};
use std::{path::Path, thread::{Builder, JoinHandle}};

pub(crate) struct ProjectEnvironment {
    scene: Option<SceneEnvironment>,
    hdr: Option<Vec<u8>>,
}

impl ProjectEnvironment {
    /// Prepare only CPU data while the window creates its device. A failed launch
    /// or an unavailable worker leaves the synchronous load path intact.
    pub(crate) fn start(project: &Path, legacy: bool) -> Option<JoinHandle<Self>> {
        if legacy {
            me_render::MaterialTextureBank::prewarm_studio_environment();
            return None;
        }
        let project = project.to_owned();
        Builder::new().name("project-environment".into()).spawn(move || {
            let prepared = Self::load(&project);
            if prepared.hdr.is_none() { me_render::MaterialTextureBank::prewarm_studio_environment(); }
            prepared
        }).ok()
    }

    pub(crate) fn load(project: &Path) -> Self {
        let config = me_project::ProjectEnvironmentSettings::load(project);
        let hdr = config.as_ref().and_then(|cfg| {
            let Some(path) = cfg.resolve_hdr_path(project) else {
                if let Some(raw) = cfg.hdr_texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    tracing::warn!(hdr = raw, "Project environment HDR not found or outside project root");
                }
                return None;
            };
            match std::fs::read(&path) {
                Ok(bytes) => match me_render::decode_radiance_hdr_rgba32f(&bytes) {
                    Ok((w, h, rgba)) => me_render::prepare_environment_hdr_f16(w, h, &rgba),
                    Err(err) => { tracing::warn!(path = %path.display(), %err, "Failed to decode project environment HDR"); None }
                },
                Err(err) => { tracing::warn!(path = %path.display(), %err, "Failed to read project environment HDR"); None }
            }
        });
        Self { scene: config.as_ref().map(me_scene::project_scene_environment), hdr }
    }

    pub(super) fn install(self, renderer: &mut SceneRenderer, reset_hdr_on_fallback: bool) -> Option<SceneEnvironment> {
        if let Some(blob) = self.hdr {
            renderer.upload_environment_hdr_f16(&blob);
        } else if reset_hdr_on_fallback {
            renderer.reset_default_environment();
        }
        self.scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn project_hdr_preparation_preserves_lighting_on_missing_or_broken_images() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = project.path();
        assert!(ProjectEnvironment::load(root).scene.is_none());
        let settings = root.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(settings, r#"(hdr_texture: Some("sky.hdr"), ambient_intensity: 0.375)"#).unwrap();
        for bytes in [None, Some(&b"broken"[..])] {
            if let Some(bytes) = bytes { fs::write(root.join("sky.hdr"), bytes).unwrap(); }
            let fallback = ProjectEnvironment::load(root);
            assert!(fallback.hdr.is_none());
            assert_eq!(fallback.scene.unwrap().ambient_intensity, 0.375);
        }
        let bytes = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x20\x40\x80\x81";
        fs::write(root.join("sky.hdr"), bytes).unwrap();
        let prepared = ProjectEnvironment::start(root, false).unwrap().join().unwrap();
        assert_eq!(prepared.scene.unwrap().ambient_intensity, 0.375);
        let (w, h, rgba) = me_render::decode_radiance_hdr_rgba32f(bytes).unwrap();
        assert!(prepared.hdr.unwrap() == me_render::prepare_environment_hdr_f16(w, h, &rgba).unwrap());
    }
}
