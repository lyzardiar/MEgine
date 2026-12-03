//! RV-05 Game and Inspector evidence for deleting and restoring the same RuleTile base.

use super::{input::geometry, observations::{BLUE, Expect, ORANGE, PURPLE, center, pixel, view_labels}, *};
use me_asset::{AssetMeta, ImporterKind, TileCollision::{None as Empty, SolidCell}};
use me_physics::sample_physics_2d;

pub(super) const CASE: Case = ("RV-05", MAIN, Replay::missing_base);

const V_CELL: [i32; 2] = [0, 0];
const MAGENTA: [u8; 4] = [255, 0, 255, 255];
const READY: [Expect; 5] = [
    ([-1, 0], Some(10), BLUE, SolidCell), (V_CELL, Some(10), ORANGE, SolidCell),
    ([-1, 4], Some(10), ORANGE, SolidCell), ([0, 4], Some(10), BLUE, SolidCell), ([4, 0], None, PURPLE, Empty),
];
const MISSING: [Expect; 1] = [(V_CELL, None, MAGENTA, Empty)];

impl Replay {
    fn missing_base(&mut self) -> VerifyResult {
        let base_path = self.driver.root().join(BASE);
        let sidecar_path = AssetMeta::sidecar_path(&base_path);
        let base = fs::read(&base_path).map_err(|error| format!("RV-05 requires the legal baseline {}: {error}", base_path.display()))?;
        let sidecar = fs::read(&sidecar_path).map_err(|error| format!("RV-05 requires the legal sidecar {}: {error}", sidecar_path.display()))?;
        let base_guid = self.guid(BASE, ImporterKind::RuleTile)?.to_string();
        let variant_guid = self.guid(VARIANT, ImporterKind::RuleTileVariant)?.to_string();
        let second_variant_guid = self.guid(V2, ImporterKind::RuleTileVariant)?.to_string();
        let authored = [&base_guid, &variant_guid, &variant_guid, &second_variant_guid, &variant_guid];
        let legal = self.rv05_stage("missing-base-legal", &READY, false)?;
        self.inspect_asset(VARIANT);
        self.narrow()?;

        let deleted = catch_unwind(AssertUnwindSafe(|| -> Result<Value, Box<dyn std::error::Error>> {
            fs::remove_file(&base_path)?;
            fs::remove_file(&sidecar_path)?;
            self.driver.editor.state.refresh_assets();
            self.rv05_stage("missing-base-deleted", &MISSING, true)
        }));

        fs::write(&base_path, base)?;
        fs::write(&sidecar_path, sidecar)?;
        self.driver.editor.state.refresh_assets();
        let restored = self.rv05_stage("missing-base-restored", &READY, true)?;
        let deleted = match deleted { Ok(result) => result?, Err(panic) => std::panic::resume_unwind(panic) };

        assert_eq!(self.guid(BASE, ImporterKind::RuleTile)?.to_string(), base_guid, "restored original base GUID");
        assert_eq!(legal["base_input"], restored["base_input"], "restored base and sidecar bytes");
        assert_eq!(deleted["base_input"]["present"], false, "base file was deleted");
        assert_eq!(deleted["base_input"]["sidecar_present"], false, "base sidecar was deleted");
        assert_eq!(restored["game_rgba_blake3"], legal["game_rgba_blake3"], "restored Game frame");
        assert_ne!(deleted["game_rgba_blake3"], legal["game_rgba_blake3"], "deleted Game frame must differ from legal control");

        let mut previous_step = None;
        for (stage, missing) in [(&legal, false), (&deleted, true), (&restored, false)] {
            let name = stage["checkpoint"].as_str().unwrap_or("RV-05");
            let step = stage["physics"]["fixed_step"].as_u64().ok_or_else(|| format!("{name}: rv-physics fixed-step evidence is missing"))?;
            if let Some(prior) = previous_step { assert_eq!(step, prior + 1, "{name}: one fixed step per phase"); }
            previous_step = Some(step);
            let chunks = stage["collision_chunks"].as_array().expect("RV-05 collision chunks");
            assert_eq!(chunks.iter().filter(|chunk| chunk["status"] == "present").count(), if missing { 0 } else { 2 }, "{name}: published collision chunks");
            for ((cell, _, _, collision), guid) in READY.into_iter().zip(authored) {
                let sample = stage["cells"].as_array().and_then(|samples| samples.iter().find(|sample| sample["cell"] == json!(cell)))
                    .ok_or_else(|| format!("{name}: cell {cell:?} evidence is missing"))?;
                assert_eq!(sample["actual_guid"], guid.as_str(), "{name} cell {cell:?}: original logical GUID");
                let solid = !missing && collision == SolidCell;
                assert_eq!(sample["physical_solid"], json!({"computed":solid, "published":solid}), "{name} cell {cell:?}: fixed-step geometry and Rapier");
                if missing && cell == V_CELL {
                    assert_eq!(sample["status"], "MissingBase", "deleted V resolution status");
                    assert_eq!(sample["base_guid"], base_guid.as_str(), "deleted V still references original A");
                    assert_eq!(sample["base_path"], BASE, "deleted V keeps the original base path");
                }
            }
        }
        Ok(())
    }

