//! Bound Web material uploads by the verified package, including deferred files.
use crate::bundle::WebFileEntry;
use me_asset::gltf_skin::PrecompiledGltfModel;
use me_ecs::{World, bevy_ecs::{entity_disabling::Disabled, query::Allow}};
use me_platform::Vfs;
use me_render::{MeshRenderer, pbr_pipeline::MODEL_SOURCE_ALBEDO};
use me_scene::{MaterialMap, MeshTextureRefs};
use serde::{Deserialize, de::IgnoredAny};
use std::collections::{HashMap, HashSet};

const WEB_ARRAY_SIZES: [u32; 4] = [512, 512, 512, 256];

pub(crate) fn is_material_image(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)|
        ["png", "jpg", "jpeg", "webp"].iter().any(|candidate| ext.eq_ignore_ascii_case(candidate)))
}

fn default_layers(device_max: u32) -> [u32; 4] { [64, 64, 64, 32].map(|n| device_max.min(n)) }

pub(crate) fn startup_layers(world: &mut World, files: &[WebFileEntry], vfs: &Vfs, static_albedos: &HashSet<&str>, device_max: u32) -> Option<[u32; 4]> {
    let mut budget = non_default_layers(files, vfs, static_albedos, device_max)?;
    // Older scenes store literal GPU layers in slots without a project reference.
    // Preserve their valid range even when an object starts disabled.
    let defaults = default_layers(device_max);
    for (mesh, refs) in world.query_filtered::<(&MeshRenderer, Option<&MeshTextureRefs>), Allow<Disabled>>().iter(world) {
        for map in MaterialMap::ALL {
            let slot = map.slot();
            let layer = map.layer(mesh);
            if layer <= budget[slot] || (map == MaterialMap::Base && layer == MODEL_SOURCE_ALBEDO) { continue; }
            if refs.and_then(|refs| refs.get_map(map)).is_none() {
                budget[slot] = budget[slot].max(layer.min(defaults[slot].saturating_sub(1)));
            }
        }
    }
    Some(budget)
}

fn non_default_layers(files: &[WebFileEntry], vfs: &Vfs, static_albedos: &HashSet<&str>, device_max: u32) -> Option<[u32; 4]> {
    let mut images = HashSet::new();
    let mut models = HashMap::new();
    let mut static_maps = HashSet::new();
    let mut static_models = HashMap::new();
    for file in files.iter().filter(|file| file.vfs) {
        if is_material_image(&file.path) {
            images.insert(file.blake3.as_str());
        } else if static_albedos.contains(file.path.as_str()) && vfs.exists(&file.path) {
            static_maps.insert(file.blake3.as_str());
        } else if file.path.strip_prefix(me_project::web_bundle::STATIC_MESH_DIR).is_some_and(|path| path.starts_with('/') && path.ends_with(".mcook"))
            && let Ok(bytes) = vfs.read_shared_bytes(&file.path)
            && let Some(maps) = PrecompiledGltfModel::albedo_count(&bytes) {
            static_models.insert(file.blake3.as_str(), maps);
        } else if let Some((_, ext)) = file.path.rsplit_once('.') {
            if ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf") {
                let images = models.entry(file.blake3.as_str()).or_insert(None);
                if images.is_none() {
                    *images = vfs.read_shared_bytes(&file.path).ok().and_then(|bytes| model_images(&bytes));
                }
            }
        }
    }
    // Any packaged image can be assigned to any role by a script, Prefab or scene.
    // Model albedo is cached separately and may use any image in the model's JSON.
    let external = u32::try_from(images.len()).ok()?;
    let embedded = models.into_values().try_fold(0u32, |total, images| total.checked_add(images?));
    let priority = priority_layers(external, embedded, device_max);
    let static_maps = static_models.into_values().fold(u32::try_from(static_maps.len()).ok()?, u32::saturating_add);
    reserve_static_layers(priority, static_maps, device_max)
}

fn priority_layers(external: u32, embedded: Option<u32>, device_max: u32) -> Option<[u32; 4]> {
    let defaults = default_layers(device_max);
    let base = embedded.and_then(|count| external.checked_add(count)).unwrap_or_else(|| external.max(defaults[0].saturating_sub(1)));
    let budget = [base, external, external, external];
    if is_compact(budget, defaults, device_max) { return Some(budget); }

    // Keep the original capacity for project textures even when embedded albedos
    // share their array. Bound the extra allocation to one default Base bank.
    let model_maps = embedded?;
    let [a, n, o, e] = defaults.map(|layers| layers.saturating_sub(1));
    let base = base.min(a + model_maps.min(a)).min(device_max.saturating_sub(1));
    (base > a).then_some([base, external.min(n), external.min(o), external.min(e)])
}

