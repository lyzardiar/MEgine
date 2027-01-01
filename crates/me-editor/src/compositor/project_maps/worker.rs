//! Single scene-map worker. An interactive renderer keeps at most one request
//! in flight, including when the asset index changes while a read is pending.
use super::Wake;
use me_render::textures::prepare_texture_mips_rgba;
use me_scene::{MaterialMap, MeshTextureRef};
use std::{path::{Path, PathBuf}, sync::mpsc};

pub(super) type Digest = [u8; 32];
pub(super) type Decoded = Result<(Digest, Option<Vec<u8>>), String>;

pub(super) fn decode(project: &Path, key: &MeshTextureRef, path: &str, previous: Option<Digest>, map: MaterialMap, size: u32) -> Decoded {
    let source = me_asset::mesh_texture::read_selected(project, key.guid, path)?;
    let digest = source.material_digest();
    // The existing GPU layer is keyed by digest and texture role. No need to
    // decompress an unchanged source (or a GUID that just moved).
    let mips = if Some(digest) == previous { None } else {
        let srgb = map == MaterialMap::Base;
        let is_normal = map == MaterialMap::Normal;
        let pixels = source.decode_material_pixels(srgb)?;
        Some(prepare_texture_mips_rgba(pixels.width(), pixels.height(), pixels.as_raw(), size, srgb, is_normal))
    };
    Ok((digest, mips))
}

struct Request {
    root: PathBuf,
    key: MeshTextureRef,
    path: String,
    previous: Option<Digest>,
    map: MaterialMap,
    size: u32,
    reply: mpsc::SyncSender<Decoded>,
    wake: Option<Wake>,
}

#[derive(Default)]
pub(super) struct Worker {
    send: Option<mpsc::SyncSender<Request>>,
}

impl Worker {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn submit(&mut self, root: &Path, key: &MeshTextureRef, path: &str,
        previous: Option<Digest>, map: MaterialMap, size: u32, wake: Option<Wake>) -> Result<mpsc::Receiver<Decoded>, String> {
        if self.send.is_none() {
            let (tx, rx) = mpsc::sync_channel::<Request>(1);
            std::thread::Builder::new().name("Material map decode".into()).spawn(move || {
                while let Ok(job) = rx.recv() {
                    let decoded = std::panic::catch_unwind(|| decode(&job.root, &job.key, &job.path, job.previous, job.map, job.size))
                        .unwrap_or_else(|_| Err("Texture decoder stopped".into()));
                    if job.reply.send(decoded).is_ok() && let Some(wake) = job.wake { wake(); }
                }
            }).map_err(|e| e.to_string())?;
            self.send = Some(tx);
        }
        let (reply, result) = mpsc::sync_channel(1);
        let job = Request { root: root.to_owned(), key: key.clone(), path: path.to_owned(), previous, map, size, reply, wake };
        if self.send.as_ref().unwrap().try_send(job).is_err() {
            self.send = None;
            return Err("Texture worker unavailable".into());
        }
        Ok(result)
    }
}
