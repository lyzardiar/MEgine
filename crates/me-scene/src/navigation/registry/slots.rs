//! Per-`agent_type_id` navigation mesh slot state and refresh helpers.

use super::{
    NavAreaFilter3D, NavLinkEdge3D, NavMesh3D, NavMeshAssetStatus3D, NavMeshLinkDiagnostic3D,
    NavMeshLookup3D, NavMeshSurface3D, NavMeshWarnKey, NavMeshWarnKind, NavPathResult3D,
    NavProjection3D, NavQueryOptions3D, areas, unavailable_path,
};
use crate::navigation::links::{LINK_POSITION_EPSILON, LinkRegistry, SurfaceIdentity};
use crate::navigation::obstacles::{ObstacleSnapshot, RuntimeObstacles};
use me_asset::navmesh::{NavMeshAssetError, NavMeshAssetIndex};
use me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID;
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, World};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Default)]
pub struct NavMeshSlot3D {
    pub status: NavMeshAssetStatus3D,
    pub active_surface: Option<Entity>,
    pub active_guid: Option<AssetGuid>,
    pub active_path: String,
    pub loaded_mesh: Option<Arc<NavMesh3D>>,
    pub revision: u64,
    pub diagnostic: Option<String>,
    pub warned_keys: HashSet<NavMeshWarnKey>,
    pub(super) baked_hash: Option<[u8; 32]>,
    pub(super) live_hash: Option<[u8; 32]>,
    pub(super) binary: Option<Arc<[u8]>>,
    pub(super) area_edit: Option<areas::AreaEdit>,
    pub(super) invalid: Option<NavMeshAssetError>,
    pub(in crate::navigation) links: LinkRegistry,
    pub(in crate::navigation) obstacles: RuntimeObstacles,
}

impl NavMeshSlot3D {
    pub fn find_path(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D) -> NavPathResult3D {
        self.find_path_filtered(start, goal, options, &NavAreaFilter3D::DEFAULT)
    }

    pub fn find_path_filtered(
        &self,
        start: Vec3,
        goal: Vec3,
        options: NavQueryOptions3D,
        filter: &NavAreaFilter3D,
    ) -> NavPathResult3D {
        self.obstacles
            .effective_mesh(self.loaded_mesh.as_ref())
            .map_or_else(unavailable_path, |mesh| {
                mesh.find_path_with_obstacles_filtered(
                    start,
                    goal,
                    options,
                    &self.effective_edges(),
                    &self.obstacles.snapshot.bounds,
                    filter,
                )
            })
    }

    pub fn project_point_filtered(
        &self,
        point: Vec3,
        extents: [f32; 3],
        filter: &NavAreaFilter3D,
    ) -> Option<NavProjection3D> {
        self.effective_mesh()?.project_point_filtered(point, extents, filter)
    }

    pub fn effective_mesh(&self) -> Option<&NavMesh3D> {
        self.obstacles.effective_mesh(self.loaded_mesh.as_ref()).map(Arc::as_ref)
    }

    pub(super) fn effective_edges(&self) -> Arc<[NavLinkEdge3D]> {
        let Some(mesh) = &self.obstacles.snapshot.carved_mesh else {
            return self.links.edges.clone();
        };
        let project = |point| mesh.project_point(point, [LINK_POSITION_EPSILON; 3]);
        self.links
            .edges
            .iter()
            .filter_map(|edge| {
                let entry = project(edge.entry.position)?;
                let exit = project(edge.exit.position)?;
                Some(NavLinkEdge3D { entry, exit, ..*edge })
            })
            .collect()
    }

    pub(super) fn warn_once(&mut self, key: NavMeshWarnKey, message: &str) {
        if self.warned_keys.insert(key.clone()) {
            tracing::warn!(?key, "{message}");
        }
    }

    pub(super) fn bump_revision(&mut self) {
        self.revision = self.revision.checked_add(1).expect("navigation revision exhausted");
    }

    pub(super) fn clear_faults(&mut self) {
        self.warned_keys.retain(|key| {
            matches!(key.kind, NavMeshWarnKind::GuidFallback | NavMeshWarnKind::MultipleActiveSurfaces)
        });
    }

    pub(super) fn unassign(&mut self) {
        if self.status != NavMeshAssetStatus3D::Unassigned
            && (self.loaded_mesh.is_some() || self.active_guid.is_some() || !self.active_path.is_empty())
        {
            self.bump_revision();
        }
        self.status = NavMeshAssetStatus3D::Unassigned;
        self.active_guid = None;
        self.active_path.clear();
        self.diagnostic = None;
        self.loaded_mesh = None;
        self.binary = None;
        self.area_edit = None;
        self.invalid = None;
        self.baked_hash = None;
        self.warned_keys.retain(|key| key.kind == NavMeshWarnKind::MultipleActiveSurfaces);
    }

