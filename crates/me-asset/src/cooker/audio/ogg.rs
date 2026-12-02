use super::{AUDIO_SEEK_CHUNK_FRAMES, AudioImportError, AudioLoadType, AudioSeekPoint, AudioSourceFormat, Layout, MAX_SEEK_POINTS, bytes, corrupt, decode_error, sample, truncated, validate_layout};
use crate::AssetError;
use std::{fs::File, io::{Read, Seek, SeekFrom}};
use symphonia::core::{checksum::Crc32, codecs::{CodecParameters, audio::{AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_VORBIS}},
    formats::{FormatOptions, FormatReader, TrackType}, io::{MediaSourceStream, Monitor}};

const MAX_OGG_PACKET: usize = 1 << 20;
// Keep native passthrough assets within the matching cd22abe Ogg reader limits.
const STREAM_PAGE_BYTES: usize = 24 << 10;
const STREAM_SETUP_BYTES: usize = 32 << 10;

pub(super) struct Ogg {
    pub layout: Layout,
    pub seek_table: Vec<AudioSeekPoint>,
    pub setup_len: u32,
    max_page: usize,
    max_packet: usize,
}

impl Ogg {
    pub fn read(file: &mut (impl Read + Seek), file_len: u64) -> Result<Self, AssetError> {
        let mut stream = Scan::default();
        let mut body = [0; 255 * 255];
        while stream.offset < file_len {
            stream.page(file, file_len, &mut body)?;
        }
        if !stream.eos || stream.partial != 0 { return Err(truncated("Ogg stream ends before its complete EOS page")); }
        let (channels, rate) = stream.layout.ok_or_else(|| corrupt("Vorbis identification packet is missing"))?;
        if stream.headers != 3 { return Err(truncated("Vorbis header packets are incomplete")); }
        if stream.frames == 0 { return Err(AudioImportError::EmptyAudio.into()); }
        Ok(Self {
            layout: Layout { source_format: AudioSourceFormat::OggVorbisI, channels, rate, frames: stream.frames },
            seek_table: stream.seek, setup_len: stream.setup_len, max_page: stream.max_page, max_packet: stream.max_packet,
        })
    }

    pub fn check_backing_limits(&self, load: AudioLoadType) -> Result<(), AssetError> {
        let divisor = match load {
            AudioLoadType::DecompressOnLoad => return Ok(()),
            AudioLoadType::Streaming => 1,
            AudioLoadType::CompressedInMemory => 2,
        };
        if self.max_page > STREAM_PAGE_BYTES / divisor || self.max_packet > STREAM_PAGE_BYTES / divisor
            || self.setup_len as usize > STREAM_SETUP_BYTES / divisor
        {
            return Err(decode_error("Vorbis page, packet or setup exceeds the playback budget"));
        }
        Ok(())
    }

    pub fn decode(&self, file: &mut File, mut chunk: impl FnMut(&[f32]) -> Result<(), AssetError>) -> Result<(), AssetError> {
        file.seek(SeekFrom::Start(0))?;
        let stream = MediaSourceStream::new(Box::new(file.try_clone()?), Default::default());
        let mut ogg = symphonia::default::formats::OggReader::try_new(stream, FormatOptions::default()).map_err(codec_header)?;
        let track = ogg.default_track(TrackType::Audio).ok_or_else(|| corrupt("missing Vorbis audio track"))?;
        let Some(CodecParameters::Audio(params)) = track.codec_params.as_ref() else { return Err(corrupt("missing Vorbis codec parameters")); };
        if ogg.tracks().len() != 1 || params.codec != CODEC_ID_VORBIS || params.sample_rate != Some(self.layout.rate) {
            return Err(corrupt("unexpected Vorbis track layout"));
        }
        let track = track.id;
        let mut decoder = symphonia::default::codecs::VorbisDecoder::try_new(params, &AudioDecoderOptions::default()).map_err(codec_header)?;
        let channels = self.layout.channels as usize;
        let mut samples = [0.0; AUDIO_SEEK_CHUNK_FRAMES * 2];
        let mut frame = 0u64;
        while let Some(packet) = ogg.next_packet().map_err(|err| decode_error(err.to_string()))? {
            if packet.track_id != track { return Err(corrupt("unexpected Vorbis packet track")); }
            let decoded = decoder.decode(&packet).map_err(|err| decode_error(err.to_string()))?;
            let count = decoded.frames();
            if count == 0 { continue; }
            if decoded.spec().channels().count() != channels || count > AUDIO_SEEK_CHUNK_FRAMES || packet.pts.get() != frame as i64 {
                return Err(decode_error("unexpected Vorbis packet sample layout or position"));
            }
            let output = &mut samples[..count * channels];
            decoded.copy_to_slice_interleaved(&mut *output);
            for (i, value) in output.iter_mut().enumerate() { *value = sample(*value, frame + (i / channels) as u64)?; }
            chunk(output)?;
            frame = frame.checked_add(count as u64).ok_or_else(|| decode_error("Vorbis frame count overflow"))?;
            if frame > self.layout.frames { return Err(corrupt("Vorbis decoded past the final granule")); }
        }
        if frame != self.layout.frames { return Err(truncated(format!("Vorbis granule reports {} frames, decoded {frame}", self.layout.frames))); }
        Ok(())
    }
}