fn reserve_static_layers(priority: Option<[u32; 4]>, count: u32, device_max: u32) -> Option<[u32; 4]> {
    if count == 0 { return priority; }
    let defaults = default_layers(device_max);
    let mut budget = priority.unwrap_or_else(|| defaults.map(|layers| layers.saturating_sub(1)));
    let base = budget[0];
    budget[0] = base.saturating_add(count).min(device_max.saturating_sub(1));
    if !is_compact(budget, defaults, device_max) {
        budget[0] = budget[0].min(2 * defaults[0].saturating_sub(1)).max(base);
    }
    if budget[0] > base { Some(budget) } else { priority }
}

fn is_compact(budget: [u32; 4], defaults: [u32; 4], device_max: u32) -> bool {
    budget.into_iter().all(|count| count < device_max)
        && nominal_array_bytes(WEB_ARRAY_SIZES, budget.map(|count| count.saturating_add(1))) < nominal_array_bytes(WEB_ARRAY_SIZES, defaults)
}

fn model_images(bytes: &[u8]) -> Option<u32> {
    // A GLB v2 JSON chunk describes all possible bindable images, across skin indices.
    if bytes.get(..8)? != b"glTF\x02\x00\x00\x00" || bytes.get(16..20)? != b"JSON" { return None; }
    let declared = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
    let json_len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    if declared != bytes.len() { return None; }
    #[derive(Deserialize)]
    struct Images {
        #[serde(default)]
        images: Vec<IgnoredAny>,
    }
    let json: Images = serde_json::from_slice(bytes.get(20..20usize.checked_add(json_len)?)?).ok()?;
    u32::try_from(json.images.len()).ok()
}