    pub(super) fn refresh_from_surface(
        &mut self,
        world: &mut World,
        agent_type_id: u32,
        active: Option<(Entity, NavMeshSurface3D)>,
        multiple: bool,
        index_result: Option<&Result<NavMeshAssetIndex, NavMeshAssetError>>,
        live_hash: Option<[u8; 32]>,
        force_revision: bool,
    ) {
        let previous_revision = self.revision;
        let previous_surface = self.active_surface;
        self.live_hash = live_hash;
        self.active_surface = active.as_ref().map(|(entity, _)| *entity);
        if let Some((entity, binding)) =
            active.filter(|(_, s)| s.asset_guid.is_some_and(|guid| !guid.is_zero()) || !s.asset_path.is_empty())
        {
            let Some(index_result) = index_result else {
                return;
            };
            let result = index_result
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|index| index.resolve(binding.asset_guid, &binding.asset_path));
            let dirty = self.area_edit.as_ref().filter(|edit| edit.dirty());
            let force_revision = force_revision || previous_surface != Some(entity) && dirty.is_some();
            let source = result.as_ref().ok().and_then(Option::as_ref);
            let same_mesh = !force_revision
                && source.is_some_and(|source| {
                    self.active_guid == Some(source.guid) && self.binary.as_deref() == Some(source.binary.as_ref())
                });
            if !force_revision
                && !crate::navigation::agent::is_navigation_play(world)
                && let Some(edit) = dirty.filter(|edit| binding.asset_guid == Some(edit.source.guid))
                && !(same_mesh && source.is_some_and(|source| edit.same_metadata(source)))
            {
                self.diagnostic = Some(areas::EXTERNAL_CHANGE.into());
                self.finish_refresh(world, previous_revision, multiple, agent_type_id);
                return;
            }
            let result = result.and_then(|source| {
                let Some(source) = source else {
                    return Ok(None);
                };
                if source.guid_fallback {
                    self.warn_once(
                        NavMeshWarnKey {
                            kind: NavMeshWarnKind::GuidFallback,
                            guid: binding.asset_guid,
                            path: source.path.clone(),
                        },
                        "navigation AssetGuid unavailable, using the saved path",
                    );
                }
                if same_mesh {
                    if let Some(error) = &self.invalid {
                        return Err(error.clone());
                    }
                    return Ok(Some((source, None)));
                }
                self.binary = Some(source.binary.clone());
                match source.decode_with_areas() {
                    Ok(archive) => Ok(Some((source, Some(archive)))),
                    Err(error) => {
                        self.invalid = Some(error.clone());
                        Err(error)
                    }
                }
            });
            match result {
                Ok(Some((source, archive))) => {
                    let mesh_loaded = archive.is_some();
                    if let Some((archive, areas)) = archive {
                        self.baked_hash = Some(archive.source_geometry_blake3);
                        let mut mesh = NavMesh3D::from_archive(archive);
                        if areas.iter().any(|&area| area != 0) {
                            let applied = mesh.set_polygon_areas(&areas);
                            debug_assert!(applied, "area table was validated during decode");
                        }
                        let mesh = Arc::new(mesh);
                        self.area_edit = Some(areas::AreaEdit::new(&source, &mesh));
                        self.loaded_mesh = Some(mesh);
                    } else if let Some(edit) =
                        self.area_edit.as_mut().filter(|edit| !edit.dirty() && !edit.same_metadata(&source))
                    {
                        edit.source.clone_from(&source);
                    }
                    let status = if live_hash.is_some() && live_hash != self.baked_hash {
                        NavMeshAssetStatus3D::StaleGeometry
                    } else {
                        NavMeshAssetStatus3D::Ready
                    };
                    if mesh_loaded
                        || self.status == NavMeshAssetStatus3D::StaleGeometry
                            && status == NavMeshAssetStatus3D::Ready
                    {
                        self.bump_revision();
                    }
                    self.status = status;
                    self.invalid = None;
                    self.diagnostic = None;
                    self.active_guid = Some(source.guid);
                    self.active_path = source.path;
                    self.clear_faults();
                    if binding.asset_guid.is_none() || binding.asset_guid.is_some_and(|guid| guid.is_zero()) {
                        // Asset identity backfill is load-time state. The path hint is updated on explicit save.
                        if let Some(mut surface) = world.get_mut::<NavMeshSurface3D>(entity) {
                            surface.asset_guid = Some(source.guid);
                        }
                    }
                }
                Ok(None) => self.unassign(),
                Err(error) => {
                    if self.loaded_mesh.take().is_some() {
                        self.bump_revision();
                    }
                    self.area_edit = None;
                    if self.invalid.is_none()
                        || !matches!(
                            error,
                            NavMeshAssetError::CorruptNavMesh(_) | NavMeshAssetError::UnsupportedVersion(_)
                        )
                        || self.invalid.as_ref() != Some(&error)
                    {
                        self.binary = None;
                        self.invalid = None;
                    }
                    self.baked_hash = None;
                    let (status, kind) = match error {
                        NavMeshAssetError::MissingAsset(_) => {
                            (NavMeshAssetStatus3D::MissingAsset, NavMeshWarnKind::MissingAsset)
                        }
                        NavMeshAssetError::CorruptNavMesh(_) => {
                            (NavMeshAssetStatus3D::CorruptNavMesh, NavMeshWarnKind::CorruptNavMesh)
                        }
                        NavMeshAssetError::UnsupportedVersion(_) => {
                            (NavMeshAssetStatus3D::UnsupportedVersion, NavMeshWarnKind::UnsupportedVersion)
                        }
                    };
                    self.status = status;
                    self.active_guid = binding.asset_guid;
                    self.active_path = binding.asset_path;
                    let message = error.to_string();
                    self.warn_once(
                        NavMeshWarnKey {
                            kind,
                            guid: self.active_guid,
                            path: self.active_path.clone(),
                        },
                        &message,
                    );
                    self.diagnostic = Some(message);
                }
            }
        } else {
            self.unassign();
        }
        self.finish_refresh(world, previous_revision, multiple, agent_type_id);
    }

    pub(super) fn finish_refresh(
        &mut self,
        world: &mut World,
        previous_revision: u64,
        multiple: bool,
        agent_type_id: u32,
    ) {
        if multiple {
            let message = if agent_type_id == DEFAULT_NAV_AGENT_TYPE_ID {
                "MultipleActiveSurfaces: using the first active navigation surface".to_owned()
            } else {
                format!(
                    "MultipleActiveSurfaces: using the first active navigation surface for agent type {agent_type_id}"
                )
            };
            self.warn_once(
                NavMeshWarnKey {
                    kind: NavMeshWarnKind::MultipleActiveSurfaces,
                    guid: None,
                    path: String::new(),
                },
                &message,
            );
        } else {
            self.warned_keys.retain(|key| key.kind != NavMeshWarnKind::MultipleActiveSurfaces);
        }
        let changed = self.links.refresh(world, self.loaded_mesh.as_ref(), self.active_surface);
        if changed && self.revision == previous_revision {
            self.bump_revision();
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.active_surface.is_none()
            && self.loaded_mesh.is_none()
            && self.status == NavMeshAssetStatus3D::Unassigned
            && self.diagnostic.is_none()
            && self.warned_keys.is_empty()
    }
}

