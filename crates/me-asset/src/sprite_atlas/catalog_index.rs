//! Read the published atlas index shared by native and Web caches.

use super::{AssetError, INDEX_MAGIC, PublishedCatalog, VERSION, invalid, is_hash};
use std::path::Path;

pub(super) fn load_published(path: &Path) -> Result<PublishedCatalog, AssetError> {
    #[cfg(feature = "ron-format")]
    {
        let bytes = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(PublishedCatalog::default()),
            Err(err) => return Err(err.into()),
        };
        let published: PublishedCatalog = ron::from_str(&bytes)?;
        if published.magic != INDEX_MAGIC || published.schema_version != VERSION
            || !published.atlases.windows(2).all(|pair| pair[0].guid < pair[1].guid)
            || published.atlases.iter().any(|record| !is_hash(&record.content_key) || record.generation.is_empty() || !record.generation.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        {
            return Err(invalid("invalid published catalog header or records"));
        }
        return Ok(published);
    }
    #[cfg(not(feature = "ron-format"))]
    {
        let _ = path;
        Ok(PublishedCatalog::default())
    }
}
