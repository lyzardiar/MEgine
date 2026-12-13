//! Project only the asset-bearing fields of asset_import's V1SceneFile.
use me_base::AssetGuid;
use serde::Deserialize;

#[derive(Deserialize)]
struct Scene { world: World }

#[derive(Deserialize)]
struct World { entities: Vec<Entity> }

#[derive(Deserialize)]
struct Entity { name: String, components: Components }

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Components {
    mesh_renderer: Option<Mesh>,
    environment_light: Option<Environment>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Mesh { mesh: String, material: String }

#[derive(Default, Deserialize)]
#[serde(default)]
struct Environment { texture: String }

pub(super) fn visit(
    path: &str, bytes: &[u8], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32),
) -> Result<(), String> {
    let scene: Scene = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let path = path.replace('\\', "/");
    let directory = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let pack = match directory.rsplit_once('/') {
        Some((parent, name)) if name.eq_ignore_ascii_case("scenes") => parent,
        None if directory.eq_ignore_ascii_case("scenes") => "",
        _ => directory,
    };
    for entity in scene.world.entities {
        let mut report = |field: &str, raw: &str| {
            let path = raw.trim().replace('\\', "/");
            if path.is_empty() { return; }
            let local = path.strip_prefix("Assets/").or_else(|| path.strip_prefix("assets/")).unwrap_or(&path);
            let hint = if pack.is_empty() || local.starts_with('/') || local.contains(':') {
                local.to_owned()
            } else {
                format!("{pack}/{local}")
            };
            emit(&format!("{} · {field}", entity.name), None, &hint, 0);
        };
        if let Some(mesh) = entity.components.mesh_renderer {
            report("MeshRenderer.mesh", &mesh.mesh);
            report("MeshRenderer.material", &mesh.material);
        }
        if let Some(light) = entity.components.environment_light {
            report("EnvironmentLight.texture", &light.texture);
        }
    }
    Ok(())
}
