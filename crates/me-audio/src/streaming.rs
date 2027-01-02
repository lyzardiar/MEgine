//! One decoder worker, fixed-size decoder batches and a generation-safe SPSC PCM pool.
use crate::{AudioError, PlaybackState, decoder::Decoder, render_sound::Shared, residency::{AudioFileClip, Clip}};
use kira::Frame;
use me_asset::AudioLoadType;
use std::sync::{Arc, Mutex, PoisonError, atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::{Acquire, Relaxed, Release}}};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const STREAM_CHUNK_FRAMES: usize = 4_096;
pub const STREAM_RING_CAPACITY_FRAMES: usize = 16_384;
pub const STREAM_READAHEAD_BYTES: usize = 65_536;
pub const STREAM_VOICE_LIMIT: usize = 8;
pub const STREAM_SLOT_BUDGET_BYTES: usize = 524_288;
pub const STREAM_POOL_BUDGET_BYTES: usize = STREAM_SLOT_BUDGET_BYTES * STREAM_VOICE_LIMIT;
pub const COMPRESSED_SLOT_BUDGET_BYTES: usize = STREAM_SLOT_BUDGET_BYTES - STREAM_READAHEAD_BYTES;
const RING_MASK: usize = STREAM_RING_CAPACITY_FRAMES - 1;
const RING_BYTES: usize = STREAM_RING_CAPACITY_FRAMES * size_of::<Frame>();
const GENERATION_STEP: u64 = 1 << 44;
const POSITION_MASK: u64 = GENERATION_STEP - 1;

pub(crate) fn pack(frame: Frame) -> u64 {
    u64::from(frame.left.to_bits()) | (u64::from(frame.right.to_bits()) << 32)
}

pub(crate) fn unpack(bits: u64) -> Frame {
    Frame::new(f32::from_bits(bits as u32), f32::from_bits((bits >> 32) as u32))
}

struct Ring {
    pcm: Box<[AtomicU64]>,
    read: AtomicU64,
    write: AtomicU64,
}

impl Ring {
    fn new() -> Self {
        Self { pcm: (0..STREAM_RING_CAPACITY_FRAMES).map(|_| AtomicU64::new(0)).collect(), read: AtomicU64::new(0), write: AtomicU64::new(0) }
    }

    fn reset(&self) -> u64 {
        let generation = (self.write.load(Relaxed) & !POSITION_MASK).wrapping_add(GENERATION_STEP);
        self.write.store(generation, Release);
        self.read.store(generation, Release);
        generation
    }

    fn push(&self, frames: &[Frame]) {
        let write = self.write.load(Relaxed);
        for (index, frame) in frames.iter().enumerate() {
            self.pcm[(write as usize + index) & RING_MASK].store(pack(*frame), Relaxed);
        }
        self.write.store(write + frames.len() as u64, Release);
    }

    fn available(&self) -> usize {
        let write = self.write.load(Acquire);
        let read = self.read.load(Acquire);
        if (write & !POSITION_MASK) != (read & !POSITION_MASK) || write < read {
            return 0;
        }
        ((write - read) as usize).min(STREAM_RING_CAPACITY_FRAMES)
    }
}

pub(crate) struct StreamReader {
    ring: Arc<Ring>,
    generation: u64,
    next: u64,
}

impl StreamReader {
    pub fn available(&self) -> usize {
        let write = self.ring.write.load(Acquire);
        if write & !POSITION_MASK != self.generation || write < self.next { return 0; }
        ((write - self.next) as usize).min(STREAM_RING_CAPACITY_FRAMES)
    }

    pub fn peek(&self, offset: usize) -> Frame {
        unpack(self.ring.pcm[(self.next as usize + offset) & RING_MASK].load(Relaxed))
    }

    /// A retired sound can never update the current generation's consumer cursor.
    pub fn consume(&mut self, count: usize) -> bool {
        let next = self.next.saturating_add(count as u64);
        if (next & !POSITION_MASK) != self.generation { return false; }
        if self.ring.read.compare_exchange(self.next, next, Release, Relaxed).is_err() { return false; }
        self.next = next;
        true
    }
}

struct Producer {
    decoder: Option<Decoder>,
    ring: Arc<Ring>,
    shared: Arc<Shared>,
    scratch: Box<[Frame]>,
    cursor: u64,
    end: u64,
    total: u64,
    loop_start: Option<u64>,
    seam: Option<(Frame, usize)>,
    previous: Option<Frame>,
    tiny_loop: Option<Box<[Frame]>>,
    clip_id: String,
    error: Option<AudioError>,
}

