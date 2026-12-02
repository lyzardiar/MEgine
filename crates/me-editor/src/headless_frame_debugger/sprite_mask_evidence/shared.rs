//! Shared offscreen Sprite Mask assertions for the native Editor and Player.

#[path = "mixed.rs"]
mod mixed;

use me_app::App;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteAtlasManifest, bake_sprite_atlases};
use me_base::Vec2;
use me_ecs::{Entity, ParentEntity, SceneRecordId, SiblingIndex};
use me_render::sprite_assets::{AtlasSample, SpriteSampling};
use me_render::{ExtractedScene, FrozenFrameSession, SceneRenderer, SpriteMaskIssue, SpriteMaskSampleInfo, sorting_layer_rank};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

pub const FLAG: &str = "--verify-sprite-mask-evidence";
pub const EVIDENCE: &str = "tmp/docs-artifacts/sprite-mask-2d";
const FIXTURE: &str = "assets/sprite-mask-2d";
const ATLAS: &str = "assets/Atlases/World.spriteatlas.ron";
const SHEET: &str = "assets/Textures/MaskSheet.png";
const NORMAL: &str = "assets/Textures/FlatNormal.png";
const REPLAY_TILE: &str = "assets/Tiles/Replay.tile.ron";
const FILLER: &str = "assets/Textures/RepackPage.png";
const SOURCE_GUID: &str = "398417ba-5867-5304-9d7d-4254a7d51f6c";
const K: [u8; 4] = [0, 0, 0, 255];
const G: [u8; 4] = [0, 255, 0, 255];
const R: [u8; 4] = [255, 0, 0, 255];
const SIZES: [[u32; 2]; 2] = [[320, 180], [640, 360]];
const TIES_POINTS: [[u32; 2]; 3] = [[40, 40], [46, 48], [54, 48]];
const OVERLAP_POINTS: [[u32; 2]; 6] = [[40, 40], [46, 48], [50, 48], [58, 48], [70, 48], [82, 48]];

pub type Result<T = ()> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
pub enum Case { Ties, Repack, Mixed }

impl Case {
    fn id(self) -> &'static str {
        match self { Self::Ties => "SM-02", Self::Repack => "SM-05", Self::Mixed => "SM-06" }
    }
}

pub trait Host {
    fn load(&mut self, project: &Path, scene: &Path, size: [u32; 2]) -> Result;
    fn frame_resources(&mut self) -> (&mut App, &mut SceneRenderer);
    fn refresh(&mut self);
    fn tick_fixed(&mut self) -> Result;
    fn capture(&mut self) -> Result<Vec<u8>>;
    fn freeze(&mut self) -> Result<FrozenFrameSession>;
    fn replay_last(&mut self, frame: &mut FrozenFrameSession) -> Result<Vec<u8>>;
}

pub fn options(args: &[OsString]) -> Option<Result<(PathBuf, bool, Option<Case>)>> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("{FLAG} requires an output directory"))?;
        let selector = args.iter().position(|arg| arg == "--case");
        require(args.iter().enumerate().all(|(i, arg)| matches!(arg.to_str(), Some("--nographics" | "--no-gpu-timestamps"))
            || i == index || i == index + 1 || selector.is_some_and(|at| i == at || i == at + 1)), format!("unexpected option for {FLAG}"))?;
        let case = match selector {
            Some(at) => Some(match args.get(at + 1).and_then(|arg| arg.to_str()) {
                Some("SM-02") => Case::Ties,
                Some("SM-05") => Case::Repack,
                Some("SM-06") => Case::Mixed,
                _ => return Err("--case requires SM-02, SM-05 or SM-06".into()),
            }),
            None => None,
        };
        Ok((PathBuf::from(output), args.iter().any(|arg| arg == "--no-gpu-timestamps"), case))
    })())
}

