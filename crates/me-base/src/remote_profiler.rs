//! Shared binary wire protocol for live remote Profiler sampling between `me-player` and `me-editor`.
//!
//! Each frame on the wire is: `[4-byte magic "MEPR"][4-byte BE payload length][rkyv payload]`.
//! Zero JSON, zero ECS/App dependencies.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use std::io::{self, Read, Write};
use thiserror::Error;

/// 4-byte framing magic identifying remote Profiler packets.
pub const REMOTE_PROFILER_MAGIC: [u8; 4] = *b"MEPR";
/// Wire protocol version negotiated during the initial `Hello` handshake.
pub const REMOTE_PROFILER_PROTOCOL_VERSION: u32 = 1;
/// Maximum allowed serialized payload length per packet (1 MiB).
pub const MAX_REMOTE_PROFILER_PACKET_BYTES: usize = 1024 * 1024;
/// Fixed header size: 4-byte magic + 4-byte big-endian payload length.
pub const REMOTE_PROFILER_HEADER_BYTES: usize = 8;

/// Errors returned while encoding, framing, or decoding remote Profiler packets.
#[derive(Debug, Error)]
pub enum RemoteProfilerError {
    #[error("remote profiler I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("invalid remote profiler packet magic: {0:?}")]
    InvalidMagic([u8; 4]),
    #[error("remote profiler packet payload is empty")]
    EmptyPacket,
    #[error("remote profiler packet exceeds limit ({0} bytes > {MAX_REMOTE_PROFILER_PACKET_BYTES})")]
    PacketTooLarge(usize),
    #[error("remote profiler encode error: {0}")]
    Encode(String),
    #[error("remote profiler decode error: {0}")]
    Decode(String),
}

/// Server-to-client handshake sent immediately after a client connects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RemoteProfilerHello {
    pub protocol_version: u32,
    pub target_name: String,
    pub adapter_name: String,
    pub backend_name: String,
    pub gpu_timestamps_enabled: bool,
}

/// Per-frame scene and rendering counters captured by `me-player`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RemoteProfilerCounters {
    pub draw_items: u32,
    pub mesh_bytes: u64,
    pub entities: u32,
    pub rigid_bodies_3d: Option<u32>,
}

/// Single GPU pass entry inside a ready remote GPU frame sample.
#[derive(Clone, Debug, Default, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RemoteGpuPass {
    pub label: String,
    /// Numeric mapping of `GpuPassCategory` (0=Shadow3D, 1=Opaque3D, 2=PostFx3D,
    /// 3=GizmoOverlay, 4=ComputeVfx, 5=Light2D, 6=World2D, 7=CanvasUi).
    pub category: u8,
    pub compute: bool,
    pub ms: Option<f64>,
    pub interval_ms: Option<[f64; 2]>,
    pub reason: Option<String>,
}

/// Aggregated GPU timing data for a single completed frame.
#[derive(Clone, Debug, Default, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RemoteGpuReady {
    pub span_ms: Option<f64>,
    pub sum_ms: Option<f64>,
    pub envelope_ms: Option<f64>,
    pub bubble_ms: Option<f64>,
    pub truncated: u32,
    pub culled: u32,
    pub passes: Vec<RemoteGpuPass>,
}

/// Status and optional timing payload for a frame's GPU profiler sample.
#[derive(Clone, Debug, Default, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum RemoteGpuFrame {
    #[default]
    Pending,
    NotSampled(String),
    Dropped(String),
    Ready(RemoteGpuReady),
}

/// Throttled memory snapshot emitted alongside remote frame samples (max 4 Hz).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RemoteMemorySample {
    pub mesh_bytes: u64,
    pub sprite_known_bytes: u64,
    pub sprite_slots: u64,
    pub rt_bytes: u64,
    pub rt_active: u64,
    pub rt_reserved: u64,
    pub audio_pcm_bytes: u64,
    pub audio_compressed_bytes: u64,
    pub audio_ring_bytes: u64,
    pub quickjs_runtimes: u64,
    pub quickjs_allocated_bytes: u64,
    pub quickjs_peak_bytes: u64,
    pub quickjs_objects: u64,
}

/// Per-frame Profiler snapshot sent from `me-player` to `me-editor`.
#[derive(Clone, Debug, Default, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct RemoteProfilerFrame {
    pub frame_no: u64,
    pub total_ms: f32,
    /// Six sequential CPU stage timings in milliseconds:
    /// `[Update, Ui, PrepareViews, Acquire, EncodeSubmit, Present]`.
    pub cpu_stages: [Option<f32>; 6],
    pub counters: RemoteProfilerCounters,
    pub gpu: RemoteGpuFrame,
    pub memory: Option<RemoteMemorySample>,
}

