//! Resolve only mounted material sources; never fall back to a host filesystem.
use std::sync::Arc;
use me_asset::mesh_texture::Index;
use me_ecs::World;
use me_platform::Vfs;
use me_render::SceneRenderer;
use me_scene::mesh_textures::runtime::{Bindings, has_references, refresh_extracted_mesh_textures};

pub(super) struct MountedMeshTextures {
    vfs: Arc<Vfs>,
    paths: Vec<String>,
    index: Option<Index>,
    bindings: Bindings,
    #[cfg(feature = "surface-shader")]
    surface_shaders: me_scene::mesh_surface_shader::MountedBindings,
}

fn is_texture_file(path: &str) -> bool {
    let source = path.strip_suffix(".meta").unwrap_or(path);
    crate::material_budget::is_material_image(source)
}

impl MountedMeshTextures {
    pub fn new(vfs: Arc<Vfs>, paths: &[String]) -> Self {
        #[cfg(feature = "surface-shader")]
        let surface_shaders = me_scene::mesh_surface_shader::MountedBindings::new(Arc::clone(&vfs), paths);
        Self { vfs, paths: paths.iter().filter(|path| is_texture_file(path)).cloned().collect(),
            index: None, bindings: Bindings::default(), #[cfg(feature = "surface-shader")] surface_shaders }
    }

    pub fn mounted_file(&mut self, path: &str) {
        #[cfg(feature = "surface-shader")]
        self.surface_shaders.mounted_file(path);
        if !is_texture_file(path) { return; }
        if !self.paths.iter().any(|item| item == path) { self.paths.push(path.to_owned()); }
        // Even an already mounted optional file can be replaced by the host.
        // Invalidate both snapshots, otherwise a newly duplicated GUID can be missed.
        self.index = None;
        self.bindings = Bindings::default();
    }

    fn ensure_index(&mut self, world: &World) -> Result<bool, String> {
        if !has_references(world) { return Ok(false); }
        if self.index.is_none() { self.index = Some(Index::from_vfs(&self.vfs, &self.paths)?); }
        Ok(true)
    }

    pub fn sync(&mut self, world: &mut World, renderer: &mut SceneRenderer) -> Result<(), String> {
        #[cfg(feature = "surface-shader")]
        self.surface_shaders.sync(world);
        if self.ensure_index(world)? {
            self.bindings.sync_index(world, renderer, self.index.as_ref().unwrap())?;
        } else if world.component_id::<me_render::DecalProjector>().is_some() {
            self.bindings.apply(world);
        } else { return Ok(()); }
        // The frame may already have been extracted when a script spawned a Prefab.
        refresh_extracted_mesh_textures(world);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_platform::MemoryMount;
    use me_render::MeshRenderer;
    use me_scene::{MeshTextureRef, MeshTextureRefs};

    #[test]
    fn mounted_index_is_lazy_and_rechecks_new_duplicate_sidecars() {
        let mount = Arc::new(MemoryMount::new());
        let mut vfs = Vfs::new();
        vfs.mount(0, mount.clone());
        let mut assets = MountedMeshTextures::new(Arc::new(vfs), &[]);
        let mut world = World::new();
        world.spawn(MeshRenderer::default());
        assert!(!assets.ensure_index(&world).unwrap());
        assert!(assets.index.is_none());

        let guid = "12345678-1234-1234-1234-123456789abc";
        mount.insert("assets/a.png", vec![1]).unwrap();
        mount.insert("assets/a.png.meta", format!("guid: {guid}").into_bytes()).unwrap();
        assets.mounted_file("assets/a.png");
        assets.mounted_file("assets/a.png.meta");
        let id = guid.parse().unwrap();
        world.spawn((MeshRenderer::default(), MeshTextureRefs {
            base: Some(MeshTextureRef { guid: Some(id), path: "assets/old.png".into() }), ..Default::default()
        }));
        assert!(assets.ensure_index(&world).unwrap());
        assert_eq!(assets.index.as_ref().unwrap().resolve(Some(id), "assets/old.png").unwrap().path, "assets/a.png");
        assert!(assets.index.as_ref().unwrap().resolve(Some("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa".parse().unwrap()), "assets/a.png")
            .unwrap_err().contains("Missing mesh texture GUID"));

        mount.insert("assets/b.png.meta", format!("guid: {guid}").into_bytes()).unwrap();
        assets.mounted_file("assets/b.png.meta");
        assert!(assets.index.is_none());
        assert!(assets.ensure_index(&world).unwrap());
        assert!(assets.index.as_ref().unwrap().resolve(Some(id), "assets/a.png").unwrap_err().contains("Duplicate mesh texture GUID"));
        assets.mounted_file("assets/readme.txt");
        assert!(assets.index.is_some());
    }
}
