use super::{INTEGRITY, MAX_ENTRIES, failure};
use me_project::{ProjectError, Result};
use std::{io::{Read, Seek, SeekFrom}, path::Path};

const END_LEN: usize = 22;
const ZIP64_LOCATOR_LEN: usize = 20;

pub(super) struct Layout {
    pub(super) count: usize,
    pub(super) central_start: u64,
}

impl Layout {
    /// Bound the real entry count before the ZIP reader allocates its central-directory index.
    pub(super) fn read(source: &mut (impl Read + Seek), path: &Path) -> Result<Self> {
        let err = |reason| failure(INTEGRITY, "preview", path, reason);
        let io_error = |error| failure(INTEGRITY, "preview", path, error);
        let len = source.seek(SeekFrom::End(0)).map_err(io_error)?;
        let tail_len = len.min((u16::MAX as usize + END_LEN + ZIP64_LOCATOR_LEN) as u64) as usize;
        let tail_start = len - tail_len as u64;
        source.seek(SeekFrom::Start(tail_start)).map_err(io_error)?;
        let mut tail = vec![0; tail_len];
        source.read_exact(&mut tail).map_err(io_error)?;
        let (offset, end) = tail.windows(END_LEN).enumerate().rev()
            .find(|(offset, data)| data.starts_with(b"PK\x05\x06") && offset + END_LEN + u16_at(data, 20) as usize == tail.len())
            .ok_or_else(|| err("ZIP end record is missing or malformed"))?;
        let end_position = tail_start + offset as u64;
        if u16_at(end, 4) != 0 || u16_at(end, 6) != 0 || u16_at(end, 8) != u16_at(end, 10) {
            return Err(err("multi-disk ZIP archives are unsupported"));
        }
        let locator = offset.checked_sub(ZIP64_LOCATOR_LEN).map(|start| &tail[start..offset]).filter(|data| data.starts_with(b"PK\x06\x07"));
        if let Some(locator) = locator {
            if u32_at(locator, 4) != 0 || u32_at(locator, 16) != 1 { return Err(err("multi-disk ZIP64 archives are unsupported")); }
            let zip64 = u64_at(locator, 8);
            let locator_position = end_position - ZIP64_LOCATOR_LEN as u64;
            if zip64.checked_add(56).is_none_or(|value| value > locator_position) {
                return Err(err("invalid ZIP64 end record offset"));
            }
            source.seek(SeekFrom::Start(zip64)).map_err(io_error)?;
            let mut record = [0; 56];
            source.read_exact(&mut record).map_err(io_error)?;
            if !record.starts_with(b"PK\x06\x06") || zip64.checked_add(12).and_then(|value| value.checked_add(u64_at(&record, 4))) != Some(locator_position)
                || u32_at(&record, 16) != 0 || u32_at(&record, 20) != 0 || u64_at(&record, 24) != u64_at(&record, 32) {
                return Err(err("invalid ZIP64 end record"));
            }
            let count = u64_at(&record, 32);
            let size = u64_at(&record, 40);
            let start = u64_at(&record, 48);
            if (u16_at(end, 10) != u16::MAX && u64::from(u16_at(end, 10)) != count)
                || (u32_at(end, 12) != u32::MAX && u64::from(u32_at(end, 12)) != size)
                || (u32_at(end, 16) != u32::MAX && u64::from(u32_at(end, 16)) != start) {
                return Err(err("ZIP and ZIP64 end records disagree"));
            }
            return Self::validate(count, start, size, zip64, err);
        }
        Self::validate(u64::from(u16_at(end, 10)), u64::from(u32_at(end, 16)), u64::from(u32_at(end, 12)), end_position, err)
    }

    fn validate(count: u64, start: u64, size: u64, end: u64, err: impl Fn(&'static str) -> ProjectError) -> Result<Self> {
        if count > MAX_ENTRIES as u64 { return Err(err("ZIP entry limit exceeded (65536)")); }
        if count * 46 > size || start.checked_add(size) != Some(end) { return Err(err("central directory size or offset is inconsistent")); }
        Ok(Self { count: count as usize, central_start: start })
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 { u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap()) }
fn u32_at(bytes: &[u8], offset: usize) -> u32 { u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) }
fn u64_at(bytes: &[u8], offset: usize) -> u64 { u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap()) }
