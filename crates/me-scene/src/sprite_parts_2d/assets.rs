use super::*;
use me_asset::{SpriteAssetIndex, SpritePart2D, SpritePartsAssetIndex, sprite_rig::{Skeleton2DAsset, SpriteRig2DAsset, SpriteRigFaultCode}};
use me_base::AssetGuid;

pub(super) type Catalogs = BTreeMap<AssetGuid, Result<Arc<Catalog>, SpritePartFault2D>>;

pub(super) fn load(project: &Path, bindings: Vec<SharedSpriteSkeleton2D>) -> Catalogs {
    if bindings.is_empty() { return BTreeMap::new(); }
    #[cfg(not(target_arch = "wasm32"))]
    let (index, sprites) = match me_asset::ProjectFileSnapshot::scan(project) {
        Ok(snapshot) => (
            Ok(SpritePartsAssetIndex::from_snapshot(&snapshot)),
            SpriteAssetIndex::from_snapshot(&snapshot).map_err(|err| SpritePartFault2D::MissingSlice(err.to_string())),
        ),
        Err(err) => (
            Err(SpritePartFault2D::InvalidLibrary(err.to_string())),
            Err(SpritePartFault2D::MissingSlice(err.to_string())),
        ),
    };
    #[cfg(target_arch = "wasm32")]
    let (index, sprites) = (
        SpritePartsAssetIndex::scan(project).map_err(|err| SpritePartFault2D::InvalidLibrary(err.to_string())),
        SpriteAssetIndex::scan(project).map_err(|err| SpritePartFault2D::MissingSlice(err.to_string())),
    );
    let mut catalogs = BTreeMap::new();
    for binding in bindings {
        catalogs.entry(binding.library_guid).or_insert_with(|| {
            index.as_ref().map_err(Clone::clone).and_then(|index| load_catalog(index, sprites.as_ref(), &binding)).map(Arc::new)
        });
    }
    catalogs
}

#[cfg(feature = "ron-format")]
fn load_catalog(index: &SpritePartsAssetIndex, sprites: Result<&SpriteAssetIndex, &SpritePartFault2D>, binding: &SharedSpriteSkeleton2D) -> Result<Catalog, SpritePartFault2D> {
    let (_, library) = index.load_library(binding.library_guid, &binding.library_path).map_err(|err| SpritePartFault2D::InvalidLibrary(err.to_string()))?;
    let (_, skeleton) = index.load_skeleton(library.skeleton_guid, &library.skeleton_path).map_err(|err| SpritePartFault2D::InvalidSkeleton(err.to_string()))?;
    let parts = library.categories.iter().map(|category| {
        (category.id, category.parts.iter().map(|part| (part.id, load_part(part, library.skeleton_guid, &skeleton.skeleton, sprites))).collect())
    }).collect();
    Ok(Catalog { bind_poses: skeleton.skeleton.joints.iter().map(|joint| (joint.id, joint.bind_pose)).collect(), parts })
}

#[cfg(not(feature = "ron-format"))]
fn load_catalog(_index: &SpritePartsAssetIndex, _sprites: Result<&SpriteAssetIndex, &SpritePartFault2D>, _binding: &SharedSpriteSkeleton2D) -> Result<Catalog, SpritePartFault2D> {
    Err(SpritePartFault2D::InvalidLibrary("RON format disabled in this build".into()))
}

fn load_part(part: &SpritePart2D, skeleton_guid: AssetGuid, skeleton: &Skeleton2DAsset, sprites: Result<&SpriteAssetIndex, &SpritePartFault2D>) -> Result<Part, SpritePartFault2D> {
    use SpritePartFault2D::*;
    if part.skeleton_guid != skeleton_guid { return Err(BoneAssetMismatch); }
    if !part.bind_origin.into_iter().all(f32::is_finite) { return Err(InvalidBindOrigin); }
    let asset = SpriteRig2DAsset { schema_version: SpriteRig2DAsset::SCHEMA_VERSION, skeleton: skeleton.clone(), mesh: part.mesh.clone() };
    let rig = ResolvedSpriteRig2D::from_shared_part(asset).map_err(|err| match err.code() {
        SpriteRigFaultCode::InvalidWeights => InvalidWeights(err.to_string()),
        _ => InvalidMesh(err.to_string()),
    })?;
    let sprite = SpriteReference { guid: Some(part.mesh.source_sprite_guid), path: part.mesh.source_sprite_path.clone(), slice_id: part.mesh.source_sprite_slice_id };
    let sprites = sprites.map_err(Clone::clone)?;
    let missing = |err: me_asset::AssetError| MissingSlice(err.to_string());
    if part.mesh.source_sprite_guid.is_zero() { return Err(MissingSlice("missing source Sprite GUID".into())); }
    let source = sprites.resolve(sprite.guid, &sprite.path).map_err(missing)?;
    let region = source.meta.sprite.region(source.dimensions().map_err(missing)?, sprite.slice_id).map_err(missing)?;
    if part.mesh.vertices.iter().any(|vertex| vertex.pos_px[0] > region.rect_px[2] as f32 || vertex.pos_px[1] > region.rect_px[3] as f32) {
        return Err(InvalidMesh("vertex is outside the current source slice".into()));
    }
    Ok(Part { rig, sprite, bind_origin: part.bind_origin })
}