impl RemoteProfilerFrame {
    /// Replace non-finite or negative timing values with safe defaults and drop invalid intervals.
    pub fn sanitize(&mut self) {
        if !self.total_ms.is_finite() || self.total_ms < 0.0 {
            self.total_ms = 0.0;
        }
        for stage in &mut self.cpu_stages {
            if stage.is_some_and(|v| !v.is_finite() || v < 0.0) {
                *stage = None;
            }
        }
        if let RemoteGpuFrame::Ready(ready) = &mut self.gpu {
            for field in [
                &mut ready.span_ms,
                &mut ready.sum_ms,
                &mut ready.envelope_ms,
                &mut ready.bubble_ms,
            ] {
                if field.is_some_and(|v| !v.is_finite() || v < 0.0) {
                    *field = None;
                }
            }
            for pass in &mut ready.passes {
                if pass.ms.is_some_and(|v| !v.is_finite() || v < 0.0) {
                    pass.ms = None;
                }
                if pass
                    .interval_ms
                    .is_some_and(|[s, e]| !s.is_finite() || !e.is_finite() || s < 0.0 || s > e)
                {
                    pass.interval_ms = None;
                }
            }
        }
    }
}

/// Messages sent from `me-player` (server) to `me-editor` (client).
#[derive(Clone, Debug, PartialEq, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum RemoteProfilerMessage {
    Hello(RemoteProfilerHello),
    Frame(RemoteProfilerFrame),
}

impl RemoteProfilerMessage {
    /// Sanitize embedded frame timing data in place.
    pub fn sanitize(&mut self) {
        if let Self::Frame(frame) = self {
            frame.sanitize();
        }
    }
}

/// Control messages sent from `me-editor` (client) to `me-player` (server).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum RemoteProfilerControl {
    SetRecording(bool),
    Ping,
}

/// Serialize `value` with `rkyv` and write a magic+length-prefixed packet to `writer`.
pub fn write_packet<T, W>(writer: &mut W, value: &T) -> Result<(), RemoteProfilerError>
where
    T: for<'a> RkyvSerialize<
            rkyv::api::high::HighSerializer<
                rkyv::util::AlignedVec,
                rkyv::ser::allocator::ArenaHandle<'a>,
                rkyv::rancor::Error,
            >,
        >,
    W: Write,
{
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(value)
        .map_err(|err| RemoteProfilerError::Encode(err.to_string()))?;
    validate_payload_len(payload.len())?;
    let len = u32::try_from(payload.len())
        .map_err(|_| RemoteProfilerError::PacketTooLarge(payload.len()))?;
    let mut header = [0u8; REMOTE_PROFILER_HEADER_BYTES];
    header[..4].copy_from_slice(&REMOTE_PROFILER_MAGIC);
    header[4..8].copy_from_slice(&len.to_be_bytes());
    writer.write_all(&header)?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

/// Read one magic+length-prefixed `rkyv` packet from `reader`.
pub fn read_packet<T, R>(reader: &mut R) -> Result<T, RemoteProfilerError>
where
    T: Archive + 'static,
    for<'a> T::Archived: rkyv::Portable
        + rkyv::bytecheck::CheckBytes<rkyv::api::high::HighValidator<'a, rkyv::rancor::Error>>
        + RkyvDeserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
    R: Read,
{
    let mut header = [0u8; REMOTE_PROFILER_HEADER_BYTES];
    reader.read_exact(&mut header)?;
    let len = parse_header(&header)?;
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    decode_payload(&payload)
}

/// Incremental packet reader safe to poll on non-blocking or timed-out `TcpStream`s.
///
/// Preserves partially received headers and payloads across `WouldBlock` / `TimedOut`.
#[derive(Default)]
pub struct PacketReader {
    header: [u8; REMOTE_PROFILER_HEADER_BYTES],
    header_pos: usize,
    payload: Vec<u8>,
    payload_pos: usize,
    expected_len: Option<usize>,
}

impl PacketReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `Ok(Some(packet))` when a complete packet arrives, `Ok(None)` on
    /// `WouldBlock`/`TimedOut`, or `Err` on EOF, I/O failure, or invalid framing/bytes.
    pub fn try_read_packet<T, R>(&mut self, reader: &mut R) -> Result<Option<T>, RemoteProfilerError>
    where
        T: Archive + 'static,
        for<'a> T::Archived: rkyv::Portable
            + rkyv::bytecheck::CheckBytes<rkyv::api::high::HighValidator<'a, rkyv::rancor::Error>>
            + RkyvDeserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
        R: Read,
    {
        if self.expected_len.is_none() {
            while self.header_pos < REMOTE_PROFILER_HEADER_BYTES {
                match reader.read(&mut self.header[self.header_pos..]) {
                    Ok(0) => {
                        return Err(RemoteProfilerError::Io(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "remote profiler connection closed",
                        )));
                    }
                    Ok(n) => self.header_pos += n,
                    Err(err) if matches!(err.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                        return Ok(None);
                    }
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(err) => return Err(RemoteProfilerError::Io(err)),
                }
            }
            let len = parse_header(&self.header)?;
            self.expected_len = Some(len);
            self.payload.clear();
            self.payload.resize(len, 0);
            self.payload_pos = 0;
        }
        let target = self.expected_len.unwrap_or(0);
        while self.payload_pos < target {
            match reader.read(&mut self.payload[self.payload_pos..target]) {
                Ok(0) => {
                    return Err(RemoteProfilerError::Io(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "remote profiler connection closed mid-packet",
                    )));
                }
                Ok(n) => self.payload_pos += n,
                Err(err) if matches!(err.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    return Ok(None);
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(RemoteProfilerError::Io(err)),
            }
        }
        let packet = decode_payload(&self.payload[..target]);
        self.header_pos = 0;
        self.payload_pos = 0;
        self.expected_len = None;
        packet.map(Some)
    }
}

