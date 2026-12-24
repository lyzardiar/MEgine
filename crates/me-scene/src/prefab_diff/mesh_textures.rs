use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Field, asset_identity, required}};
use crate::{EntityRecord, MaterialMap, MeshTextureRef, MeshTextureRefs, format::SerializedMeshRenderer, skinning_3d::{StaticMesh3D, UNRESOLVED_MESH}};
use me_base::AssetGuid;

pub(crate) fn identity(reference: &MeshTextureRef) -> (Option<AssetGuid>, &str, u32) {
    asset_identity((reference.guid, reference.path.as_str(), 0))
}

fn slot_layer(map: MaterialMap, mesh: &SerializedMeshRenderer) -> u32 {
    match map {
        MaterialMap::Base => mesh.albedo_tex,
        MaterialMap::Normal => mesh.normal_tex,
        MaterialMap::Orm => mesh.orm_tex,
        MaterialMap::Emission => mesh.emissive_tex,
    }
}

fn set_slot_layer(map: MaterialMap, mesh: &mut SerializedMeshRenderer, layer: u32) {
    match map {
        MaterialMap::Base => mesh.albedo_tex = layer,
        MaterialMap::Normal => mesh.normal_tex = layer,
        MaterialMap::Orm => mesh.orm_tex = layer,
        MaterialMap::Emission => mesh.emissive_tex = layer,
    }
}

pub(super) const ALBEDO: Field = Field { key: "mesh.albedo_tex", read: read::<0>, write: write::<0> };
pub(super) const NORMAL: Field = Field { key: "mesh.normal_tex", read: read::<1>, write: write::<1> };
pub(super) const ORM: Field = Field { key: "mesh.orm_tex", read: read::<2>, write: write::<2> };
pub(super) const EMISSION: Field = Field { key: "mesh.emissive_tex", read: read::<3>, write: write::<3> };

fn read<const SLOT: usize>(record: &EntityRecord) -> Result<Option<Value>, Error> {
    let map = MaterialMap::ALL[SLOT];
    let Some(mesh) = &record.mesh else { return Ok(None); };
    match record.mesh_textures.as_ref().and_then(|textures| textures.get_map(map)) {
        Some(reference) => Value::project(reference, &identity(reference)).map(Some),
        None => Value::read(&slot_layer(map, mesh)),
    }
}

fn write<const SLOT: usize>(record: &mut EntityRecord, value: Option<&Value>) -> Result<(), Error> {
    let map = MaterialMap::ALL[SLOT];
    let value = required(value)?;
    let (layer, reference) = match value.decode::<u32>() {
        Ok(layer) => (layer, None),
        Err(_) => (0, Some(value.decode::<MeshTextureRef>()?)),
    };
    let mesh = record.mesh.as_mut().ok_or(Error::ComponentMissing)?;
    set_slot_layer(map, mesh, layer);
    if reference.is_some() || record.mesh_textures.is_some() {
        let textures = record.mesh_textures.get_or_insert_with(MeshTextureRefs::default);
        textures.set_map(map, reference);
        if textures.is_empty() { record.mesh_textures = None; }
    }
    Ok(())
}

pub(super) fn normalize(record: &mut EntityRecord) {
    if let (Some(mesh), Some(textures)) = (&mut record.mesh, &record.mesh_textures)
        && !textures.is_empty()
    {
        textures.clear_serialized_layers(mesh);
    } else {
        record.mesh_textures = None;
    }
}

pub(super) fn read_mesh(record: &EntityRecord) -> Result<Option<Value>, Error> {
    let Some(mesh) = &record.mesh else { return Ok(None); };
    let binding = &record.static_mesh_3d;
    let Some(textures) = record.mesh_textures.as_ref().filter(|textures| !textures.is_empty()) else {
        return match binding {
            Some(binding) => Value::new(&(mesh, binding)),
            None => Value::new(mesh),
        }.map(Some);
    };
    let mut mesh = mesh.clone();
    textures.clear_serialized_layers(&mut mesh);
    let comparable = MaterialMap::ALL.map(|map| textures.get_map(map).map(identity));
    Value::project(&(&mesh, binding, textures), &(&mesh, binding, comparable)).map(Some)
}

pub(super) fn write_mesh(record: &mut EntityRecord, value: Option<&Value>) -> Result<(), Error> {
    let (mesh, binding, textures) = match value {
        None => (None, None, None),
        Some(value) => {
            let (mut mesh, binding, textures) =
                if let Ok((mesh, binding, textures)) = value.decode::<(SerializedMeshRenderer, Option<StaticMesh3D>, MeshTextureRefs)>() {
                    (mesh, binding, (!textures.is_empty()).then_some(textures))
                } else if let Ok((mesh, binding)) = value.decode::<(SerializedMeshRenderer, StaticMesh3D)>() {
                    (mesh, Some(binding), None)
                } else {
                    (value.decode::<SerializedMeshRenderer>()?, None, None)
                };
            if binding.is_some() { mesh.mesh_id = UNRESOLVED_MESH; }
            if let Some(textures) = &textures {
                textures.clear_serialized_layers(&mut mesh);
            }
            (Some(mesh), binding, textures)
        }
    };
    if record.skinned_mesh_3d.is_some() && (binding.is_some() || mesh.as_ref().is_none_or(|mesh| mesh.mesh_id != UNRESOLVED_MESH)) {
        return Err(Error::InvalidValue("Skinned Mesh requires its own source".into()));
    }
    record.mesh = mesh;
    record.static_mesh_3d = binding;
    record.mesh_textures = textures;
    Ok(())
}