pub fn run(host: &mut impl Host, role: &str, adapter: &str, root: &Path, output: &Path, case: Option<Case>) -> Result {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map_err(display)?.as_nanos();
    let pid = std::process::id();
    let run_dir = output.join(format!("{role}-{pid}-{nonce}"));
    fs::create_dir(&run_dir).map_err(display)?;
    let mut cases = Vec::new();
    let selection = case.as_slice();
    let selection = if selection.is_empty() { &[Case::Ties, Case::Repack] } else { selection };
    let fixture = root.join(FIXTURE);
    for size in SIZES {
        for &case in selection {
            let id = case.id();
            let project = run_dir.join(format!("{id}-{}x{}", size[0], size[1]));
            let mut steps = Vec::new();
            let result = (|| {
                match case {
                    Case::Ties => {
                        let scene = copy_fixture(&fixture, &project, "Ties", &[])?;
                        host.load(&project, &scene, size)?;
                        ties(host, size, &mut steps)
                    }
                    Case::Repack => {
                        let scene = copy_fixture(&fixture, &project, "Overlap", &[])?;
                        repack(host, &project, &scene, size, &mut steps)
                    }
                    Case::Mixed => {
                        let truth = mixed::load_truth(&fixture)?;
                        let scene = copy_fixture(&fixture, &project, "Mixed", &[Path::new(REPLAY_TILE)])?;
                        host.load(&project, &scene, size)?;
                        mixed::verify(host, &project, size, &truth, &mut steps)
                    }
                }
            })();
            cases.push(json!({ "case": id, "size": size, "project": project, "passed": result.is_ok(), "error": result.err(), "steps": steps }));
        }
    }
    let failed = cases.iter().filter(|case| case["passed"] != true).count();
    let report = run_dir.join("report.json");
    let data = json!({ "schema_version": 1, "role": role, "adapter": adapter, "process_id": pid,
        "exit_code": u8::from(failed != 0), "passed": cases.len() - failed, "failed": failed, "cases": cases });
    fs::write(&report, serde_json::to_vec_pretty(&data).map_err(display)?).map_err(display)?;
    println!("Sprite Mask {role}: {} passed, {failed} failed ({})", cases.len() - failed, report.display());
    require(failed == 0, format!("{failed} Sprite Mask checks failed; see {}", report.display()))
}

fn copy_fixture(fixture: &Path, project: &Path, scene: &str, extras: &[&Path]) -> Result<PathBuf> {
    let scene = PathBuf::from(format!("assets/scenes/{scene}.mscene.ron"));
    for relative in [Path::new(ATLAS), Path::new(SHEET), Path::new(NORMAL), scene.as_path()].into_iter().chain(extras.iter().copied()) {
        let destination = project.join(relative);
        fs::create_dir_all(destination.parent().ok_or("missing fixture directory")?).map_err(display)?;
        let source = fixture.join(relative);
        fs::copy(&source, &destination).map_err(|error| format!("copy {}: {error}", source.display()))?;
        fs::copy(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&destination)).map_err(display)?;
    }
    fs::copy(fixture.join("meproject.ron"), project.join("meproject.ron")).map_err(display)?;
    Ok(scene)
}

fn ties(host: &mut impl Host, size: [u32; 2], steps: &mut Vec<Value>) -> Result {
    let before = host.capture()?;
    let first = probes(host, steps, "red-later", size, &before, &TIES_POINTS, &[R, K, R], &[Some(11), None, Some(12)])?;
    swap_siblings(host, [21, 22])?;
    let receivers_swapped = host.capture()?;
    let second = probes(host, steps, "green-later", size, &receivers_swapped, &TIES_POINTS, &[G, K, G], &[Some(11), None, Some(12)])?;
    require(first == second, "swapping the receivers changed the mask winners")?;
    swap_siblings(host, [11, 12])?;
    let masks_swapped = host.capture()?;
    let third = probes(host, steps, "m1-later", size, &masks_swapped, &TIES_POINTS, &[G, K, G], &[Some(11), None, Some(11)])?;
    let (m2, m1) = (second[2].as_ref().ok_or("missing M2 tie evidence")?, third[2].as_ref().ok_or("missing M1 tie evidence")?);
    require((m2.order.0, m2.order.1, m2.order.2) == (m1.order.0, m1.order.1, m1.order.2), "mask winners did not tie on sort layer, order and Z")?;
    compare(steps, "green-later", &receivers_swapped, "m1-later", &masks_swapped)
}

fn swap_siblings(host: &mut impl Host, ids: [u64; 2]) -> Result {
    let (app, _) = host.frame_resources();
    let world = &mut app.world;
    let mut entities = world.query::<(Entity, &SceneRecordId, &SiblingIndex, Option<&ParentEntity>)>();
    let mut hit = |id| entities.iter(world).find(|(_, record, _, _)| record.0 == id)
        .map(|(entity, _, index, parent)| (entity, index.0, parent.map(|parent| parent.0)))
        .ok_or_else(|| format!("missing fixture sibling {id}"));
    let (a, index_a, parent_a) = hit(ids[0])?;
    let (b, index_b, parent_b) = hit(ids[1])?;
    require(parent_a == parent_b && index_a != index_b, "fixture does not contain distinct siblings")?;
    world.entity_mut(a).insert(SiblingIndex(index_b));
    world.entity_mut(b).insert(SiblingIndex(index_a));
    host.refresh();
    Ok(())
}

