//! Android package inventory verification shared by the packager and the editor.
use serde::{Deserialize, Serialize};
#[cfg(feature = "zip-pack")]
use std::collections::BTreeMap;
#[cfg(feature = "zip-pack")]
use std::io::{self, Read, Seek, SeekFrom};

pub const PAGE_SIZE: u64 = 16384;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AndroidAssetEntry {
    pub vfs_path: String,
    pub bytes: u64,
    pub blake3: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AndroidNativeLibInfo {
    pub abi: String,
    pub apk_entry: String,
    pub bytes: u64,
    pub blake3: String,
    pub min_pt_load_align: u64,
}

#[cfg(feature = "zip-pack")]
const ASSET_ROOT: &str = "assets/mengine/";
#[cfg(feature = "zip-pack")]
const NEEDED_FILES: [&str; 3] = ["AndroidManifest.xml", "classes.dex", "resources.arsc"];

/// A structural recheck of the exact bytes already authenticated by apksigner.
#[cfg(feature = "zip-pack")]
pub fn audit_signed(file: &mut (impl Read + Seek), libraries: &[AndroidNativeLibInfo], assets: &[AndroidAssetEntry]) -> io::Result<()> {
    let (start, end, count) = central_directory(file)?;
    let payload_end = v2_block_start(file, start)?;
    audit(file, libraries, assets, start, end, count, payload_end)
}

#[cfg(feature = "zip-pack")]
fn audit(file: &mut (impl Read + Seek), libraries: &[AndroidNativeLibInfo], assets: &[AndroidAssetEntry],
    start: u64, end: u64, count: u16, payload_end: u64) -> io::Result<()> {
    let mut native: BTreeMap<_, _> = libraries.iter().map(|entry| (entry.apk_entry.as_str(), entry)).collect();
    let mut payload: BTreeMap<_, _> = assets.iter().map(|entry| (entry.vfs_path.as_str(), entry)).collect();
    if native.len() != libraries.len() || payload.len() != assets.len() { return Err(invalid("duplicate Android inventory entry")); }
    let mut required = NEEDED_FILES.to_vec();
    required.extend(["META-INF/MANIFEST.MF", "META-INF/CERT.SF"]);
    let mut certificate = false;
    let mut expected = vec![None; usize::from(count)];
    file.seek(SeekFrom::Start(start))?;
    for index in 0..count {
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
        if NEEDED_FILES.contains(&name) || matches!(name, "META-INF/MANIFEST.MF" | "META-INF/CERT.SF") {
            if !required.contains(&name) || bytes == 0 { return Err(invalid(format!("duplicate or empty {name}"))); }
            required.retain(|item| *item != name);
        }
        if matches!(name, "META-INF/CERT.RSA" | "META-INF/CERT.EC" | "META-INF/CERT.DSA") {
            if certificate || bytes == 0 { return Err(invalid("duplicate or empty signing certificate")); }
            certificate = true;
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
        let data = local_data(file, offset, name, flags, method)?;
        if data.checked_add(packed).is_none_or(|limit| limit > payload_end) {
            return Err(invalid(format!("{name} data extends into APK signature or directory")));
        }
        if let Some(digest) = digest {
            if is_native && data % PAGE_SIZE != 0 { return Err(invalid(format!("{name} ZIP data offset {data:#x} is not 16 KB aligned"))); }
            if !matches!(method, 0 | 8) { return Err(invalid(format!("unsupported compression method {method} for {name}"))); }
            expected[usize::from(index)] = Some((bytes, digest.to_owned()));
        }
        file.seek(SeekFrom::Start(next))?;
    }
    if file.stream_position()? != end { return Err(invalid("ZIP directory count and length disagree")); }
    if !certificate { return Err(invalid("missing v1 signing certificate")); }
    if let Some(missing) = required.first().copied().or_else(|| native.keys().next().copied()).or_else(|| payload.keys().next().copied()) {
        return Err(invalid(format!("missing APK entry {missing}")));
    }
    verify_payloads(file, expected)
}

// The ZIP reader streams output, validates each entry's CRC, and supports STORED
// and DEFLATE. `take(expected + 1)` bounds work on a forged size field or ZIP bomb.
#[cfg(feature = "zip-pack")]
fn verify_payloads(file: &mut (impl Read + Seek), expected: Vec<Option<(u64, String)>>) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(&mut *file).map_err(|error| invalid(format!("invalid APK ZIP: {error}")))?;
    if archive.len() != expected.len() { return Err(invalid("ZIP entry count changed during content verification")); }
    for (index, expected) in expected.into_iter().enumerate() {
        let Some((expected_bytes, expected_hash)) = expected else { continue; };
        let mut entry = archive.by_index(index).map_err(|error| invalid(format!("invalid APK entry {index}: {error}")))?;
        if entry.size() != expected_bytes { return Err(invalid(format!("payload size mismatch for {}", entry.name()))); }
        let name = entry.name().to_owned();
        let mut hash = blake3::Hasher::new();
        let mut bytes = 0u64;
        let mut limited = (&mut entry).take(expected_bytes.saturating_add(1));
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = limited.read(&mut buffer)?;
            if count == 0 { break; }
            bytes += count as u64;
            if bytes > expected_bytes { return Err(invalid(format!("decompressed payload exceeds inventory size for {name}"))); }
            hash.update(&buffer[..count]);
        }
        if bytes != expected_bytes || hash.finalize().to_hex().as_str() != expected_hash {
            return Err(invalid(format!("{name} differs from the verified staged file")));
        }
    }
    Ok(())
}

