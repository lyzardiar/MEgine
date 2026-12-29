use me_scene::format::SCENE_BIN_MAGIC;
use std::{fs, io::{self, Read, Seek, SeekFrom}, path::Path};

const ABI_SECTION: &[u8; 8] = b".meabi\0\0";

pub(super) fn check(path: &Path) -> Result<(), String> {
    if matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound) {
        return Err(format!("WindowsPlayerMissing: {}. Pass --player or place me-player.exe next to me-cli.", path.display()));
    }
    let invalid = |error| format!("WindowsPlayerInvalid: {}: {error}", path.display());
    let mut file = super::open(path).map_err(invalid)?;
    match scene_abi(&mut file).map_err(|error| invalid(error.to_string()))? {
        Some(abi) if &abi == SCENE_BIN_MAGIC => Ok(()),
        actual => {
            let (code, actual) = match actual.as_ref() {
                Some(abi) => ("WindowsPlayerSceneAbiMismatch", format!("declares {:?}", String::from_utf8_lossy(abi))),
                None => ("WindowsPlayerSceneAbiMissing", "has no scene ABI section".into()),
            };
            Err(format!("{code}: {} {actual}. Use a matching Windows Player for {}.", path.display(), String::from_utf8_lossy(SCENE_BIN_MAGIC)))
        }
    }
}

fn scene_abi(source: &mut (impl Read + Seek)) -> io::Result<Option<[u8; 8]>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "expected a Windows PE executable with a valid scene ABI section");
    let length = source.seek(SeekFrom::End(0))?;
    source.rewind()?;
    let mut dos = [0; 64];
    source.read_exact(&mut dos)?;
    let pe = u64::from(u32_at(&dos, 60));
    if !dos.starts_with(b"MZ") || pe < 64 { return Err(invalid()); }
    source.seek(SeekFrom::Start(pe))?;
    let mut coff = [0; 24];
    source.read_exact(&mut coff)?;
    let sections = u64::from(u16_at(&coff, 6));
    let optional_size = u64::from(u16_at(&coff, 20));
    let (magic, minimum) = match u16_at(&coff, 4) {
        0x014c => (0x010b, 96),
        0x8664 | 0xaa64 => (0x020b, 112),
        _ => return Err(invalid()),
    };
    let table_start = pe + 24 + optional_size;
    let table_end = table_start + sections * 40;
    if !coff.starts_with(b"PE\0\0") || !(1..=96).contains(&sections) || optional_size < minimum || table_end > length
        || u16_at(&coff, 22) & 0x2002 != 0x0002 { return Err(invalid()); }
    let mut optional = [0; 20];
    source.read_exact(&mut optional)?;
    if u16_at(&optional, 0) != magic || u32_at(&optional, 16) == 0 { return Err(invalid()); }
    source.seek(SeekFrom::Start(table_start))?;
    let mut section = [0; 40];
    let mut abi_offset = None;
    for _ in 0..sections {
        source.read_exact(&mut section)?;
        if !section.starts_with(ABI_SECTION) { continue; }
        let size = u64::from(u32_at(&section, 16));
        let offset = u64::from(u32_at(&section, 20));
        if u32_at(&section, 8) < 8 || size < 8 || offset < table_end || offset + size > length
            || abi_offset.replace(offset).is_some() { return Err(invalid()); }
    }
    let Some(offset) = abi_offset else { return Ok(None); };
    let mut abi = [0; 8];
    source.seek(SeekFrom::Start(offset))?;
    source.read_exact(&mut abi)?;
    Ok(Some(abi))
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().expect("two-byte PE field"))
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("four-byte PE field"))
}