fn repack(host: &mut impl Host, project: &Path, scene: &Path, size: [u32; 2], steps: &mut Vec<Value>) -> Result {
    let initial = bake(project)?;
    host.load(project, scene, size)?;
    let before = host.capture()?;
    let old = overlap(host, steps, "freeze", size, &before)?;
    let before_page = atlas_page_path(project, &initial, 0)?;
    let old_atlas = atlas_evidence(steps, "freeze", &old, &initial, 0, &before_page)?;
    let mut frozen = host.freeze()?;
    let report = frozen.report();
    require(report.target_size == size && !report.events.is_empty() && frozen.retains_sprite_bindings(), "missing frozen 2D capture")?;
    for sample in old.iter().flatten() {
        require(report.events.iter().filter_map(|event| event.state.world_sprite_mask.as_ref()).any(|event| event.samples.contains(sample)),
            format!("frozen capture is missing mask slice #{}", sample.slice_id))?;
    }
    let last_step = frozen.last_step();

    add_repack_filler(project)?;
    let repacked = bake(project)?;
    let refreshed = host.capture()?;
    let new = overlap(host, steps, "repacked", size, &refreshed)?;
    let after_page = atlas_page_path(project, &repacked, 1)?;
    let new_atlas = atlas_evidence(steps, "repacked", &new, &repacked, 1, &after_page)?;
    require(old_atlas.guid == new_atlas.guid && old_atlas.generation != new_atlas.generation && old_atlas.content_key != new_atlas.content_key,
        "live mask samples did not move to a new publication of the same atlas")?;
    for (old, new) in old.iter().flatten().zip(new.iter().flatten()) {
        require(old.entity_bits == new.entity_bits && old.sprite_guid == new.sprite_guid && old.slice_id == new.slice_id && old.generation < new.generation,
            format!("repacked sample did not advance generation for slice #{}", old.slice_id))?;
    }

    let replay = host.replay_last(&mut frozen)?;
    steps.push(json!({ "checkpoint": "frozen-replay", "last_step": last_step, "atlas_generation": old_atlas.generation,
        "live_atlas_generation": new_atlas.generation }));
    compare(steps, "freeze", &before, "repacked", &refreshed)?;
    compare(steps, "freeze", &before, "frozen-replay", &replay)?;
    source_fallback(host, project, size, steps, &before, &mut frozen, &new_atlas, &after_page)?;
    let restored = host.capture()?;
    let samples = overlap(host, steps, "restore-m2", size, &restored)?;
    let restored_atlas = atlas_evidence(steps, "restore-m2", &samples, &repacked, new_atlas.page, &after_page)?;
    require(restored_atlas == new_atlas, "restored masks did not use the restored publication")?;
    compare(steps, "freeze", &before, "restore-m2", &restored)
}

