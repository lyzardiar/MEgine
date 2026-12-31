use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioSourceKind { Wav, Ogg, Mp3, Flac, Aac }

impl AudioSourceKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        [("wav", Self::Wav), ("ogg", Self::Ogg), ("mp3", Self::Mp3), ("flac", Self::Flac), ("aac", Self::Aac)]
            .into_iter().find_map(|(name, kind)| extension.eq_ignore_ascii_case(name).then_some(kind))
    }

    /// Checks the initial bytes without decoding the source. Tagged streams are checked again during import.
    pub fn matches_header(self, prefix: &[u8]) -> bool {
        self.matches_stream_header(prefix) || matches!(self, Self::Mp3 | Self::Aac) && prefix.starts_with(b"ID3")
    }

    pub(super) fn matches_stream_header(self, prefix: &[u8]) -> bool {
        match self {
            Self::Wav => prefix.starts_with(b"RIFF") && prefix.get(8..12) == Some(b"WAVE"),
            Self::Ogg => prefix.starts_with(b"OggS"),
            Self::Mp3 => matches!(prefix, [0xff, flags, rates, _, ..]
                if flags & 0xe6 == 0xe2 && flags & 0x18 != 0x08 && rates & 0xf0 != 0xf0 && rates & 0x0c != 0x0c),
            Self::Flac => prefix.starts_with(b"fLaC"),
            Self::Aac => matches!(prefix, [0xff, flags, _, _, ..] if flags & 0xf6 == 0xf0),
        }
    }
}
