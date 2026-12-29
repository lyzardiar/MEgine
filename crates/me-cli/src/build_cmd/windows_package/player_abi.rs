use me_scene::format::SCENE_BIN_MAGIC;
use std::{fs, io::{self, Read, Seek, SeekFrom}, path::Path};

const ABI_SECTION: &[u8; 8] = b".meabi\0\0";

pub(super) fn check(path: &Path) -> Result<(), String> {
    if matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound) {
        return Err(format!("WindowsPlayerMissing: {}. Pass --player or place me-player.exe next to me-cli.", path.display()));
    }
    let invalid = |error| format!("WindowsPlayerInvalid: {}: {error}", path.display());
    let mut file = super::open(path).map_err(invalid)?;
    let abi = Image::read(&mut file, false).and_then(|image| image.scene_abi(&mut file)).map_err(|error| invalid(error.to_string()))?;
    match abi {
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

pub(super) fn imports(path: &Path, dll: bool, visit: impl FnMut(&[u8])) -> Result<u16, String> {
    let invalid = |error| format!("WindowsRuntimePeInvalid: {}: {error}", path.display());
    let mut file = super::open(path).map_err(invalid)?;
    let image = Image::read(&mut file, dll).map_err(|error| invalid(error.to_string()))?;
    image.imports(&mut file, visit).map_err(|error| invalid(error.to_string()))?;
    Ok(image.machine)
}

struct Image {
    machine: u16,
    length: u64,
    headers: u64,
    table_end: u64,
    import_table: (u64, u64),
    sections: Vec<[u8; 40]>,
}

impl Image {
    fn read(source: &mut (impl Read + Seek), dll: bool) -> io::Result<Self> {
        let invalid = || invalid("expected a Windows PE with a supported machine and matching image type");
        let length = source.seek(SeekFrom::End(0))?;
        let mut dos = [0; 64];
        read_at(source, 0, &mut dos)?;
        let pe = u64::from(u32_at(&dos, 60));
        if !dos.starts_with(b"MZ") || pe < 64 { return Err(invalid()); }
        let mut coff = [0; 24];
        read_at(source, pe, &mut coff)?;
        let machine = u16_at(&coff, 4);
        let (magic, minimum) = match machine {
            0x014c => (0x010b, 96),
            0x8664 | 0xaa64 => (0x020b, 112),
            _ => return Err(invalid()),
        };
        let count = usize::from(u16_at(&coff, 6));
        let optional_size = usize::from(u16_at(&coff, 20));
        let table_start = pe + 24 + optional_size as u64;
        let table_end = table_start + count as u64 * 40;
        let flags = if dll { 0x2002 } else { 0x0002 };
        if !coff.starts_with(b"PE\0\0") || !(1..=96).contains(&count) || optional_size < minimum || table_end > length
            || u16_at(&coff, 22) & 0x2002 != flags { return Err(invalid()); }
        let mut optional = [0; 112];
        source.read_exact(&mut optional[..minimum])?;
        if u16_at(&optional, 0) != magic || !dll && u32_at(&optional, 16) == 0 { return Err(invalid()); }
        let headers = u64::from(u32_at(&optional, 60)).min(length);
        let import_table = if u32_at(&optional, minimum - 4) >= 2 {
            if optional_size < minimum + 16 { return Err(invalid()); }
            let mut directory = [0; 8];
            read_at(source, pe + 24 + minimum as u64 + 8, &mut directory)?;
            (u64::from(u32_at(&directory, 0)), u64::from(u32_at(&directory, 4)))
        } else { (0, 0) };
        source.seek(SeekFrom::Start(table_start))?;
        let mut sections = vec![[0; 40]; count];
        for section in &mut sections { source.read_exact(section)?; }
        Ok(Self { machine, length, headers, table_end, import_table, sections })
    }

    fn scene_abi(&self, source: &mut (impl Read + Seek)) -> io::Result<Option<[u8; 8]>> {
        let mut abi_offset = None;
        for section in self.sections.iter().filter(|section| section.starts_with(ABI_SECTION)) {
            let size = u64::from(u32_at(section, 16));
            let offset = u64::from(u32_at(section, 20));
            if u32_at(section, 8) < 8 || size < 8 || offset < self.table_end || offset + size > self.length
                || abi_offset.replace(offset).is_some() { return Err(invalid("invalid scene ABI section")); }
        }
        let Some(offset) = abi_offset else { return Ok(None); };
        let mut abi = [0; 8];
        read_at(source, offset, &mut abi)?;
        Ok(Some(abi))
    }

    fn imports(&self, source: &mut (impl Read + Seek), mut visit: impl FnMut(&[u8])) -> io::Result<()> {
        let (rva, size) = self.import_table;
        if (rva, size) == (0, 0) { return Ok(()); }
        let bad_table = || invalid("invalid static PE import table");
        if rva == 0 || size < 20 { return Err(bad_table()); }
        // A bounded descriptor scan reads the import table only, even for large Players.
        for index in 0..(size / 20).min(4096) {
            let mut entry = [0; 20];
            let (offset, available) = self.location(rva + index * 20).ok_or_else(bad_table)?;
            if available < 20 { return Err(bad_table()); }
            read_at(source, offset, &mut entry)?;
            if entry == [0; 20] { return Ok(()); }
            let name_rva = u64::from(u32_at(&entry, 12));
            let (offset, available) = self.location(name_rva).filter(|_| name_rva != 0).ok_or_else(bad_table)?;
            let mut name = [0; 256];
            let name = &mut name[..available.min(256) as usize];
            read_at(source, offset, name)?;
            let end = name.iter().position(|byte| *byte == 0).filter(|end| *end > 0).ok_or_else(bad_table)?;
            visit(&name[..end]);
        }
        Err(bad_table())
    }

    fn location(&self, rva: u64) -> Option<(u64, u64)> {
        if rva < self.headers { return Some((rva, self.headers - rva)); }
        let mut found = None;
        for section in &self.sections {
            let start = u64::from(u32_at(section, 12));
            let raw = u64::from(u32_at(section, 16));
            let Some(delta) = rva.checked_sub(start).filter(|delta| *delta < raw) else { continue; };
            let offset = u64::from(u32_at(section, 20));
            if offset < self.table_end || offset + raw > self.length || found.replace((offset + delta, raw - delta)).is_some() { return None; }
        }
        found
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn read_at(source: &mut (impl Read + Seek), offset: u64, bytes: &mut [u8]) -> io::Result<()> {
    source.seek(SeekFrom::Start(offset))?;
    source.read_exact(bytes)
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().expect("two-byte PE field"))
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("four-byte PE field"))
}