fn source_fallback(host: &mut impl Host, project: &Path, size: [u32; 2], steps: &mut Vec<Value>, before: &[u8],
    frozen: &mut FrozenFrameSession, publication: &AtlasSample, page: &Path) -> Result {
    let quarantined = page.with_extension("mcook.disabled");
    fs::rename(page, &quarantined).map_err(display)?;
    let pixels = host.capture()?;
    let fallback = overlap(host, steps, "source-fallback", size, &pixels)?;
    require(fallback.iter().flatten().all(|sample| matches!(&sample.sampling, SpriteSampling::SourceFallback { atlas, .. } if atlas == publication)),
        "missing atlas page did not switch both masks to source fallback")?;
    compare(steps, "freeze", before, "source-fallback", &pixels)?;
    let _ = host.frame_resources().1.take_sprite_mask_diagnostics();

    let sheet = project.join(SHEET);
    let sidecar = AssetMeta::sidecar_path(&sheet);
    let original_sidecar = fs::read(&sidecar).map_err(display)?;
    let mut meta = AssetMeta::read(&sheet, SHEET, ImporterKind::Sprite).map_err(display)?;
    let mut atlas = SpriteAtlas::load(&project.join(ATLAS)).map_err(display)?;
    let original_atlas = atlas.clone();
    meta.sprite.slices.retain(|slice| slice.id != 2);
    atlas.entries.retain(|entry| !matches!(entry, SpriteAtlasEntry::Sprite { guid, slice_id: 2, .. } if *guid == meta.guid));
    meta.write(&sheet).map_err(display)?;
    atlas.write(&project.join(ATLAS)).map_err(display)?;
    let missing = host.capture()?;
    probes(host, steps, "missing-m2", size, &missing, &OVERLAP_POINTS, &[G, K, K, G, K, K],
        &[Some(11), None, None, Some(11), None, None])?;
    let (app, renderer) = host.frame_resources();
    let diagnostics: Vec<_> = renderer.take_sprite_mask_diagnostics().into_iter().map(|diagnostic| {
        (me_scene::scene_record_id(&app.world, diagnostic.entity), diagnostic.issue, diagnostic.reference.slice_id)
    }).collect();
    host.capture()?;
    let repeated = host.frame_resources().1.take_sprite_mask_diagnostics();
    steps.push(json!({ "checkpoint": "missing-m2-diagnostics", "first": diagnostics, "repeat_count": repeated.len() }));
    require(diagnostics == [(Some(12), SpriteMaskIssue::SpriteMaskMissingSlice, 2)] && repeated.is_empty(), "M2 missing-slice diagnostic was absent or repeated")?;
    let replay = host.replay_last(frozen)?;
    compare(steps, "freeze", before, "frozen-replay-with-live-m2-missing", &replay)?;

    fs::write(&sidecar, original_sidecar).map_err(display)?;
    original_atlas.write(&project.join(ATLAS)).map_err(display)?;
    fs::rename(&quarantined, page).map_err(display)
}

fn add_repack_filler(project: &Path) -> Result {
    let path = project.join(FILLER);
    let mut atlas = SpriteAtlas::load(&project.join(ATLAS)).map_err(display)?;
    let meta = AssetMeta::for_path(FILLER, ImporterKind::Sprite);
    image::RgbaImage::from_pixel(atlas.max_page_size, atlas.max_page_size, image::Rgba([255; 4])).save(&path).map_err(display)?;
    meta.write(&path).map_err(display)?;
    atlas.entries.push(SpriteAtlasEntry::Sprite { guid: meta.guid, path: FILLER.into(), slice_id: 0 });
    atlas.write(&project.join(ATLAS)).map_err(display)
}

fn bake(project: &Path) -> Result<SpriteAtlasManifest> {
    let [atlas]: [SpriteAtlasManifest; 1] = bake_sprite_atlases(project, false).map_err(display)?.try_into()
        .map_err(|_| "expected a single published fixture atlas")?;
    Ok(atlas)
}

fn atlas_page_path(project: &Path, manifest: &SpriteAtlasManifest, page: u32) -> Result<PathBuf> {
    let index = SpriteAssetIndex::scan(project).map_err(display)?;
    let catalog = SpriteAtlasCatalog::open(project, &index).map_err(display)?;
    catalog.page_path(manifest, page).filter(|path| path.is_file()).ok_or_else(|| format!("missing published atlas page {page}"))
}

fn atlas_evidence(steps: &mut Vec<Value>, checkpoint: &str, samples: &[Option<SpriteMaskSampleInfo>],
    manifest: &SpriteAtlasManifest, expected_page: u32, path: &Path) -> Result<AtlasSample> {
    let mut publication = None;
    for sample in samples.iter().flatten() {
        let SpriteSampling::Atlas(atlas) = &sample.sampling else { return Err(format!("{checkpoint}: expected live atlas sampling")); };
        require(atlas.guid == manifest.atlas_guid && atlas.content_key == manifest.content_key && !atlas.generation.is_empty()
            && sample.generation != 0 && atlas.page == expected_page, format!("{checkpoint}: unexpected page or generation for slice #{}", sample.slice_id))?;
        require(publication.as_ref().is_none_or(|prior| prior == atlas), format!("{checkpoint}: masks used different pages"))?;
        publication = Some(atlas.clone());
    }
    let atlas = publication.ok_or_else(|| format!("{checkpoint}: no live atlas sample"))?;
    let page = manifest.pages.iter().find(|page| page.page_index == atlas.page).ok_or("missing published page fingerprint")?;
    require(!page.payload_hash.is_empty(), "empty published page fingerprint")?;
    steps.push(json!({ "checkpoint": checkpoint, "atlas_guid": atlas.guid.to_string(), "page": atlas.page, "atlas_generation": atlas.generation,
        "content_key": atlas.content_key, "page_path": path, "page_payload_blake3": page.payload_hash }));
    Ok(atlas)
}

