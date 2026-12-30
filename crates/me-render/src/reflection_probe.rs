//! Scene-local baked indirect lighting and specular radiance.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReflectionProbe {
    pub position: [f32; 3],
    pub radius: f32,
}

impl ReflectionProbe {
    pub fn validate(self) -> Result<Self, String> {
        if self.position.iter().all(|value| value.is_finite()) && self.radius.is_finite() && self.radius > 0.0 {
            Ok(self)
        } else {
            Err("reflection probe requires a finite position and a finite positive radius".into())
        }
    }
}

/// Source and cooked scenes share the sidecars.
pub fn reflection_probe_paths(scene: &Path) -> [PathBuf; 2] {
    [scene.with_extension("lighting.ron"), scene.with_extension("lighting.hdr")]
}

pub(crate) struct ResidentReflectionProbe {
    pub(crate) probe: ReflectionProbe,
    pub(crate) view: me_gpu::wgpu::TextureView,
}

#[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
mod native;
#[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
pub use native::{encode_reflection_probe, save_reflection_probe, validate_reflection_probe};

impl crate::SceneRenderer {
    pub fn sync_scene_reflection_probe(&mut self, scene: Option<&Path>) -> Result<(), String> {
        if self.reflection_probe_scene.as_deref() == scene { return Ok(()); }
        self.set_scene_reflection_probe(scene)
    }

    /// Replace the active scene's probe. A scene without a descriptor uses the global environment.
    pub fn set_scene_reflection_probe(&mut self, scene: Option<&Path>) -> Result<(), String> {
        self.reflection_probe_scene = scene.map(Path::to_path_buf);
        let had_probe = self.reflection_probe.take().is_some();
        #[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
        let next = scene.map_or(Ok(None), |path| native::load(self, path));
        #[cfg(not(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32"))))]
        let next: Result<_, String> = Ok(None);
        // Only a resident probe changes preview resources. A failed replacement still removes the old probe.
        if had_probe || matches!(&next, Ok(Some(_))) {
            self.environment_revision = self.environment_revision.wrapping_add(1);
        }
        self.reflection_probe = next?;
        Ok(())
    }
}