pub(crate) fn nominal_array_bytes(sizes: [u32; 4], layers: [u32; 4]) -> u64 {
    sizes.into_iter().zip(layers).map(|(size, layers)| {
        let mut side = u64::from(size);
        let mut pixels = 0;
        while side > 0 {
            pixels += side * side;
            side /= 2;
        }
        pixels * 4 * u64::from(layers)
    }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_project::web_bundle::STATIC_MESH_DIR;
    use me_platform::MemoryMount;
    use std::sync::Arc;

    fn file(path: &str, bytes: &[u8], required: bool, vfs: bool) -> WebFileEntry {
        WebFileEntry { path: path.into(), bytes: bytes.len() as u64, blake3: blake3::hash(bytes).to_hex().to_string(), required, vfs }
    }

    fn glb(json: &[u8]) -> Vec<u8> {
        let mut bytes = b"glTF\x02\x00\x00\x00".to_vec();
        bytes.extend_from_slice(&(20 + json.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"JSON");
        bytes.extend_from_slice(json);
        bytes
    }

    #[test]
    fn material_budget_counts_verified_deferred_images_per_role_and_deduplicates_aliases() {
        let vfs = Vfs::new();
        assert_eq!(non_default_layers(&[], &vfs, &HashSet::new(), 256), Some([0; 4]));
        let files = [
            file("assets/a.PNG", b"a", true, true),
            file("assets/alias.webp", b"a", false, true),
            file("assets/b.JpEg", b"b", false, true),
            file("assets/b.JpEg.meta", b"sidecar", false, true),
            file("pkg/c.png", b"c", false, false),
            file("assets/unit.prefab.ron", b"prefab", false, true),
            file("assets/logic.js", b"script", true, true),
        ];
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 256), Some([2; 4]));
    }

    #[test]
    fn material_budget_reserves_base_for_each_mounted_glb_image_across_skins() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let model = glb(br#"{"asset":{"version":"2.0"},"images":[{},{}],"skins":[{},{}]} "#);
        mount.insert("assets/Model.GLB", model.clone()).unwrap();
        let files = [
            file("assets/alias.glb", &model, false, true),
            file("assets/Model.GLB", &model, true, true),
            file("assets/a.png", b"a", true, true),
            file(&format!("{STATIC_MESH_DIR}/static.glb.mcook"), b"geometry", true, true),
        ];
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 256), Some([3, 1, 1, 1]));
    }

    #[test]
    fn mounted_scene_albedos_are_deduplicated_and_reserved_only_for_base() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let model = glb(br#"{"images":[{}]}"#);
        mount.insert("assets/player.glb", model.clone()).unwrap();

        let paths = ["Tree", "Alias", "Rock", "AnotherScene", "Unmounted", "OutsideVfs"]
            .map(|key| format!("{STATIC_MESH_DIR}/{key}.albedo"));
        let mut files = vec![file("assets/player.glb", &model, true, true), file("assets/base.png", b"base", true, true)];
        for (i, path) in paths.iter().enumerate() {
            let bytes = if i < 2 { vec![0] } else { vec![i as u8] };
            if i != 4 { mount.insert(path, bytes.clone()).unwrap(); }
            files.push(file(path, &bytes, true, i != 5));
        }

        let selected: HashSet<_> = [0, 1, 2, 4, 5].map(|i| paths[i].as_str()).into_iter().collect();
        assert_eq!(non_default_layers(&files, &vfs, &selected, 256), Some([4, 1, 1, 1]));
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 256), Some([2, 1, 1, 1]));
    }

    #[test]
    fn optional_static_maps_keep_the_priority_budget_and_device_limit() {
        let priority = priority_layers(0, Some(100), 256);
        assert_eq!(priority, Some([100, 0, 0, 0]));
        assert_eq!(reserve_static_layers(priority, 100, 256), Some([126, 0, 0, 0]));
        assert_eq!(reserve_static_layers(None, 8, 256), Some([71, 63, 63, 31]));
        assert_eq!(reserve_static_layers(None, 8, 65), Some([64, 63, 63, 31]));
        assert_eq!(reserve_static_layers(None, 8, 64), None);
    }

    #[test]
    fn compact_arrays_preserve_literal_layers_but_ignore_project_slots_and_model_sentinels() {
        let mut world = World::new();
        let vfs = Vfs::new();
        let files = [file("assets/base.png", b"base", true, true)];
        world.spawn((Disabled, MeshRenderer { albedo_tex: 9, normal_tex: 41, orm_tex: 5, emissive_tex: 6, ..Default::default() }));
        let source = me_scene::MeshTextureRef { guid: None, path: files[0].path.clone() };
        world.spawn((MeshRenderer { albedo_tex: 48, ..Default::default() }, MeshTextureRefs { base: Some(source), ..Default::default() }));
        world.spawn(MeshRenderer { albedo_tex: MODEL_SOURCE_ALBEDO, ..Default::default() });
        assert_eq!(startup_layers(&mut world, &files, &vfs, &HashSet::new(), 256), Some([9, 41, 5, 6]));
        assert_eq!(startup_layers(&mut world, &files, &vfs, &HashSet::new(), 32), Some([9, 31, 5, 6]));
    }

    #[test]
    fn skin_albedo_does_not_take_the_last_project_texture_layer() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let model = glb(br#"{"images":[{}]}"#);
        mount.insert("assets/player.glb", model.clone()).unwrap();
        let mut files: Vec<_> = (0..63u8).map(|i| file(&format!("assets/{i}.png"), &[i], true, true)).collect();
        files.push(file("assets/player.glb", &model, true, true));
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 256), Some([64, 63, 63, 31]));
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 65), Some([64, 63, 63, 31]));
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 64), None);
    }

    #[test]
    fn material_budget_keeps_default_base_for_unmounted_models_and_full_defaults_when_needed() {
        let vfs = Vfs::new();
        let files = [file("assets/m.glb", b"model", false, true), file("assets/a.png", b"a", true, true)];
        assert_eq!(non_default_layers(&files, &vfs, &HashSet::new(), 256), Some([63, 1, 1, 1]));
        let mut big = Vec::new();
        for idx in 0..62u8 { big.push(file(&format!("assets/{idx}.png"), &[idx], false, true)); }
        assert_eq!(non_default_layers(&big, &vfs, &HashSet::new(), 256), None);
        assert_eq!(non_default_layers(&big, &vfs, &HashSet::new(), 32), None);
        assert_eq!(model_images(&glb(b"invalid")), None);
        assert_eq!(model_images(b"glTF"), None);
    }
}