fn overlap(host: &mut impl Host, steps: &mut Vec<Value>, name: &str, size: [u32; 2], rgba: &[u8]) -> Result<Vec<Option<SpriteMaskSampleInfo>>> {
    probes(host, steps, name, size, rgba, &OVERLAP_POINTS, &[G, K, G, G, G, K], &[Some(11), None, Some(12), Some(11), Some(12), None])
}

fn probes(host: &mut impl Host, steps: &mut Vec<Value>, name: &str, [width, height]: [u32; 2], rgba: &[u8], points: &[[u32; 2]],
    colors: &[[u8; 4]], winners: &[Option<u64>]) -> Result<Vec<Option<SpriteMaskSampleInfo>>> {
    require(points.len() == colors.len() && points.len() == winners.len() && rgba.len() == (width * height * 4) as usize,
        format!("{name}: missing probes or invalid frame dimensions"))?;
    let (app, renderer) = host.frame_resources();
    let world = &app.world;
    let scene = world.resource::<ExtractedScene>();
    let sort_pair = (sorting_layer_rank("Default"), 0);
    let mut actual = Vec::new();
    let mut samples = Vec::new();
    let mut failures = Vec::new();
    for ((&logical, &expected_rgba), &expected_winner) in points.iter().zip(colors).zip(winners) {
        let [x, y] = if width == 320 { logical } else { logical.map(|axis| 2 * axis + 1) };
        require(x < width && y < height, format!("{name}: probe {x},{y} is out of bounds"))?;
        let offset = ((y * width + x) * 4) as usize;
        let pixel = &rgba[offset..offset + 4];
        // Pixel centers on the fixture's orthographic world plane, with 32 base pixels per unit.
        let px_per_unit = width as f32 / 10.0;
        let point = Vec2::new((x as f32 + 0.5 - width as f32 * 0.5) / px_per_unit, (height as f32 * 0.5 - y as f32 - 0.5) / px_per_unit);
        let winner = renderer.sprite_mask_winner_at_world(scene, sort_pair, point);
        let stable_id = winner.as_ref().and_then(|sample| Entity::try_from_bits(sample.entity_bits)).and_then(|entity| me_scene::scene_record_id(world, entity));
        actual.push(json!({ "logical_xy": logical, "pixel_xy": [x, y], "world_xy": point.to_array(), "actual_rgba": pixel, "expected_rgba": expected_rgba,
            "winner_stable_id": stable_id, "expected_winner_stable_id": expected_winner, "winner_guid": winner.as_ref().map(|sample| sample.sprite_guid.to_string()),
            "winner_sample": winner }));
        let identity_matches = match (expected_winner, &winner) {
            (None, None) => true,
            (Some(id), Some(sample)) => stable_id == Some(id) && sample.sprite_guid.to_string() == SOURCE_GUID && u64::from(sample.slice_id) == id - 10,
            _ => false,
        };
        if !identity_matches || pixel.iter().zip(expected_rgba).any(|(&a, b)| a.abs_diff(b) > 1) { failures.push(logical); }
        samples.push(winner);
    }
    steps.push(json!({ "checkpoint": name, "sort_pair": sort_pair, "probes": actual }));
    require(failures.is_empty(), format!("{name}: pixel or winner mismatch at {failures:?}"))?;
    Ok(samples)
}

fn compare(steps: &mut Vec<Value>, reference: &str, before: &[u8], actual: &str, after: &[u8]) -> Result {
    require(!before.is_empty() && before.len() == after.len() && before.len() % 4 == 0, format!("{actual}: missing or unequal full frames"))?;
    let changed_pixels = before.chunks_exact(4).zip(after.chunks_exact(4)).filter(|(a, b)| a != b).count();
    let max_lsb = before.iter().zip(after).map(|(&a, &b)| a.abs_diff(b)).max().ok_or("missing full-frame bytes")?;
    steps.push(json!({ "checkpoint": "full-frame-diff", "reference": reference, "actual": actual, "compared_pixels": before.len() / 4,
        "changed_pixels": changed_pixels, "max_lsb": max_lsb }));
    require(changed_pixels == 0, format!("{actual}: {changed_pixels} pixels differ from {reference}, max {max_lsb} LSB"))
}

pub fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn require(ok: bool, detail: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(detail.into()) } }