fn validate_payload_len(len: usize) -> Result<(), RemoteProfilerError> {
    if len == 0 {
        return Err(RemoteProfilerError::EmptyPacket);
    }
    if len > MAX_REMOTE_PROFILER_PACKET_BYTES {
        return Err(RemoteProfilerError::PacketTooLarge(len));
    }
    Ok(())
}

fn parse_header(header: &[u8; REMOTE_PROFILER_HEADER_BYTES]) -> Result<usize, RemoteProfilerError> {
    let magic: [u8; 4] = [header[0], header[1], header[2], header[3]];
    if magic != REMOTE_PROFILER_MAGIC {
        return Err(RemoteProfilerError::InvalidMagic(magic));
    }
    let len = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
    validate_payload_len(len)?;
    Ok(len)
}

fn decode_payload<T>(bytes: &[u8]) -> Result<T, RemoteProfilerError>
where
    T: Archive + 'static,
    for<'a> T::Archived: rkyv::Portable
        + rkyv::bytecheck::CheckBytes<rkyv::api::high::HighValidator<'a, rkyv::rancor::Error>>
        + RkyvDeserialize<T, rkyv::api::high::HighDeserializer<rkyv::rancor::Error>>,
{
    let mut aligned = rkyv::util::AlignedVec::<16>::with_capacity(bytes.len());
    aligned.extend_from_slice(bytes);
    let mut value = rkyv::from_bytes::<T, rkyv::rancor::Error>(&aligned)
        .map_err(|err| RemoteProfilerError::Decode(err.to_string()))?;
    let any = &mut value as &mut dyn std::any::Any;
    if let Some(msg) = any.downcast_mut::<RemoteProfilerMessage>() {
        msg.sanitize();
    } else if let Some(frame) = any.downcast_mut::<RemoteProfilerFrame>() {
        frame.sanitize();
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn sample_hello() -> RemoteProfilerHello {
        RemoteProfilerHello {
            protocol_version: REMOTE_PROFILER_PROTOCOL_VERSION,
            target_name: "me-player".into(),
            adapter_name: "Test GPU".into(),
            backend_name: "Vulkan".into(),
            gpu_timestamps_enabled: true,
        }
    }

    fn sample_frame(gpu: RemoteGpuFrame, memory: Option<RemoteMemorySample>) -> RemoteProfilerFrame {
        RemoteProfilerFrame {
            frame_no: 42,
            total_ms: 12.5,
            cpu_stages: [Some(2.0), Some(1.5), Some(1.0), Some(0.5), Some(6.0), Some(1.5)],
            counters: RemoteProfilerCounters {
                draw_items: 128,
                mesh_bytes: 1_048_576,
                entities: 300,
                rigid_bodies_3d: Some(12),
            },
            gpu,
            memory,
        }
    }

    #[test]
    fn packet_roundtrip_covers_hello_frames_and_control() {
        let mut buf = Vec::new();
        let hello = RemoteProfilerMessage::Hello(sample_hello());
        write_packet(&mut buf, &hello).unwrap();
        let ready = RemoteGpuReady {
            span_ms: Some(4.2),
            sum_ms: Some(5.0),
            envelope_ms: Some(4.6),
            bubble_ms: Some(0.4),
            truncated: 1,
            culled: 2,
            passes: vec![RemoteGpuPass {
                label: "forward_pbr_pass".into(),
                category: 1,
                compute: false,
                ms: Some(3.1),
                interval_ms: Some([0.5, 3.6]),
                reason: None,
            }],
        };
        let mem = RemoteMemorySample {
            mesh_bytes: 2048,
            sprite_known_bytes: 512,
            sprite_slots: 4,
            rt_bytes: 4096,
            rt_active: 1,
            rt_reserved: 2,
            audio_pcm_bytes: 128,
            audio_compressed_bytes: 64,
            audio_ring_bytes: 256,
            quickjs_runtimes: 1,
            quickjs_allocated_bytes: 8192,
            quickjs_peak_bytes: 16384,
            quickjs_objects: 99,
        };
        let messages = [
            hello,
            RemoteProfilerMessage::Frame(sample_frame(RemoteGpuFrame::Pending, None)),
            RemoteProfilerMessage::Frame(sample_frame(RemoteGpuFrame::NotSampled("Unsupported".into()), None)),
            RemoteProfilerMessage::Frame(sample_frame(RemoteGpuFrame::Dropped("SlotExhausted".into()), None)),
            RemoteProfilerMessage::Frame(sample_frame(RemoteGpuFrame::Ready(ready), Some(mem))),
        ];
        buf.clear();
        for msg in &messages {
            write_packet(&mut buf, msg).unwrap();
        }
        let mut cursor = Cursor::new(&buf);
        for expected in &messages {
            let decoded: RemoteProfilerMessage = read_packet(&mut cursor).unwrap();
            assert_eq!(&decoded, expected);
        }

        buf.clear();
        for ctrl in [RemoteProfilerControl::SetRecording(false), RemoteProfilerControl::SetRecording(true), RemoteProfilerControl::Ping] {
            write_packet(&mut buf, &ctrl).unwrap();
        }
        let mut cursor = Cursor::new(&buf);
        assert_eq!(read_packet::<RemoteProfilerControl, _>(&mut cursor).unwrap(), RemoteProfilerControl::SetRecording(false));
        assert_eq!(read_packet::<RemoteProfilerControl, _>(&mut cursor).unwrap(), RemoteProfilerControl::SetRecording(true));
        assert_eq!(read_packet::<RemoteProfilerControl, _>(&mut cursor).unwrap(), RemoteProfilerControl::Ping);
    }

    #[test]
    fn read_packet_rejects_invalid_magic_zero_oversized_eof_and_corrupt_bytes() {
        let mut bad_magic = [0u8; 8];
        bad_magic[..4].copy_from_slice(b"NOPE");
        bad_magic[4..8].copy_from_slice(&4u32.to_be_bytes());
        assert!(matches!(
            read_packet::<RemoteProfilerControl, _>(&mut Cursor::new(bad_magic)),
            Err(RemoteProfilerError::InvalidMagic(_))
        ));

        let mut zero_len = [0u8; 8];
        zero_len[..4].copy_from_slice(&REMOTE_PROFILER_MAGIC);
        assert!(matches!(
            read_packet::<RemoteProfilerControl, _>(&mut Cursor::new(zero_len)),
            Err(RemoteProfilerError::EmptyPacket)
        ));

        let mut huge = [0u8; 8];
        huge[..4].copy_from_slice(&REMOTE_PROFILER_MAGIC);
        huge[4..8].copy_from_slice(&((MAX_REMOTE_PROFILER_PACKET_BYTES + 1) as u32).to_be_bytes());
        assert!(matches!(
            read_packet::<RemoteProfilerControl, _>(&mut Cursor::new(huge)),
            Err(RemoteProfilerError::PacketTooLarge(_))
        ));

        let mut truncated = Vec::new();
        truncated.extend_from_slice(&REMOTE_PROFILER_MAGIC);
        truncated.extend_from_slice(&16u32.to_be_bytes());
        truncated.extend_from_slice(&[1, 2, 3]);
        assert!(matches!(
            read_packet::<RemoteProfilerControl, _>(&mut Cursor::new(truncated)),
            Err(RemoteProfilerError::Io(_))
        ));

        let mut corrupt = Vec::new();
        corrupt.extend_from_slice(&REMOTE_PROFILER_MAGIC);
        corrupt.extend_from_slice(&16u32.to_be_bytes());
        corrupt.extend_from_slice(&[0xFF; 16]);
        assert!(matches!(
            read_packet::<RemoteProfilerMessage, _>(&mut Cursor::new(corrupt)),
            Err(RemoteProfilerError::Decode(_))
        ));
    }

    #[test]
    fn incremental_reader_reassembles_fragmented_packets() {
        struct SplitReader<'a> {
            data: &'a [u8],
            pos: usize,
            step: bool,
        }
        impl Read for SplitReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.step = !self.step;
                if self.step {
                    return Err(io::Error::from(io::ErrorKind::WouldBlock));
                }
                if self.pos >= self.data.len() {
                    return Ok(0);
                }
                let take = buf.len().min(3).min(self.data.len() - self.pos);
                buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
                self.pos += take;
                Ok(take)
            }
        }

        let msg = RemoteProfilerMessage::Hello(sample_hello());
        let mut wire = Vec::new();
        write_packet(&mut wire, &msg).unwrap();
        let mut src = SplitReader { data: &wire, pos: 0, step: false };
        let mut reader = PacketReader::new();
        loop {
            match reader.try_read_packet::<RemoteProfilerMessage, _>(&mut src).unwrap() {
                Some(decoded) => {
                    assert_eq!(decoded, msg);
                    break;
                }
                None => continue,
            }
        }
    }

    #[test]
    fn decode_sanitizes_non_finite_and_negative_timings() {
        let dirty = RemoteProfilerMessage::Frame(RemoteProfilerFrame {
            frame_no: 7,
            total_ms: f32::NAN,
            cpu_stages: [
                Some(1.25),
                Some(f32::INFINITY),
                Some(f32::NEG_INFINITY),
                Some(-0.5),
                Some(f32::NAN),
                None,
            ],
            counters: RemoteProfilerCounters::default(),
            gpu: RemoteGpuFrame::Ready(RemoteGpuReady {
                span_ms: Some(f64::NAN),
                sum_ms: Some(f64::INFINITY),
                envelope_ms: Some(-2.0),
                bubble_ms: Some(0.5),
                truncated: 0,
                culled: 0,
                passes: vec![
                    RemoteGpuPass {
                        label: "bad_ms_and_reversed".into(),
                        ms: Some(-1.0),
                        interval_ms: Some([3.0, 2.0]),
                        ..Default::default()
                    },
                    RemoteGpuPass {
                        label: "neg_and_nan_interval".into(),
                        ms: Some(f64::NAN),
                        interval_ms: Some([-0.1, 1.0]),
                        ..Default::default()
                    },
                    RemoteGpuPass {
                        label: "inf_interval".into(),
                        ms: Some(f64::INFINITY),
                        interval_ms: Some([0.0, f64::INFINITY]),
                        ..Default::default()
                    },
                    RemoteGpuPass {
                        label: "valid".into(),
                        ms: Some(2.5),
                        interval_ms: Some([0.0, 2.5]),
                        ..Default::default()
                    },
                ],
            }),
            memory: None,
        });
        let mut buf = Vec::new();
        write_packet(&mut buf, &dirty).unwrap();
        let RemoteProfilerMessage::Frame(clean) = read_packet(&mut Cursor::new(&buf)).unwrap() else {
            panic!("expected frame");
        };
        assert_eq!(clean.total_ms, 0.0);
        assert_eq!(clean.cpu_stages, [Some(1.25), None, None, None, None, None]);
        let RemoteGpuFrame::Ready(ready) = clean.gpu else { panic!("expected ready gpu"); };
        assert_eq!(ready.span_ms, None);
        assert_eq!(ready.sum_ms, None);
        assert_eq!(ready.envelope_ms, None);
        assert_eq!(ready.bubble_ms, Some(0.5));
        assert_eq!(ready.passes[0].ms, None);
        assert_eq!(ready.passes[0].interval_ms, None);
        assert_eq!(ready.passes[1].ms, None);
        assert_eq!(ready.passes[1].interval_ms, None);
        assert_eq!(ready.passes[2].ms, None);
        assert_eq!(ready.passes[2].interval_ms, None);
        assert_eq!(ready.passes[3].ms, Some(2.5));
        assert_eq!(ready.passes[3].interval_ms, Some([0.0, 2.5]));
    }
}