pub(super) fn scan_lookup(lookup: Option<&NavMeshLookup3D>) -> Option<Result<NavMeshAssetIndex, NavMeshAssetError>> {
    let lookup = lookup?;
    Some(
        match lookup {
            NavMeshLookup3D::Project(root) => NavMeshAssetIndex::scan(root).map_err(|err| err.to_string()),
            NavMeshLookup3D::Mounted(vfs) => NavMeshAssetIndex::from_mounted_vfs(vfs).map_err(|err| err.to_string()),
        }
        .map_err(NavMeshAssetError::CorruptNavMesh),
    )
}

#[derive(Clone, Default)]
pub(crate) struct PublishedNavSlot3D {
    pub mesh: Option<Arc<NavMesh3D>>,
    pub edges: Arc<[NavLinkEdge3D]>,
    pub diagnostics: Arc<HashMap<Entity, NavMeshLinkDiagnostic3D>>,
    pub(in crate::navigation) surface: Option<SurfaceIdentity>,
    pub revision: u64,
    pub(in crate::navigation) obstacles: ObstacleSnapshot,
}

impl PublishedNavSlot3D {
    pub(super) fn from_slot(slot: &NavMeshSlot3D) -> Self {
        Self {
            mesh: slot.obstacles.effective_mesh(slot.loaded_mesh.as_ref()).cloned(),
            edges: slot.effective_edges(),
            diagnostics: slot.links.diagnostics.clone(),
            surface: slot.links.surface,
            revision: slot.revision,
            obstacles: slot.obstacles.snapshot.clone(),
        }
    }
}