fn codec_header(error: impl std::fmt::Display) -> AssetError { corrupt(error.to_string()) }

#[derive(Default)]
struct Scan {
    offset: u64,
    serial: Option<u32>,
    sequence: u32,
    eos: bool,
    frames: u64,
    partial: usize,
    packet: Vec<u8>,
    layout: Option<(u16, u32)>,
    headers: u8,
    setup_len: u32,
    max_page: usize,
    max_packet: usize,
    seek: Vec<AudioSeekPoint>,
}

impl Scan {
    fn page(&mut self, file: &mut impl Read, file_len: u64, buffer: &mut [u8]) -> Result<(), AssetError> {
        let mut head = [0; 27];
        bytes(file, &mut head, "Ogg page header")?;
        if &head[..5] != b"OggS\0" || head[5] & !7 != 0 { return Err(corrupt("invalid Ogg capture, version or flags")); }
        let flags = head[5];
        let serial = u32::from_le_bytes(head[14..18].try_into().unwrap());
        let sequence = u32::from_le_bytes(head[18..22].try_into().unwrap());
        if let Some(first_serial) = self.serial {
            if first_serial != serial || flags & 2 != 0 || self.eos {
                return Err(AudioImportError::ChainedOrMultiplexedOgg { first_serial, second_serial: serial }.into());
            }
        } else if flags & 2 == 0 {
            return Err(corrupt("first Ogg page has no BOS flag"));
        }
        if sequence != self.sequence || (flags & 1 != 0) != (self.partial != 0) {
            return Err(corrupt("discontinuous Ogg page sequence or continuation"));
        }
        self.serial = Some(serial);
        self.sequence = self.sequence.wrapping_add(1);
        let mut lacing = [0; 255];
        let lacing = &mut lacing[..usize::from(head[26])];
        bytes(file, lacing, "Ogg lacing table")?;
        let body_len = lacing.iter().map(|&n| n as usize).sum::<usize>();
        let page_len = head.len() + lacing.len() + body_len;
        let end = self.offset.checked_add(page_len as u64).filter(|&end| end <= file_len).ok_or_else(|| truncated("Ogg page exceeds file length"))?;
        let body = &mut buffer[..body_len];
        bytes(file, body, "Ogg page data")?;
        let expected = u32::from_le_bytes(head[22..26].try_into().unwrap());
        head[22..26].fill(0);
        let mut crc = Crc32::new(0);
        crc.process_buf_bytes(&head);
        crc.process_buf_bytes(lacing);
        crc.process_buf_bytes(body);
        if crc.crc() != expected { return Err(corrupt(format!("Ogg CRC mismatch on page {sequence}"))); }
        self.max_page = self.max_page.max(body_len);
        let mut start = 0;
        let mut audio_packets = 0;
        for &segment in lacing.iter() {
            let n = usize::from(segment);
            self.partial += n;
            if self.partial > MAX_OGG_PACKET { return Err(decode_error("Vorbis packet exceeds import budget")); }
            self.max_packet = self.max_packet.max(self.partial);
            if self.headers < 3 { self.packet.extend_from_slice(&body[start..start + n]); }
            if segment < 255 {
                if self.headers < 3 { self.header_packet(end)?; }
                else if self.partial == 0 { return Err(corrupt("empty Vorbis audio packet")); }
                else { audio_packets += 1; }
                self.partial = 0;
            }
            start += n;
        }

        let granule = u64::from_le_bytes(head[6..14].try_into().unwrap());
        if granule == u64::MAX && audio_packets != 0 { return Err(corrupt("complete Vorbis packets have no page granule")); }
        if granule != u64::MAX {
            if granule > i64::MAX as u64 || granule < self.frames { return Err(corrupt("invalid or decreasing Vorbis granule")); }
            if granule > self.frames {
                if audio_packets == 0 { return Err(corrupt("Vorbis granule advanced without audio packets")); }
                if self.seek.len() == MAX_SEEK_POINTS { return Err(decode_error("Vorbis seek index exceeds header limit")); }
                let count = u32::try_from(granule - self.frames).map_err(|_| corrupt("Vorbis page frame count overflow"))?;
                self.seek.push(AudioSeekPoint { sample_frame: self.frames, byte_offset: self.offset, byte_len: page_len as u32, frame_count: count });
                self.frames = granule;
            }
        }
        self.eos = flags & 4 != 0;
        if self.eos && (self.partial != 0 || granule == u64::MAX) { return Err(truncated("incomplete packet or missing granule at Ogg EOS")); }
        self.offset = end;
        Ok(())
    }

