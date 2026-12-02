use super::{AndroidAssetEntry, AndroidBuildError, AndroidNativeLibInfo, PAGE_SIZE, Result};
use std::{collections::BTreeMap, fs::File, io::{self, Read, Seek, SeekFrom}, path::Path};

const ASSET_ROOT: &str = "assets/mengine/";
const NEEDED_FILES: [&str; 3] = ["AndroidManifest.xml", "classes.dex", "resources.arsc"];

pub(super) fn verify(apk: &Path, libraries: &[AndroidNativeLibInfo], assets: &[AndroidAssetEntry]) -> Result<()> {
    File::open(apk).and_then(|mut file| audit(&mut file, libraries, assets)).map_err(|error| AndroidBuildError::new(
        5, "ApkContentsInvalid", format!("{}: {error}", apk.display()),
        "Check the Gradle APK inventory, uncompressed native libraries and androidResources.noCompress extensions."))
}

fn audit(file: &mut (impl Read + Seek), libraries: &[AndroidNativeLibInfo], assets: &[AndroidAssetEntry]) -> io::Result<()> {
    let (start, end, count) = central_directory(file)?;
    let mut native: BTreeMap<_, _> = libraries.iter().map(|entry| (entry.apk_entry.as_str(), entry)).collect();
    let mut payload: BTreeMap<_, _> = assets.iter().map(|entry| (entry.vfs_path.as_str(), entry)).collect();
    let mut required = NEEDED_FILES.to_vec();
    file.seek(SeekFrom::Start(start))?;
    for _ in 0..count {
        let mut header = [0; 46];
        file.read_exact(&mut header)?;
        if &header[..4] != b"PK\x01\x02" { return Err(invalid("invalid ZIP directory record")); }
        let flags = short(&header, 8);
        let method = short(&header, 10);
        let packed = u64::from(word(&header, 20));
        let bytes = u64::from(word(&header, 24));
        let name_len = usize::from(short(&header, 28));
        let skip = i64::from(short(&header, 30)) + i64::from(short(&header, 32));
        let offset = u64::from(word(&header, 42));
        if flags & 1 != 0 || short(&header, 34) != 0 {
            return Err(invalid("encrypted or split ZIP entry"));
        }
        let mut name = vec![0; name_len];
        file.read_exact(&mut name)?;
        let next = file.seek(SeekFrom::Current(skip))?;
        if next > end { return Err(invalid("ZIP directory entry extends beyond central directory")); }
        let name = std::str::from_utf8(&name).map_err(|_| invalid("non-UTF-8 APK entry name"))?;
        if let Some(index) = NEEDED_FILES.iter().position(|item| *item == name) {
            if !required.contains(&NEEDED_FILES[index]) { return Err(invalid(format!("duplicate {name}"))); }
            required.retain(|item| *item != name);
        }
        if name.ends_with('/') { continue; }
        if is_uncompressed_asset(name) && method != 0 { return Err(invalid(format!("{name} must use ZIP STORED"))); }
        let (digest, is_native) = if name.starts_with("lib/") {
            let info = native.remove(name).ok_or_else(|| invalid(format!("unexpected native entry {name}")))?;
            if method != 0 || bytes != info.bytes { return Err(invalid(format!("invalid native ZIP entry {name}"))); }
            (Some(info.blake3.as_str()), true)
        } else if let Some(path) = name.strip_prefix(ASSET_ROOT) {
            let info = payload.remove(path).ok_or_else(|| invalid(format!("unexpected payload entry {name}")))?;
            if bytes != info.bytes { return Err(invalid(format!("payload size mismatch for {name}"))); }
            (Some(info.blake3.as_str()), false)
        } else if name.starts_with("assets/") {
            return Err(invalid(format!("asset is outside {ASSET_ROOT}: {name}")));
        } else {
            (None, false)
        };
        if let Some(digest) = digest {
            let data = local_data(file, offset, name, flags, method)?;
            if data.checked_add(packed).is_none_or(|limit| limit > start) {
                return Err(invalid(format!("{name} data extends into ZIP directory")));
            }
            if is_native && data % PAGE_SIZE != 0 { return Err(invalid(format!("{name} ZIP data offset {data:#x} is not 16 KB aligned"))); }
            if method == 0 {
                file.seek(SeekFrom::Start(data))?;
                let mut hash = blake3::Hasher::new();
                hash.update_reader((&mut *file).take(packed))?;
                if packed != bytes || hash.finalize().to_hex().as_str() != digest {
                    return Err(invalid(format!("{name} differs from the verified staged file")));
                }
            }
            file.seek(SeekFrom::Start(next))?;
        }
    }
    if file.stream_position()? != end { return Err(invalid("ZIP directory count and length disagree")); }
    if let Some(missing) = required.first().copied().or_else(|| native.keys().next().copied()).or_else(|| payload.keys().next().copied()) {
        return Err(invalid(format!("missing APK entry {missing}")));
    }
    Ok(())
}

fn is_uncompressed_asset(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        ["mcook", "bin", "ogg", "wav", "ttf", "otf", "ttc", "otc"].iter().any(|item| ext.eq_ignore_ascii_case(item))
    })
}