impl Producer {
    fn pump(&mut self, prewarm: bool, session_step: bool) {
        let stepping = session_step && self.shared.session_suspended.load(Acquire);
        if self.decoder.is_none() || (!prewarm && !stepping && self.shared.state() != PlaybackState::Playing)
            || STREAM_RING_CAPACITY_FRAMES.saturating_sub(self.ring.available()) < STREAM_CHUNK_FRAMES { return; }
        let window = if prewarm { STREAM_CHUNK_FRAMES.min(self.total as usize) } else { STREAM_CHUNK_FRAMES };
        let count = if self.loop_start.is_some() { window } else { window.min((self.end - self.cursor) as usize) };
        let mut filled = 0;
        while filled < count {
            let size = (count - filled).min((self.end - self.cursor) as usize);
            let frames = &mut self.scratch[filled..filled + size];
            let repeated = self.tiny_loop.as_ref().zip(self.loop_start).filter(|(_, start)| self.cursor >= *start);
            let decoded = if let Some((cached, start)) = repeated {
                let offset = (self.cursor - start) as usize;
                frames.copy_from_slice(&cached[offset..offset + size]);
                Ok(())
            } else {
                self.decoder.as_mut().unwrap().read(self.cursor, frames)
            };
            if let Err(reason) = decoded {
                self.error = Some(AudioError::StreamDecodeFailed { clip_id: self.clip_id.clone(), frame_offset: self.cursor, reason });
                self.decoder = None;
                self.shared.corrupted.store(true, Release);
                return;
            }
            if self.tiny_loop.is_none() && self.loop_start == Some(self.cursor) && size <= 64 && self.cursor + size as u64 == self.end {
                self.tiny_loop = Some(Box::from(&*frames));
            }
            if let Some((previous, offset)) = &mut self.seam {
                if *offset == 0 && (frames[0].left - previous.left).abs().max((frames[0].right - previous.right).abs()) <= 0.02 {
                    *offset = 32;
                }
                for frame in frames.iter_mut().take(32 - *offset) {
                    *offset += 1;
                    let ratio = *offset as f32 / 32.0;
                    *frame = *previous * (1.0 - ratio) + *frame * ratio;
                }
                if *offset == 32 { self.seam = None; }
            }
            self.previous = frames.last().copied();
            filled += size;
            self.cursor += size as u64;
            if self.cursor == self.end {
                if let Some(start) = self.loop_start {
                    self.cursor = start;
                    self.seam = self.previous.map(|last| (last, 0));
                }
            }
        }
        self.ring.push(&self.scratch[..filled]);
        if self.loop_start.is_none() && self.cursor == self.end {
            self.shared.eof.store(true, Release);
            self.decoder = None;
        }
    }
}

type Slot = Arc<Mutex<Producer>>;

pub(crate) struct StreamLease {
    index: usize,
    slot: Slot,
    load_type: AudioLoadType,
    pub bytes_read: Arc<AtomicU64>,
}

impl StreamLease {
    pub fn codec_bytes(&self) -> usize { self.slot.lock().unwrap_or_else(PoisonError::into_inner).decoder.as_ref().map_or(0, Decoder::reserved_codec_bytes) }
    pub fn error(&self) -> Option<AudioError> { self.slot.lock().unwrap_or_else(PoisonError::into_inner).error.clone() }
    pub fn pause_barrier(&self) { drop(self.slot.lock().unwrap_or_else(PoisonError::into_inner)); }
    pub fn buffered_frames(&self) -> usize { self.slot.lock().unwrap_or_else(PoisonError::into_inner).ring.available() }
    pub fn reserved_bytes(&self) -> usize {
        if self.load_type == AudioLoadType::Streaming { STREAM_SLOT_BUDGET_BYTES } else { COMPRESSED_SLOT_BUDGET_BYTES }
    }
}

struct Worker {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

pub(crate) struct StreamPool {
    rings: [Option<Arc<Ring>>; STREAM_VOICE_LIMIT],
    slots: Arc<Mutex<[Option<Slot>; STREAM_VOICE_LIMIT]>>,
    active_count: Arc<AtomicUsize>,
    worker: Option<Worker>,
    pub(crate) read_trace: Option<crate::residency::StreamReadTrace>,
}

impl Default for StreamPool {
    fn default() -> Self {
        Self { rings: Default::default(), slots: Default::default(), active_count: Arc::new(AtomicUsize::new(0)), worker: None, read_trace: None }
    }
}

impl StreamPool {
    pub fn open(&mut self, clip: &Clip, shared: Arc<Shared>, cursor: u64, region: Option<[u64; 2]>, reads: Arc<AtomicU64>, files: Arc<AtomicU64>) -> Result<(StreamLease, StreamReader), AudioError> {
        let Clip::File(file, bytes) = clip else { unreachable!() };
        let index = self.slots.lock().unwrap_or_else(PoisonError::into_inner).iter().position(Option::is_none).ok_or(AudioError::VoiceLimitExceeded { pool: "streaming", active: STREAM_VOICE_LIMIT, limit: STREAM_VOICE_LIMIT })?;
        let bytes_read = Arc::new(AtomicU64::new(0));
        let decoder = Decoder::open(file, bytes.clone(), reads, files, bytes_read.clone(), self.read_trace.clone())?;
        self.insert(index, file, decoder, shared, cursor, region, bytes_read)
    }

