//! RV-05 Game evidence for deleting and restoring the same RuleTile base.

use super::{observations::{BLUE, Expect, ORANGE, PURPLE, center, pixel}, *};
use me_asset::{AssetMeta, ImporterKind, TileCollision::{None as Empty, SolidCell}};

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
        let legal = self.rv05_stage("missing-base-legal", &READY)?;

        let deleted = catch_unwind(AssertUnwindSafe(|| -> Result<Value, Box<dyn std::error::Error>> {
            fs::remove_file(&base_path)?;
            fs::remove_file(&sidecar_path)?;
            self.driver.editor.state.refresh_assets();
            self.rv05_stage("missing-base-deleted", &MISSING)
        }));

        fs::write(&base_path, base)?;
        fs::write(&sidecar_path, sidecar)?;
        self.driver.editor.state.refresh_assets();
        let restored = self.rv05_stage("missing-base-restored", &READY)?;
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

    fn rv05_stage(&mut self, name: &str, expected: &[Expect]) -> Result<Value, Box<dyn std::error::Error>> {
        let base_path = self.driver.root().join(BASE);
        let base_input = input_fingerprint(BASE, &base_path, &AssetMeta::sidecar_path(&base_path))?;
        self.steps.push(json!({"input_state":name, "base_input":base_input}));
        let image = self.frame(name, expected, false)?;
        let step = self.steps.last_mut().expect("Game checkpoint evidence");
        step["base_input"] = base_input;
        step["game_rgba_blake3"] = json!(blake3::hash(image.as_raw()).to_hex().to_string());
        step["pixels"] = json!(READY.map(|(cell, ..)| json!({"cell":cell, "point":center(cell), "rgba":pixel(&image, center(cell))})));
        Ok(step.clone())
    }
}
