//! Discover published builds and authorize a Windows editor package with a pinned signer.
//! The catalogue is untrusted. Only a verified manifest can produce an installation plan.

mod catalog;
pub mod dlc;
pub mod dlc_download;
#[cfg(test)]
mod dlc_tests;
mod manifest;
mod proxy;
mod signature;
mod transport;
#[cfg(test)]
mod tests;

pub use catalog::{Release, discover, resolve};
pub use manifest::verify;
use sha2::{Digest, Sha256};
use std::{fs::File, io::{Read, Seek}, sync::atomic::{AtomicBool, Ordering}};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("download cancelled")]
    Cancelled,
    #[error("release service: {0}")]
    Network(&'static str),
    #[error("invalid release: {0}")]
    Invalid(&'static str),
    #[error("release file: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Plan {
    tag: String,
    version: String,
    build_id: String,
    file: String,
    bytes: u64,
    sha256: String,
}

impl Plan {
    pub fn tag(&self) -> &str { &self.tag }
    pub fn version(&self) -> &str { &self.version }
    pub fn build_id(&self) -> &str { &self.build_id }
    pub fn bytes(&self) -> u64 { self.bytes }
    pub fn sha256(&self) -> &str { &self.sha256 }
    pub fn filename(&self) -> &str { &self.file }

    /// The caller supplies a new, exclusively held file. Return the same handle at offset zero.
    pub fn download(&self, mut file: File, cancel: &AtomicBool, mut progress: impl FnMut(u64)) -> Result<File> {
        active(cancel)?;
        if file.metadata()?.len() != 0 || file.stream_position()? != 0 {
            return Err(Error::Invalid("download destination must be empty"));
        }
        let size = transport::asset(&self.tag, &self.file, self.bytes, &mut file, cancel, &mut progress)?;
        if size != self.bytes { return Err(Error::Invalid("download size mismatch")); }
        self.check_archive(&mut file, cancel)?;
        Ok(file)
    }

    fn check_archive(&self, file: &mut (impl Read + Seek), cancel: &AtomicBool) -> Result<()> {
        file.rewind()?;
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0;
        loop {
            active(cancel)?;
            let count = file.read(&mut buffer)?;
            if count == 0 { break; }
            total += count as u64;
            if total > self.bytes { return Err(Error::Invalid("archive exceeds signed size")); }
            digest.update(&buffer[..count]);
        }
        if total != self.bytes || format!("{:x}", digest.finalize()) != self.sha256 {
            return Err(Error::Invalid("editor package does not match signed digest"));
        }
        file.rewind()?;
        Ok(())
    }
}

fn active(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) { Err(Error::Cancelled) } else { Ok(()) }
}
