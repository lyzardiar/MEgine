//! The standalone JSON .mmat editor accepts the legacy factors the native
//! Mesh Renderer can represent without importing a package or following refs.

use me_render::MeshRenderer;
use std::path::Path;

pub(super) fn supports(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mmat"))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Factors {
    version: Option<u32>,
    #[serde(rename = "name")]
    _name: Option<String>,
    shader: Option<String>,
    surface: Option<String>,
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    emissive: Option<[f32; 3]>,
    emissive_strength: Option<f32>,
    double_sided: Option<bool>,
    alpha_cutoff: Option<f32>,
    normal_scale: Option<f32>,
    base_color_texture: Option<String>,
    normal_texture: Option<String>,
    metallic_roughness_texture: Option<String>,
    emissive_texture: Option<String>,
}

pub(super) fn inspect(text: &str) -> Result<Factors, String> {
    let factors = serde_json::from_str::<Factors>(text)
        .map_err(|error| format!("Unsupported or invalid .mmat JSON: {error}"))?;
    if let Some(version) = factors.version
        && version != 10
    {
        return Err(format!("Unsupported .mmat version {version}."));
    }
    Ok(factors)
}

// Drag/drop and the old command never implicitly discard a texture.
pub(super) fn parse(text: &str) -> Result<Factors, String> {
    let factors = inspect(text)?;
    if let Some((name, _)) = factors.maps().next() {
        return Err(format!(
            "'{name}' references a texture. Use Apply Factors Only in the Inspector to keep the target maps and UVs."
        ));
    }
    Ok(factors)
}

impl Factors {
    fn maps(&self) -> impl Iterator<Item = (&'static str, &str)> {
        [
            ("base_color_texture", &self.base_color_texture),
            ("normal_texture", &self.normal_texture),
            ("metallic_roughness_texture", &self.metallic_roughness_texture),
            ("emissive_texture", &self.emissive_texture),
        ].into_iter().filter_map(|(name, value)| {
            value.as_deref().filter(|s| !s.is_empty()).map(|s| (name, s))
        })
    }

    // These references are never opened, imported, or written to the target.
    pub(super) fn mapped(&self) -> Result<bool, String> {
        let mut mapped = false;
        for (name, value) in self.maps() {
            let raw = value.trim().replace('\\', "/");
            let child = raw.strip_prefix("Assets/").or_else(|| raw.strip_prefix("assets/")).unwrap_or(&raw);
            if raw.len() > 1024 || me_project::relative_path(Path::new(child)).is_err() {
                return Err(format!("Invalid texture reference in '{name}'."));
            }
            mapped = true;
        }
        Ok(mapped)
    }

    pub(super) fn merge(&self, mut target: MeshRenderer) -> Result<MeshRenderer, String> {
        if !self
            .base_color
            .iter()
            .copied()
            .chain([self.metallic, self.roughness])
            .all(unit)
            || self.alpha_cutoff.is_some_and(|value| !unit(value))
        {
            return Err(
                ".mmat base color, metallic, roughness and cutoff must be in 0..=1.".into(),
            );
        }
        if let Some(scale) = self.normal_scale {
            if !scale.is_finite() || scale < 0.0 {
                return Err("Normal scale must be finite and nonnegative.".into());
            }
            target.normal_scale = scale;
        }
        if let Some(shader) = &self.shader {
            target.shading_model = match shader.as_str() {
                "" | "pbr" => 0,
                "toon" => 1,
                "unlit" => 2,
                "standard" => 3,
                _ => return Err(format!("Unsupported .mmat shader '{shader}'.")),
            };
        }
        let strength = self.emissive_strength.unwrap_or(1.0);
        if !strength.is_finite()
            || strength < 0.0
            || self.emissive_strength.is_some() && self.emissive.is_none()
        {
            return Err(
                "Emissive strength requires an emissive color and must be finite and nonnegative."
                    .into(),
            );
        }
        if let Some(emissive) = self.emissive {
            let product = emissive.map(|channel| channel * strength);
            if !emissive.iter().all(|v| v.is_finite() && *v >= 0.0)
                || !product.iter().all(|v| (0.0..=65504.0).contains(v))
            {
                return Err("Emissive color or scaled intensity is out of range.".into());
            }
            target.emissive = product;
        }
        target.base_color = self.base_color;
        target.metallic = self.metallic;
        target.roughness = self.roughness;
        let surface = self
            .surface
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let cutout = match surface.as_str() {
            "" | "opaque" | "blend" | "transparent" => false,
            "cutout" | "mask" | "alpha_test" => true,
            _ => return Err(format!("Unsupported .mmat surface '{surface}'.")),
        };
        // Match the legacy package importer's interpretation of alpha and sidedness.
        target.transparent = !cutout
            && (matches!(surface.as_str(), "transparent" | "blend") || self.base_color[3] < 0.96);
        target.double_sided =
            self.double_sided.unwrap_or(target.double_sided) || cutout || target.transparent;
        target.alpha_cutoff = if cutout {
            self.alpha_cutoff.unwrap_or(0.5)
        } else {
            0.0
        };
        if cutout && target.alpha_cutoff <= 0.001 {
            return Err("A cutout requires an alpha cutoff greater than 0.001.".into());
        }
        // Keep target maps, UVs and non-material renderer fields. This is a
        // factor edit on the selected renderer, with the regular scene history.
        me_scene::transaction::validate_mesh_material(&target)
            .map_err(|error| error.to_string())?;
        Ok(target)
    }
}

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests;