    fn header_packet(&mut self, page_end: u64) -> Result<(), AssetError> {
        let packet = self.packet.as_slice();
        match self.headers {
            0 => {
                if !packet.starts_with(b"\x01vorbis") {
                    let codec = if packet.starts_with(b"OpusHead") { "Opus" }
                        else if packet.starts_with(b"\x7fFLAC") || packet.starts_with(b"fLaC") { "FLAC" }
                        else if packet.starts_with(b"\x80theora") { "Theora" }
                        else if packet.starts_with(b"Speex   ") { "Speex" } else { "unknown" };
                    return Err(AudioImportError::UnsupportedOggCodec { codec: codec.into() }.into());
                }
                if packet.len() != 30 { return Err(corrupt("invalid Vorbis identification packet length")); }
                if packet[7..11] != [0; 4] { return Err(AudioImportError::UnsupportedOggCodec { codec: "Vorbis version other than I".into() }.into()); }
                let channels = u16::from(packet[11]);
                let rate = u32::from_le_bytes(packet[12..16].try_into().unwrap());
                validate_layout(channels, rate)?;
                let (small, large) = (packet[28] & 15, packet[28] >> 4);
                if small < 6 || large > 13 || small > large || packet[29] != 1 { return Err(corrupt("invalid Vorbis identification flags or block sizes")); }
                self.layout = Some((channels, rate));
            }
            1 => validate_comment(packet)?,
            _ => {
                if !packet.starts_with(b"\x05vorbis") { return Err(corrupt("missing Vorbis setup packet")); }
                super::vorbis_guard::check_codebooks(&packet[7..])?;
                self.setup_len = u32::try_from(page_end).map_err(|_| decode_error("Vorbis setup exceeds header limits"))?;
            }
        }
        self.headers += 1;
        self.packet.clear();
        Ok(())
    }
}

fn validate_comment(packet: &[u8]) -> Result<(), AssetError> {
    let mut data = packet.strip_prefix(b"\x03vorbis").ok_or_else(|| corrupt("missing Vorbis comment packet"))?;
    fn word(data: &mut &[u8]) -> Option<usize> {
        let (word, rest) = data.split_first_chunk::<4>()?;
        *data = rest;
        Some(u32::from_le_bytes(*word) as usize)
    }
    fn field(data: &mut &[u8]) -> Option<()> {
        let len = word(data)?;
        let (text, remaining) = data.split_at_checked(len)?;
        std::str::from_utf8(text).ok()?;
        *data = remaining;
        Some(())
    }
    let valid = (|| {
        field(&mut data)?;
        let count = word(&mut data)?;
        if count > data.len() / 4 { return None; }
        for _ in 0..count { field(&mut data)?; }
        (data == [1]).then_some(())
    })();
    valid.ok_or_else(|| corrupt("invalid Vorbis comment data or framing flag"))
}