#[cfg(feature = "zip-pack")]
fn is_uncompressed_asset(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        ["mcook", "bin", "ogg", "wav", "ttf", "otf", "ttc", "otc"].iter().any(|item| ext.eq_ignore_ascii_case(item))
    })
}

#[cfg(feature = "zip-pack")]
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

// The signing block ends immediately before the central directory. Walk
// length-prefixed pairs in place; unrelated blocks can be large.
#[cfg(feature = "zip-pack")]
fn v2_block_start(file: &mut (impl Read + Seek), directory: u64) -> io::Result<u64> {
    let footer = directory.checked_sub(24).ok_or_else(|| invalid("missing APK signing footer"))?;
    file.seek(SeekFrom::Start(footer))?;
    let mut bytes = [0; 24];
    file.read_exact(&mut bytes)?;
    if &bytes[8..] != b"APK Sig Block 42" { return Err(invalid("missing APK signing block")); }
    let size = u64::from_le_bytes(bytes[..8].try_into().unwrap());
    let start = directory.checked_sub(8).and_then(|v| v.checked_sub(size)).filter(|_| size >= 24)
        .ok_or_else(|| invalid("invalid APK signing block length"))?;
    file.seek(SeekFrom::Start(start))?;
    let mut length = [0; 8];
    file.read_exact(&mut length)?;
    if u64::from_le_bytes(length) != size { return Err(invalid("inconsistent APK signing block lengths")); }
    let mut cursor = start + 8;
    let mut v2 = false;
    while cursor < footer {
        if footer - cursor < 12 { return Err(invalid("truncated APK signing pair")); }
        file.read_exact(&mut length)?;
        let len = u64::from_le_bytes(length);
        if len < 4 || len > footer - cursor - 8 { return Err(invalid("invalid APK signing pair length")); }
        let mut id = [0; 4];
        file.read_exact(&mut id)?;
        if u32::from_le_bytes(id) == 0x7109871a {
            if v2 { return Err(invalid("duplicate v2 signing pair")); }
            check_v2_signer(file, cursor + 8 + len)?;
            v2 = true;
        }
        cursor += 8 + len;
        file.seek(SeekFrom::Start(cursor))?;
    }
    if !v2 { return Err(invalid("missing APK v2 signing pair")); }
    Ok(start)
}

// The CLI signs with one key. Check the length framing without loading or
// interpreting certificates. The CLI invokes apksigner for cryptography.
#[cfg(feature = "zip-pack")]
fn check_v2_signer(file: &mut (impl Read + Seek), end: u64) -> io::Result<()> {
    fn field_end(file: &mut (impl Read + Seek), limit: u64) -> io::Result<u64> {
        let mut length = [0; 4];
        file.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length);
        file.stream_position()?.checked_add(u64::from(length))
            .filter(|end| length != 0 && *end <= limit)
            .ok_or_else(|| invalid("empty or truncated APK v2 signer field"))
    }
    if field_end(file, end)? != end || field_end(file, end)? != end {
        return Err(invalid("expected one length-prefixed v2 signer"));
    }
    for _ in 0..3 { // signed data, signatures, public key
        let next = field_end(file, end)?;
        file.seek(SeekFrom::Start(next))?;
    }
    if file.stream_position()? != end { return Err(invalid("unexpected data in APK v2 signer")); }
    Ok(())
}

