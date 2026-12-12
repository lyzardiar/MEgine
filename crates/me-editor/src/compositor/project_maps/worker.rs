//! Single scene-map worker. An interactive renderer keeps at most one request
//! in flight, including when the asset index changes while a read is pending.
use me_scene::MeshTextureRef;
use std::{path::{Path, PathBuf}, sync::mpsc};

pub(super) type Digest = [u8; 32];
pub(super) type Decoded = Result<(Digest, Option<image::RgbaImage>), String>;

pub(super) fn decode(project: &Path, key: &MeshTextureRef, path: &str, previous: Option<Digest>) -> Decoded {
    let source = me_asset::mesh_texture::read_selected(project, key.guid, path)?;
    // The existing GPU layer is keyed by digest and texture role. No need to
    // decompress an unchanged source (or a GUID that just moved).
    let pixels = if Some(source.digest) == previous { None } else { Some(source.decode()?) };
    Ok((source.digest, pixels))
}

struct Request {
    root: PathBuf,
    key: MeshTextureRef,
    path: String,
    previous: Option<Digest>,
    reply: mpsc::SyncSender<Decoded>,
}

#[derive(Default)]
pub(super) struct Worker {
    send: Option<mpsc::SyncSender<Request>>,
}

impl Worker {
    pub(super) fn submit(&mut self, root: &Path, key: &MeshTextureRef, path: &str,
        previous: Option<Digest>) -> Result<mpsc::Receiver<Decoded>, String> {
        if self.send.is_none() {
            let (tx, rx) = mpsc::sync_channel::<Request>(1);
            std::thread::Builder::new().name("Material map decode".into()).spawn(move || {
                while let Ok(job) = rx.recv() {
                    let decoded = std::panic::catch_unwind(|| decode(&job.root, &job.key, &job.path, job.previous))
                        .unwrap_or_else(|_| Err("Texture decoder stopped".into()));
                    let _ = job.reply.send(decoded);
                }
            }).map_err(|e| e.to_string())?;
            self.send = Some(tx);
        }
        let (reply, result) = mpsc::sync_channel(1);
        let job = Request { root: root.to_owned(), key: key.clone(), path: path.to_owned(), previous, reply };
        if self.send.as_ref().unwrap().try_send(job).is_err() {
            self.send = None;
            return Err("Texture worker unavailable".into());
        }
        Ok(result)
    }
}