fn central_directory(file: &mut (impl Read + Seek)) -> io::Result<(u64, u64, u16)> {
    let size = file.seek(SeekFrom::End(0))?;
    let length = size.min(22 + 65535);
    let start = size - length;
    file.seek(SeekFrom::Start(start))?;
    let mut tail = vec![0; length as usize];
    file.read_exact(&mut tail)?;
    if tail.len() < 22 { return Err(invalid("APK is too short to be a ZIP")); }
    let eocd = (0..=tail.len() - 22).rev().find(|&position| {
        &tail[position..position + 4] == b"PK\x05\x06" && 22 + usize::from(short(&tail[position..], 20)) == tail.len() - position
    }).ok_or_else(|| invalid("APK has no ZIP end record"))?;
    let record = &tail[eocd..];
    let count = short(record, 10);
    let length = u64::from(word(record, 12));
    let offset = u64::from(word(record, 16));
    if word(record, 4) != 0 || count != short(record, 8) || count == u16::MAX || offset + length != start + eocd as u64 {
        return Err(invalid("invalid/split ZIP directory or unsupported ZIP64 APK"));
    }
    Ok((offset, offset + length, count))
}

fn local_data(file: &mut (impl Read + Seek), offset: u64, name: &str, flags: u16, method: u16) -> io::Result<u64> {
    file.seek(SeekFrom::Start(offset))?;
    let mut header = [0; 30];
    file.read_exact(&mut header)?;
    if &header[..4] != b"PK\x03\x04" || short(&header, 6) != flags || short(&header, 8) != method || usize::from(short(&header, 26)) != name.len() {
        return Err(invalid(format!("local ZIP header differs for {name}")));
    }
    let mut raw = vec![0; name.len()];
    file.read_exact(&mut raw)?;
    if raw != name.as_bytes() { return Err(invalid(format!("local ZIP filename differs for {name}"))); }
    Ok(offset + 30 + name.len() as u64 + u64::from(short(&header, 28)))
}

fn short(data: &[u8], offset: usize) -> u16 { u16::from_le_bytes(data[offset..offset + 2].try_into().unwrap()) }
fn word(data: &[u8], offset: usize) -> u32 { u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) }
fn invalid(message: impl Into<String>) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message.into()) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn apk_audit_rejects_compression_missing_files_native_misalignment_and_changed_bytes() {
        let native = "lib/arm64-v8a/libme_android_player.so";
        let asset = "assets/mengine/Library/Cache/mip.mcook";
        let entries = NEEDED_FILES.map(|name| (name, 0, 0, b"x".as_slice()));
        let digest = blake3::hash(b"x").to_hex().to_string();
        let libraries = [AndroidNativeLibInfo { abi: "arm64-v8a".into(), apk_entry: native.into(), bytes: 1, blake3: digest.clone(), min_pt_load_align: PAGE_SIZE }];
        let assets = [AndroidAssetEntry { vfs_path: "Library/Cache/mip.mcook".into(), bytes: 1, blake3: digest }];
        let package = |method, pad, value: &[u8]| {
            let mut fixture = entries.to_vec();
            let offset = fixture.iter().map(|(name, _, _, data)| 30 + name.len() + data.len()).sum::<usize>();
            let extra = if pad { PAGE_SIZE as usize - offset - 30 - native.len() } else { 0 };
            fixture.extend([(native, 0, extra as u16, value), (asset, method, 0, b"x")]);
            audit(&mut Cursor::new(archive(&fixture)), &libraries, &assets)
        };
        package(0, true, b"x").unwrap();
        assert!(package(8, true, b"x").unwrap_err().to_string().contains("must use ZIP STORED"));
        assert!(package(0, false, b"x").unwrap_err().to_string().contains("16 KB aligned"));
        assert!(package(0, true, b"y").unwrap_err().to_string().contains("differs from the verified staged file"));
        assert!(audit(&mut Cursor::new(archive(&entries)), &libraries, &assets).unwrap_err().to_string().contains("missing APK entry"));
    }

    fn archive(entries: &[(&str, u16, u16, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        let mut directory = Vec::new();
        for &(name, method, extra, data) in entries {
            let length = (data.len() as u32).to_le_bytes();
            let name_len = (name.len() as u16).to_le_bytes();
            let mut record = [0; 46];
            record[..4].copy_from_slice(b"PK\x01\x02");
            record[10..12].copy_from_slice(&method.to_le_bytes());
            record[20..24].copy_from_slice(&length);
            record[24..28].copy_from_slice(&length);
            record[28..30].copy_from_slice(&name_len);
            record[42..46].copy_from_slice(&(archive.len() as u32).to_le_bytes());
            directory.extend(record);
            directory.extend(name.as_bytes());
            let mut header = [0; 30];
            header[..4].copy_from_slice(b"PK\x03\x04");
            header[8..10].copy_from_slice(&method.to_le_bytes());
            header[18..22].copy_from_slice(&length);
            header[22..26].copy_from_slice(&length);
            header[26..28].copy_from_slice(&name_len);
            header[28..30].copy_from_slice(&extra.to_le_bytes());
            archive.extend(header);
            archive.extend(name.as_bytes());
            archive.resize(archive.len() + usize::from(extra), 0);
            archive.extend(data);
        }
        let mut end = [0; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[8..10].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        end[10..12].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        end[12..16].copy_from_slice(&(directory.len() as u32).to_le_bytes());
        end[16..20].copy_from_slice(&(archive.len() as u32).to_le_bytes());
        archive.extend(directory);
        archive.extend(end);
        archive
    }
}