    fn insert(&mut self, index: usize, file: &AudioFileClip, decoder: Decoder, shared: Arc<Shared>, cursor: u64, region: Option<[u64; 2]>, bytes_read: Arc<AtomicU64>) -> Result<(StreamLease, StreamReader), AudioError> {
        let ring = self.rings[index].get_or_insert_with(|| Arc::new(Ring::new())).clone();
        let generation = ring.reset();
        let mut producer = Producer {
            decoder: Some(decoder), ring: ring.clone(), shared, scratch: vec![Frame::ZERO; STREAM_CHUNK_FRAMES].into_boxed_slice(),
            cursor, end: region.map_or(file.header.total_frames, |r| r[1]), total: file.header.total_frames, loop_start: region.map(|r| r[0]),
            seam: None, previous: None, tiny_loop: None, clip_id: file.header.guid.to_string(), error: None,
        };
        producer.pump(true, false);
        if let Some(error) = producer.error.take() { return Err(error); }
        let slot = Arc::new(Mutex::new(producer));
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)[index] = Some(slot.clone());
        self.active_count.fetch_add(1, Release);
        if let Some(worker) = &self.worker { worker.thread.thread().unpark(); }
        let lease = StreamLease { index, slot, load_type: file.header.load_type, bytes_read };
        Ok((lease, StreamReader { ring, generation, next: generation }))
    }

    pub fn close(&mut self, lease: StreamLease) {
        let prev = self.slots.lock().unwrap_or_else(PoisonError::into_inner)[lease.index].take();
        if prev.is_some() {
            self.active_count.fetch_sub(1, Release);
        }
        let mut producer = lease.slot.lock().unwrap_or_else(PoisonError::into_inner);
        producer.decoder = None;
        producer.scratch = Box::new([]);
        producer.tiny_loop = None;
    }

    pub fn active(&self) -> usize { self.active_count.load(Acquire) }

    pub fn ring_bytes(&self) -> usize { self.rings.iter().flatten().count() * RING_BYTES }

    pub fn pump(&self) { self.pump_slots(false); }

    pub fn pump_for_session_step(&self) { self.pump_slots(true); }

    fn pump_slots(&self, session_step: bool) {
        if self.active_count.load(Acquire) == 0 {
            return;
        }
        let slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner).clone();
        for slot in slots.into_iter().flatten() { slot.lock().unwrap_or_else(PoisonError::into_inner).pump(false, session_step); }
    }

    pub fn start_worker(&mut self) -> std::io::Result<()> {
        if self.worker.is_some() { return Ok(()); }
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let slots = self.slots.clone();
        let active_count = self.active_count.clone();
        let thread = thread::Builder::new().name("me-audio-stream".into()).spawn(move || {
            while !stop_thread.load(Acquire) {
                if active_count.load(Acquire) != 0 {
                    let snapshot = slots.lock().unwrap_or_else(PoisonError::into_inner).clone();
                    for slot in snapshot.into_iter().flatten() { slot.lock().unwrap_or_else(PoisonError::into_inner).pump(false, false); }
                }
                thread::park_timeout(Duration::from_millis(2));
            }
        })?;
        self.worker = Some(Worker { stop, thread });
        Ok(())
    }

    pub fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.stop.store(true, Release);
            worker.thread.thread().unpark();
            let _ = worker.thread.join();
        }
    }
}

impl Drop for StreamPool {
    fn drop(&mut self) { self.stop_worker(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_reset_and_available_never_underflow_across_generations() {
        let ring = Arc::new(Ring::new());
        let old_reader = StreamReader { ring: ring.clone(), generation: 0, next: 0 };

        // Simulate mismatched generations observed mid-reset in both directions.
        ring.write.store(16, Release);
        ring.read.store(GENERATION_STEP, Release);
        assert_eq!(ring.available(), 0);
        assert_eq!(STREAM_RING_CAPACITY_FRAMES - ring.available(), STREAM_RING_CAPACITY_FRAMES);

        ring.write.store(GENERATION_STEP, Release);
        ring.read.store(16, Release);
        assert_eq!(ring.available(), 0);
        assert_eq!(old_reader.available(), 0);

        // Concurrent resets + pushes vs. available checks.
        let stop = Arc::new(AtomicBool::new(false));
        let reader_ring = ring.clone();
        let reader_stop = stop.clone();
        let reader = thread::spawn(move || {
            while !reader_stop.load(Relaxed) {
                let avail = reader_ring.available();
                assert!(avail <= STREAM_RING_CAPACITY_FRAMES);
                let _ = STREAM_RING_CAPACITY_FRAMES - avail;
            }
        });
        let chunk = [Frame::ZERO; 16];
        for _ in 0..5_000 {
            let generation = ring.reset();
            ring.push(&chunk);
            let avail = ring.available();
            assert!(avail <= STREAM_RING_CAPACITY_FRAMES);
            assert_eq!(ring.write.load(Acquire) & !POSITION_MASK, generation);
        }
        stop.store(true, Relaxed);
        reader.join().unwrap();
    }
}