    fn rv05_stage(&mut self, name: &str, expected: &[Expect], inspector: bool) -> Result<Value, Box<dyn std::error::Error>> {
        let base_path = self.driver.root().join(BASE);
        let base_input = input_fingerprint(BASE, &base_path, &AssetMeta::sidecar_path(&base_path))?;
        self.steps.push(json!({"input_state":name, "base_input":base_input}));
        let before = sample_physics_2d(&self.driver.editor.app.world, &[], &[], &[]).fixed_step;
        let missing = base_input["present"] == false;
        let image = self.frame_with_editor(name, expected, inspector, |_, tree, _| {
            let pane = geometry(tree, "InspectorBody").0;
            assert!((pane.width - 200.0).abs() < 0.1, "{name}: incorrect Inspector width {pane:?}");
            let labels = view_labels(tree);
            let diagnostic = "RuleTileVariant::missing_base";
            assert_eq!(labels.iter().any(|(id, text)| id.starts_with(diagnostic) && text.starts_with("Missing base")), missing, "{name}: base diagnostic");
            for (id, _) in labels.iter().filter(|(id, _)| ["RuleTileVariant::base_path", "RuleTileVariant::base_guid", diagnostic].iter().any(|prefix| id.starts_with(prefix))) {
                let (rect, clip, _) = geometry(tree, id);
                assert!(clip.contains(rect.x, rect.y) && rect.x + rect.width <= clip.x + clip.width + 0.1 && rect.y + rect.height <= clip.y + clip.height + 0.1, "{name}: {id} clipped in Inspector");
            }
            let locate = if missing { "RuleTileVariantLocateBaseBtn::disabled" } else { "RuleTileVariantLocateBaseBtn" };
            for (id, enabled) in [("RuleTileVariantChangeBaseBtn", true), (locate, !missing)] {
                let (rect, clip, button) = geometry(tree, id);
                assert_eq!(button, enabled, "{name}: {id} availability");
                assert!(clip.contains(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), "{name}: {id} hidden in Inspector");
            }
        })?;
        let after = sample_physics_2d(&self.driver.editor.app.world, &[], &[], &[]).fixed_step;
        let step = self.steps.last_mut().expect("Game checkpoint evidence");
        assert_eq!(step["physics"]["fixed_step"], before + 1, "{name}: expected one publication step");
        assert_eq!(step["physics"]["fixed_step"], after, "{name}: capture advanced physics");
        step["fixed_step_after_capture"] = json!(after);
        step["base_input"] = base_input;
        step["game_rgba_blake3"] = json!(blake3::hash(image.as_raw()).to_hex().to_string());
        step["pixels"] = json!(READY.map(|(cell, ..)| json!({"cell":cell, "point":center(cell), "rgba":pixel(&image, center(cell))})));
        Ok(step.clone())
    }
}
