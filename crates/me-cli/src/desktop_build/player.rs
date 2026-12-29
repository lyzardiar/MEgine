use crate::{export::ExportTarget, package_output::hash_payload_file};
use std::{fs::{self, File}, io::{self, Read, Seek, SeekFrom}, path::{Path, PathBuf}};

pub(super) const NAME: &str = "me-player";

pub(super) struct Player {
    source: File,
    path: PathBuf,
    permissions: fs::Permissions,
    target: ExportTarget,
}

impl Player {
    pub(super) fn open(path: Option<PathBuf>, target: ExportTarget) -> Result<Self, String> {
        let path = match path {
            Some(path) => path,
            None => std::env::current_exe().map_err(|error| error.to_string())?.with_file_name(NAME),
        };
        let at_source = |error| format!("{}: {error}", path.display());
        let mut source = me_project::open_plain_file(&path, false, false).map_err(at_source)?;
        let metadata = source.metadata().map_err(at_source)?;
        let permissions = metadata.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if permissions.mode() & 0o111 == 0 { return Err(format!("{}: Player must have executable permission", path.display())); }
        }
        check(&mut source, target, std::env::consts::ARCH).map_err(at_source)?;
        Ok(Self { source, path, permissions, target })
    }

    pub(super) fn stage(mut self, output: &Path) -> Result<String, String> {
        let at_output = |error| format!("{}: {error}", output.display());
        self.source.rewind().map_err(|error| format!("{}: {error}", self.path.display()))?;
        let mut destination = fs::File::options().read(true).write(true).create_new(true).open(output).map_err(at_output)?;
        io::copy(&mut self.source, &mut destination).map_err(at_output)?;
        check(&mut destination, self.target, std::env::consts::ARCH).map_err(at_output)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            destination.set_permissions(fs::Permissions::from_mode(self.permissions.mode() & 0o777)).map_err(at_output)?;
        }
        #[cfg(not(unix))]
        destination.set_permissions(self.permissions).map_err(at_output)?;
        drop(destination);
        hash_payload_file(output)
    }
}

fn check(source: &mut (impl Read + Seek), target: ExportTarget, arch: &str) -> io::Result<()> {
    let length = source.seek(SeekFrom::End(0))?;
    source.rewind()?;
    let executable = match (target, arch) {
        (ExportTarget::Linux, "x86_64") => elf(source, 62)?,
        (ExportTarget::Linux, "aarch64") => elf(source, 183)?,
        (ExportTarget::MacOs, "x86_64") => macho(source, length, 0x01000007)?,
        (ExportTarget::MacOs, "aarch64") => macho(source, length, 0x0100000c)?,
        _ => false,
    };
    if executable { Ok(()) } else { Err(io::Error::new(io::ErrorKind::InvalidData, format!("expected a {} Player executable for {arch}", target.name()))) }
}

fn elf(source: &mut impl Read, machine: u16) -> io::Result<bool> {
    let mut header = [0; 64];
    source.read_exact(&mut header)?;
    Ok(header.starts_with(b"\x7fELF\x02\x01\x01") && matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        && u16::from_le_bytes([header[18], header[19]]) == machine && header[24..32].iter().any(|byte| *byte != 0))
}

fn macho(source: &mut (impl Read + Seek), length: u64, cpu: u32) -> io::Result<bool> {
    let mut magic = [0; 4];
    source.read_exact(&mut magic)?;
    if magic == [0xcf, 0xfa, 0xed, 0xfe] { return macho_slice(source, cpu); }
    let wide = match magic {
        [0xca, 0xfe, 0xba, 0xbe] => false,
        [0xca, 0xfe, 0xba, 0xbf] => true,
        _ => return Ok(false),
    };
    let mut count = [0; 4];
    source.read_exact(&mut count)?;
    let count = u64::from(u32::from_be_bytes(count));
    let stride = if wide { 32 } else { 20 };
    let table_end = 8 + count * stride;
    if table_end > length { return Ok(false); }
    let mut entry = [0; 32];
    for _ in 0..count {
        source.read_exact(&mut entry[..stride as usize])?;
        if u32::from_be_bytes(entry[..4].try_into().unwrap()) != cpu { continue; }
        let (offset, size) = if wide {
            (u64::from_be_bytes(entry[8..16].try_into().unwrap()), u64::from_be_bytes(entry[16..24].try_into().unwrap()))
        } else {
            (u64::from(u32::from_be_bytes(entry[8..12].try_into().unwrap())), u64::from(u32::from_be_bytes(entry[12..16].try_into().unwrap())))
        };
        if offset < table_end || size < 32 || offset.checked_add(size).is_none_or(|end| end > length) { return Ok(false); }
        source.seek(SeekFrom::Start(offset))?;
        source.read_exact(&mut magic)?;
        return if magic == [0xcf, 0xfa, 0xed, 0xfe] { macho_slice(source, cpu) } else { Ok(false) };
    }
    Ok(false)
}

fn macho_slice(source: &mut impl Read, cpu: u32) -> io::Result<bool> {
    let mut header = [0; 28];
    source.read_exact(&mut header)?;
    Ok(u32::from_le_bytes(header[..4].try_into().unwrap()) == cpu && u32::from_le_bytes(header[8..12].try_into().unwrap()) == 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn validates_elf_executable_class_machine_and_entry() {
        let mut bytes = [0; 64];
        bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        bytes[16] = 3;
        bytes[18] = 62;
        bytes[24] = 1;
        assert!(check(&mut Cursor::new(bytes), ExportTarget::Linux, "x86_64").is_ok());
        assert!(check(&mut Cursor::new(bytes), ExportTarget::Linux, "aarch64").is_err());
        assert!(check(&mut Cursor::new(bytes), ExportTarget::MacOs, "x86_64").is_err());
        bytes[24] = 0;
        assert!(check(&mut Cursor::new(bytes), ExportTarget::Linux, "x86_64").is_err());
    }

    #[test]
    fn validates_thin_and_universal_macos_player_slices() {
        let mut thin = [0; 32];
        thin[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
        thin[4..8].copy_from_slice(&0x0100000cu32.to_le_bytes());
        thin[12] = 2;
        assert!(check(&mut Cursor::new(thin), ExportTarget::MacOs, "aarch64").is_ok());
        assert!(check(&mut Cursor::new(thin), ExportTarget::MacOs, "x86_64").is_err());

        let mut fat = [0; 64];
        fat[..8].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 1]);
        fat[8..12].copy_from_slice(&0x0100000cu32.to_be_bytes());
        fat[16..20].copy_from_slice(&32u32.to_be_bytes());
        fat[20..24].copy_from_slice(&32u32.to_be_bytes());
        fat[32..].copy_from_slice(&thin);
        assert!(check(&mut Cursor::new(fat), ExportTarget::MacOs, "aarch64").is_ok());
        fat[23] = 33;
        assert!(check(&mut Cursor::new(fat), ExportTarget::MacOs, "aarch64").is_err());
    }
}