#[cfg(feature = "zip-pack")]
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

#[cfg(feature = "zip-pack")]
fn short(data: &[u8], offset: usize) -> u16 { u16::from_le_bytes(data[offset..offset + 2].try_into().unwrap()) }
#[cfg(feature = "zip-pack")]
fn word(data: &[u8], offset: usize) -> u32 { u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) }
#[cfg(feature = "zip-pack")]
fn invalid(message: impl Into<String>) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message.into()) }

#[cfg(all(test, feature = "zip-pack"))]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn compressed_payload_is_streamed_and_checked_against_hash_and_crc() {
        let mut entries = ["AndroidManifest.xml", "classes.dex", "resources.arsc", "META-INF/CERT.SF", "META-INF/CERT.RSA", "META-INF/MANIFEST.MF"]
            .map(|name| (name, 0, 0, b"x".as_slice())).to_vec();
        let expected = b"staged json bytes";
        let path = "assets/mengine/ProjectSettings/config.json";
        let start = entries.len();
        entries.push((path, 8, 0, expected));
        let assets = [AndroidAssetEntry {
            vfs_path: "ProjectSettings/config.json".into(),
            bytes: expected.len() as u64,
            blake3: blake3::hash(expected).to_hex().to_string(),
        }];
        let good = archive(&entries);
        audit_signed(&mut Cursor::new(good.clone()), &[], &assets).unwrap();

        let mut changed = entries.clone();
        changed[start] = (path, 8, 0, b"staged json byteX");
        assert_eq!(changed[start].3.len(), expected.len());
        assert!(audit_signed(&mut Cursor::new(archive(&changed)), &[], &assets).unwrap_err().to_string().contains("differs from the verified staged file"));

        let marker = b"assets/mengine/ProjectSettings/config.json";
        let mut bad_crc = good.clone();
        let central = bad_crc.windows(marker.len()).rposition(|window| window == marker).unwrap() - 46;
        bad_crc[central + 16] ^= 0x80;
        assert!(audit_signed(&mut Cursor::new(bad_crc), &[], &assets).is_err());

        // A forged central-directory size must not permit decoding beyond the
        // staged size even when the compressed stream expands further.
        let oversized = b"staged json bytes plus excess";
        let mut bomb_entries = entries.clone();
        bomb_entries[start] = (path, 8, 0, oversized);
        let mut bomb = archive(&bomb_entries);
        let bomb_local = bomb.windows(marker.len()).position(|window| window == marker).unwrap() - 30;
        let bomb_central = bomb.windows(marker.len()).rposition(|window| window == marker).unwrap() - 46;
        let claimed = (expected.len() as u32).to_le_bytes();
        bomb[bomb_local + 22..bomb_local + 26].copy_from_slice(&claimed);
        bomb[bomb_central + 24..bomb_central + 28].copy_from_slice(&claimed);
        assert!(audit_signed(&mut Cursor::new(bomb), &[], &assets).is_err());
    }

    #[test]
    fn apk_audit_rejects_compression_missing_files_native_misalignment_and_changed_bytes() {
        let native = "lib/arm64-v8a/libme_android_player.so";
        let asset = "assets/mengine/Library/Cache/mip.mcook";
        let entries = ["AndroidManifest.xml", "classes.dex", "resources.arsc", "META-INF/CERT.SF", "META-INF/CERT.RSA", "META-INF/MANIFEST.MF"].map(|name| (name, 0, 0, b"x".as_slice()));
        let digest = blake3::hash(b"x").to_hex().to_string();
        let libraries = [AndroidNativeLibInfo { abi: "arm64-v8a".into(), apk_entry: native.into(), bytes: 1, blake3: digest.clone(), min_pt_load_align: PAGE_SIZE }];
        let assets = [AndroidAssetEntry { vfs_path: "Library/Cache/mip.mcook".into(), bytes: 1, blake3: digest }];
        let package = |method, pad, value: &[u8]| {
            let mut fixture = entries.to_vec();
            let offset = fixture.iter().map(|(name, _, _, data)| 30 + name.len() + data.len()).sum::<usize>();
            let extra = if pad { PAGE_SIZE as usize - offset - 30 - native.len() } else { 0 };
            fixture.extend([(native, 0, extra as u16, value), (asset, method, 0, b"x")]);
            audit_signed(&mut Cursor::new(archive(&fixture)), &libraries, &assets)
        };
        package(0, true, b"x").unwrap();
        assert!(package(8, true, b"x").unwrap_err().to_string().contains("must use ZIP STORED"));
        assert!(package(0, false, b"x").unwrap_err().to_string().contains("16 KB aligned"));
        assert!(package(0, true, b"y").unwrap_err().to_string().contains("differs from the verified staged file"));
        assert!(audit_signed(&mut Cursor::new(archive(&entries)), &libraries, &assets).unwrap_err().to_string().contains("missing APK entry"));
    }

    #[test]
    fn truncated_unsigned_or_broken_signer_framing_is_rejected() {
        let fields = ["AndroidManifest.xml", "classes.dex", "resources.arsc", "META-INF/CERT.SF", "META-INF/CERT.RSA", "META-INF/MANIFEST.MF"];
        let entries = fields.map(|name| (name, 0, 0, b"x".as_slice()));
        let apk = archive(&entries);
        let check = |bytes: &[u8]| audit_signed(&mut Cursor::new(bytes), &[], &[]);
        check(&apk).unwrap();
        assert!(check(&apk[..apk.len() - 1]).is_err());
        let magic = apk.windows(16).position(|v| v == b"APK Sig Block 42").unwrap();
        let pair = apk.windows(4).position(|v| v == 0x7109871au32.to_le_bytes()).unwrap();
        for offset in [magic, pair, pair + 4] {
            let mut broken = apk.clone();
            broken[offset] ^= 0xff;
            assert!(check(&broken).is_err());
        }
        let without_dex: Vec<_> = entries.into_iter().filter(|(name, ..)| *name != "classes.dex").collect();
        assert!(check(&archive(&without_dex)).unwrap_err().to_string().contains("classes.dex"));
    }

    fn archive(entries: &[(&str, u16, u16, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        let mut directory = Vec::new();
        for &(name, method, extra, data) in entries {
            let packed = if method == 8 {
                use flate2::write::DeflateEncoder;
                let mut encoder = DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(data).unwrap();
                encoder.finish().unwrap()
            } else { data.to_vec() };
            let packed_len = (packed.len() as u32).to_le_bytes();
            let plain_len = (data.len() as u32).to_le_bytes();
            let crc = crc32fast::hash(data).to_le_bytes();
            let name_len = (name.len() as u16).to_le_bytes();
            let mut record = [0; 46];
            record[..4].copy_from_slice(b"PK\x01\x02");
            record[16..20].copy_from_slice(&crc);
            record[10..12].copy_from_slice(&method.to_le_bytes());
            record[20..24].copy_from_slice(&packed_len);
            record[24..28].copy_from_slice(&plain_len);
            record[28..30].copy_from_slice(&name_len);
            record[42..46].copy_from_slice(&(archive.len() as u32).to_le_bytes());
            directory.extend(record);
            directory.extend(name.as_bytes());
            let mut header = [0; 30];
            header[..4].copy_from_slice(b"PK\x03\x04");
            header[8..10].copy_from_slice(&method.to_le_bytes());
            header[14..18].copy_from_slice(&crc);
            header[18..22].copy_from_slice(&packed_len);
            header[22..26].copy_from_slice(&plain_len);
            header[26..28].copy_from_slice(&name_len);
            header[28..30].copy_from_slice(&extra.to_le_bytes());
            archive.extend(header);
            archive.extend(name.as_bytes());
            archive.resize(archive.len() + usize::from(extra), 0);
            archive.extend(packed);
        }
        let mut end = [0; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[8..10].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        end[10..12].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        end[12..16].copy_from_slice(&(directory.len() as u32).to_le_bytes());
        let mut value = Vec::from(19u32.to_le_bytes());
        value.extend(15u32.to_le_bytes());
        for _ in 0..3 { value.extend(1u32.to_le_bytes()); value.push(1); }
        let size = 8u64 + 4 + value.len() as u64 + 24;
        archive.extend(size.to_le_bytes());
        archive.extend((4 + value.len() as u64).to_le_bytes());
        archive.extend(0x7109871au32.to_le_bytes());
        archive.extend(value);
        archive.extend(size.to_le_bytes());
        archive.extend(b"APK Sig Block 42");
        end[16..20].copy_from_slice(&(archive.len() as u32).to_le_bytes());
        archive.extend(directory);
        archive.extend(end);
        archive
    }
}
