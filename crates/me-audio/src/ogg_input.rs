//! Limits Ogg lacing and packet allocations before handing bytes to Symphonia.
use me_asset::{AudioClipHeader, AudioLoadType};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;
use symphonia::core::{checksum::Crc32, io::{MediaSource, Monitor}};

// The demuxer holds a page and the copies of its completed packets at once.
const MAX_PAGE_BODY: usize = 24 * 1024;
const MAX_PACKET_BYTES: usize = 24 * 1024;
const MAX_SETUP_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy)]
struct Page {
    start: u64,
    end: u64,
    sequence: u32,
    partial: usize,
    body: u64,
    header_crc: u32,
    expected_crc: u32,
}

pub(crate) struct OggInput {
    source: Box<dyn MediaSource>,
    header: Arc<AudioClipHeader>,
    length: u64,
    position: u64,
    source_position: u64,
    serial: Option<u32>,
    page: Option<Page>,
    failed: bool,
    crc: Option<(u64, Crc32)>,
    max_page_body: usize,
    max_packet: usize,
}

impl OggInput {
    pub fn new(source: Box<dyn MediaSource>, header: Arc<AudioClipHeader>) -> io::Result<Self> {
        let scale = if header.load_type == AudioLoadType::Streaming { 1 } else { 2 };
        if header.ogg_setup_byte_len as u64 > (MAX_SETUP_BYTES / scale) as u64 {
            return Err(invalid("Vorbis setup exceeds streaming memory budget"));
        }
        let length = source.byte_len().ok_or_else(|| invalid("missing Ogg payload length"))?;
        let mut input = Self { source, header, length, position: 0, source_position: 0, serial: None, page: None, failed: false, crc: None, max_page_body: MAX_PAGE_BODY / scale, max_packet: MAX_PACKET_BYTES / scale };
        input.page = Some(input.read_page(0, None)?);
        Ok(input)
    }

    fn position_source(&mut self, position: u64) -> io::Result<()> {
        if position != self.source_position {
            self.source.seek(SeekFrom::Start(position))?;
            self.source_position = position;
        }
        Ok(())
    }

    fn read_page(&mut self, start: u64, previous: Option<Page>) -> io::Result<Page> {
        self.position_source(start)?;
        let mut h = [0; 27];
        self.source.read_exact(&mut h)?;
        let flags = h[5];
        if h[..5] != *b"OggS\0" || flags & !7 != 0 || (flags & 2 != 0) != (start == 0) {
            return Err(invalid("invalid Ogg page header or chained stream"));
        }
        let serial = u32::from_le_bytes(h[14..18].try_into().unwrap());
        let sequence = u32::from_le_bytes(h[18..22].try_into().unwrap());
        if self.serial.is_some_and(|expected| serial != expected) {
            return Err(invalid("multiplexed Ogg stream"));
        }
        self.serial = Some(serial);
        let continued = flags & 1 != 0;
        if let Some(prev) = previous {
            if sequence != prev.sequence.wrapping_add(1) || continued != (prev.partial != 0) {
                return Err(invalid("discontinuous Ogg pages"));
            }
        }
        let mut lacing = [0; 255];
        let lacing = &mut lacing[..h[26] as usize];
        self.source.read_exact(lacing)?;
        self.source_position = start + h.len() as u64 + lacing.len() as u64;
        let size: usize = lacing.iter().map(|&lace| usize::from(lace)).sum();
        let end = self.source_position.checked_add(size as u64).filter(|&end| end <= self.length)
            .ok_or_else(|| invalid("truncated Ogg page"))?;
        if (flags & 4 != 0) != (end == self.length) {
            return Err(invalid("invalid Ogg end-of-stream page"));
        }
        if size > self.max_page_body { return Err(invalid("Ogg page exceeds streaming memory budget")); }
        let mut partial = previous.map_or(0, |prev| prev.partial);
        for &lace in lacing.iter() {
            partial += usize::from(lace);
            if partial > self.max_packet { return Err(invalid("Ogg packet exceeds streaming memory budget")); }
            if lace < 255 { partial = 0; }
        }
        if continued && previous.is_none() && partial == size && start != 0 {
            // Seeking into a packet-only continuation cannot prove its full length.
            return Err(invalid("Ogg seek index points into an unbounded continuation"));
        }
        let expected_crc = u32::from_le_bytes(h[22..26].try_into().unwrap());
        h[22..26].fill(0);
        let mut crc = Crc32::new(0);
        crc.process_buf_bytes(&h);
        crc.process_buf_bytes(lacing);
        Ok(Page { start, end, sequence, partial, body: self.source_position, header_crc: crc.crc(), expected_crc })
    }

    fn prepare_page(&mut self) -> io::Result<Page> {
        if let Some(page) = self.page.filter(|page| (page.start..page.end).contains(&self.position)) { return Ok(page); }
        let position = self.position;
        let previous = self.page.filter(|page| page.end == position);
        let mut page = if let Some(previous) = previous {
            self.read_page(previous.end, Some(previous))?
        } else {
            let table = &self.header.seek_table;
            let before = table.partition_point(|point| point.byte_offset <= position);
            // Start from the preceding locator entry to validate a continued packet.
            let start = table.get(before.saturating_sub(2)).filter(|point| point.byte_offset <= position).map_or(0, |point| point.byte_offset);
            self.read_page(start, None)?
        };
        while position >= page.end { page = self.read_page(page.end, Some(page))?; }
        self.page = Some(page);
        Ok(page)
    }

    fn read_bytes(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.position == self.length || output.is_empty() { return Ok(0); }
        let page = self.prepare_page()?;
        self.position_source(self.position)?;
        let count = (page.end - self.position).min(output.len() as u64) as usize;
        let count = self.source.read(&mut output[..count])?;
        if count == 0 { return Err(invalid("truncated Ogg payload")); }
        if self.position <= page.body { self.crc = Some((page.body, Crc32::new(page.header_crc))); }
        let start = page.body.max(self.position);
        let end = self.position + count as u64;
        if let Some((next, crc)) = &mut self.crc {
            if *next == start && start < end {
                crc.process_buf_bytes(&output[(start - self.position) as usize..count]);
                *next = end;
                if end == page.end && crc.crc() != page.expected_crc { return Err(invalid("Ogg page checksum mismatch")); }
            }
        }
        self.position = end;
        self.source_position = end;
        Ok(count)
    }
}

impl Read for OggInput {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.failed { return Err(invalid("Ogg payload is invalid")); }
        let result = self.read_bytes(output);
        if result.is_err() { self.failed = true; }
        result
    }
}

impl Seek for OggInput {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target = match from {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.length.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = target.filter(|&position| position <= self.length).ok_or_else(|| invalid("seek outside Ogg payload"))?;
        Ok(self.position)
    }
}

impl MediaSource for OggInput {
    fn is_seekable(&self) -> bool { true }
    fn byte_len(&self) -> Option<u64> { Some(self.length) }
}

fn invalid(reason: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, reason) }
