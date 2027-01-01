//! 4-byte aligned POD command framing for memory-safe high-throughput bridges
//! (e.g. `me-script` JS TypedArray command rings -> Rust ECS command commit).

use bytemuck::{Pod, Zeroable};

/// Header written before every command payload. Strictly 8 bytes (4-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Pod, Zeroable)]
pub struct PodCommandHeader {
    pub opcode: u16,
    pub flags: u16,
    pub payload_bytes: u32,
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum PodFrameError {
    #[error("command buffer overflow (needed {needed} bytes, remaining {remaining})")]
    BufferFull { needed: usize, remaining: usize },
    #[error("truncated command frame at offset {offset}")]
    Truncated { offset: usize },
    #[error("payload size mismatch: expected {expected} bytes, got {actual}")]
    PayloadSizeMismatch { expected: usize, actual: usize },
}

#[inline]
const fn align4(len: usize) -> Option<usize> {
    match len.checked_add(3) {
        Some(n) => Some(n & !3),
        None => None,
    }
}

/// Writes 4-byte aligned POD commands into a pre-allocated reusable byte buffer.
pub struct PodCommandWriter<'a> {
    buf: &'a mut [u8],
    cursor: usize,
    count: u32,
}

impl<'a> PodCommandWriter<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self {
            buf,
            cursor: 0,
            count: 0,
        }
    }

    #[inline]
    pub fn bytes_written(&self) -> usize {
        self.cursor
    }

    #[inline]
    pub fn command_count(&self) -> u32 {
        self.count
    }

    #[inline]
    pub fn as_written_slice(&self) -> &[u8] {
        &self.buf[..self.cursor]
    }

    pub fn push_pod<T: Pod>(&mut self, opcode: u16, flags: u16, value: &T) -> Result<(), PodFrameError> {
        self.push_bytes(opcode, flags, bytemuck::bytes_of(value))
    }

    pub fn push_bytes(
        &mut self,
        opcode: u16,
        flags: u16,
        payload: &[u8],
    ) -> Result<(), PodFrameError> {
        let header_size = std::mem::size_of::<PodCommandHeader>();
        let remaining = self.buf.len().saturating_sub(self.cursor);
        let payload_bytes = u32::try_from(payload.len()).map_err(|_| PodFrameError::BufferFull {
            needed: usize::MAX,
            remaining,
        })?;
        let padded_payload = align4(payload.len()).ok_or(PodFrameError::BufferFull {
            needed: usize::MAX,
            remaining,
        })?;
        let needed = header_size.checked_add(padded_payload).ok_or(PodFrameError::BufferFull {
            needed: usize::MAX,
            remaining,
        })?;
        if needed > remaining {
            return Err(PodFrameError::BufferFull { needed, remaining });
        }

        let header = PodCommandHeader {
            opcode,
            flags,
            payload_bytes,
        };
        let hdr_bytes = bytemuck::bytes_of(&header);
        self.buf[self.cursor..self.cursor + header_size].copy_from_slice(hdr_bytes);
        self.cursor += header_size;

        self.buf[self.cursor..self.cursor + payload.len()].copy_from_slice(payload);
        if padded_payload > payload.len() {
            self.buf[self.cursor + payload.len()..self.cursor + padded_payload].fill(0);
        }
        self.cursor += padded_payload;
        self.count += 1;
        Ok(())
    }
}

/// Zero-allocation linear decoder for 4-byte aligned POD command buffers.
pub struct PodCommandReader<'a> {
    buf: &'a [u8],
    cursor: usize,
}

impl<'a> PodCommandReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, cursor: 0 }
    }

    #[inline]
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.cursor)
    }

    pub fn next_frame(&mut self) -> Result<Option<(PodCommandHeader, &'a [u8])>, PodFrameError> {
        if self.cursor >= self.buf.len() {
            return Ok(None);
        }
        let header_size = std::mem::size_of::<PodCommandHeader>();
        if self.remaining() < header_size {
            return Err(PodFrameError::Truncated {
                offset: self.cursor,
            });
        }
        let header: PodCommandHeader =
            bytemuck::pod_read_unaligned(&self.buf[self.cursor..self.cursor + header_size]);
        self.cursor += header_size;

        let payload_len = header.payload_bytes as usize;
        let padded = align4(payload_len).ok_or(PodFrameError::Truncated {
            offset: self.cursor,
        })?;
        if self.remaining() < padded {
            return Err(PodFrameError::Truncated {
                offset: self.cursor,
            });
        }
        let payload = &self.buf[self.cursor..self.cursor + payload_len];
        self.cursor += padded;
        Ok(Some((header, payload)))
    }

    #[inline]
    pub fn decode_pod<T: Pod>(payload: &[u8]) -> Result<T, PodFrameError> {
        let expected = std::mem::size_of::<T>();
        if payload.len() != expected {
            return Err(PodFrameError::PayloadSizeMismatch {
                expected,
                actual: payload.len(),
            });
        }
        Ok(bytemuck::pod_read_unaligned(payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
    struct SetPosCmd {
        entity_idx: u32,
        entity_gen: u32,
        xyz: [f32; 3],
    }

    #[test]
    fn pod_ring_roundtrip_aligned() {
        let mut backing = vec![0u8; 256];
        let mut writer = PodCommandWriter::new(&mut backing);
        let cmd = SetPosCmd {
            entity_idx: 7,
            entity_gen: 2,
            xyz: [1.0, 2.5, -3.0],
        };
        writer.push_pod(10, 0, &cmd).unwrap();
        writer.push_bytes(11, 1, &[9, 8, 7]).unwrap(); // non-multiple of 4 pads cleanly
        let len = writer.bytes_written();

        let mut reader = PodCommandReader::new(&backing[..len]);
        let (h1, p1) = reader.next_frame().unwrap().unwrap();
        assert_eq!(h1.opcode, 10);
        assert_eq!(PodCommandReader::decode_pod::<SetPosCmd>(p1).unwrap(), cmd);

        let (h2, p2) = reader.next_frame().unwrap().unwrap();
        assert_eq!(h2.opcode, 11);
        assert_eq!(p2, &[9, 8, 7]);
        assert!(reader.next_frame().unwrap().is_none());
    }
}
