use super::*;
use me_asset::{TileAnimation, TileAnimationClock, TileAnimationFrameWarning, TileAnimationSampler, TileAsset};

pub(crate) struct ReadyTileAnimation {
    animation: TileAnimation,
    sampler: TileAnimationSampler,
    pub(crate) frames: Box<[AnimationFrame]>,
}

#[derive(PartialEq)]
pub(crate) struct AnimationFrame {
    pub(crate) state: TileAssetState,
    authored_path: String,
}

impl PartialEq for ReadyTileAnimation {
    fn eq(&self, other: &Self) -> bool { self.animation == other.animation && self.frames == other.frames }
}

impl ReadyTileAnimation {
    fn new(animation: &TileAnimation, frames: Vec<AnimationFrame>) -> Option<Self> {
        if frames.len() != animation.frames.len() { return None; }
        Some(Self { sampler: TileAnimationSampler::new(animation).ok()?, animation: animation.clone(), frames: frames.into_boxed_slice() })
    }

    pub(crate) fn load(project: &Path, renderer: &mut SceneRenderer, sprites: &mut Result<SpriteAssets, String>,
        tile_path: &str, asset: &TileAsset, watched: &mut HashSet<PathBuf>) -> Option<Arc<Self>>
    {
        let animation = asset.animation.as_ref().filter(|animation| animation.plays_at_runtime())?;
        let frames = (0..animation.frames.len()).map(|index| {
            let reference = asset.sprite_reference(Some(index)).expect("validated animation frame");
            let state = load_output(project, renderer, sprites, tile_path, reference.sprite, reference.sprite_path, (asset.tint, asset.normal_scale), watched);
            AnimationFrame { state, authored_path: reference.sprite_path.to_owned() }
        }).collect();
        Self::new(animation, frames).map(Arc::new)
    }

    pub(crate) fn frame_index(&self, clock: TileAnimationClock, cell: CellCoord) -> Option<(usize, bool)> {
        if self.frames.len() == 1 { return Some((0, false)); }
        self.sampler.sample_runtime(clock, cell.x, cell.y).map(|sample| (sample.frame_index, true))
    }

    pub(crate) fn warning(&self, guid: AssetGuid, base: &ReadyTile, index: usize) -> Option<TileAnimationFrameWarning> {
        let frame = self.frames.get(index)?;
        let TileAssetState::Missing { sprite: Some(sprite), reason } = &frame.state else { return None; };
        Some(TileAnimationFrameWarning { tile_guid: guid, tile_path: base.tile_path.clone(), frame_index: index,
            sprite: *sprite, sprite_path: frame.authored_path.clone(), reason: reason.clone() })
    }
}
