//! Stable asset GUIDs (`.meta` compatible), type UUIDs, and flat generational handle pools.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use slotmap::{DefaultKey, Key, KeyData, SlotMap};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

/// Persistent 128-bit asset identity compatible with `.meta` sidecar UUIDs.
#[derive(
    Clone, Copy, Default, Eq, PartialEq, Ord, PartialOrd, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct AssetGuid(pub [u8; 16]);

impl AssetGuid {
    pub const ZERO: Self = Self([0; 16]);

    #[inline]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    #[inline]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Deterministically derive a GUID from arbitrary seed bytes via BLAKE3.
    pub fn from_hash(seed: &[u8]) -> Self {
        let digest = blake3::hash(seed);
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest.as_bytes()[..16]);
        // Stamp RFC-4122 v4/variant bits so external tools recognize it as canonical UUID.
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Self(bytes)
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.0 == [0; 16]
    }
}

impl fmt::Debug for AssetGuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AssetGuid({self})")
    }
}

impl fmt::Display for AssetGuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = &self.0;
        write!(
            f,
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
            b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
        )
    }
}

#[derive(Debug, thiserror::Error)]
#[error("invalid AssetGuid hex string: `{0}`")]
pub struct ParseGuidError(String);

impl FromStr for AssetGuid {
    type Err = ParseGuidError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex: Vec<u8> = s.bytes().filter(|&b| b != b'-').collect();
        if hex.len() != 32 {
            return Err(ParseGuidError(s.to_owned()));
        }
        let mut out = [0u8; 16];
        for i in 0..16 {
            let hi = decode_nibble(hex[i * 2]).ok_or_else(|| ParseGuidError(s.to_owned()))?;
            let lo = decode_nibble(hex[i * 2 + 1]).ok_or_else(|| ParseGuidError(s.to_owned()))?;
            out[i] = (hi << 4) | lo;
        }
        Ok(Self(out))
    }
}

#[inline]
const fn decode_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Stable 128-bit reflected type identifier independent of Rust `TypeId` or struct renames.
#[derive(
    Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct TypeUuid(pub u128);

impl TypeUuid {
    #[inline]
    pub const fn from_u128(value: u128) -> Self {
        Self(value)
    }

    /// Compile-time FNV-1a 128-bit hash for stable canonical type names (e.g. `"me.core.Transform"`).
    pub const fn from_name(canonical_name: &str) -> Self {
        const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
        const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
        let bytes = canonical_name.as_bytes();
        let mut hash = OFFSET;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u128;
            hash = hash.wrapping_mul(PRIME);
            i += 1;
        }
        Self(hash)
    }
}

impl fmt::Debug for TypeUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TypeUuid(0x{:032x})", self.0)
    }
}

/// Typed generational handle backed by a compact 64-bit `slotmap::DefaultKey`.
pub struct Handle<T> {
    key: DefaultKey,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    #[inline]
    pub fn from_raw_u64(bits: u64) -> Self {
        Self {
            key: DefaultKey::from(KeyData::from_ffi(bits)),
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn to_raw_u64(self) -> u64 {
        self.key.data().as_ffi()
    }

    #[inline]
    pub fn is_null(self) -> bool {
        self.key.is_null()
    }
}

impl<T> Clone for Handle<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> PartialEq for Handle<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<T> Eq for Handle<T> {}

impl<T> Hash for Handle<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({:#x})", self.to_raw_u64())
    }
}

/// Safe, flat contiguous generational pool (O(1) insert/get/remove, zero multi-level indirection).
pub struct FlatSlotPool<T> {
    slots: SlotMap<DefaultKey, T>,
}

impl<T> Default for FlatSlotPool<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> FlatSlotPool<T> {
    pub fn new() -> Self {
        Self {
            slots: SlotMap::new(),
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: SlotMap::with_capacity(capacity),
        }
    }

    #[inline]
    pub fn insert(&mut self, value: T) -> Handle<T> {
        Handle {
            key: self.slots.insert(value),
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn insert_with_key(&mut self, f: impl FnOnce(Handle<T>) -> T) -> Handle<T> {
        let key = self.slots.insert_with_key(|k| {
            f(Handle {
                key: k,
                _marker: PhantomData,
            })
        });
        Handle {
            key,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        self.slots.get(handle.key)
    }

    #[inline]
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        self.slots.get_mut(handle.key)
    }

    #[inline]
    pub fn remove(&mut self, handle: Handle<T>) -> Option<T> {
        self.slots.remove(handle.key)
    }

    #[inline]
    pub fn contains(&self, handle: Handle<T>) -> bool {
        self.slots.contains_key(handle.key)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    #[inline]
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (Handle<T>, &T)> {
        self.slots.iter().map(|(key, v)| {
            (
                Handle {
                    key,
                    _marker: PhantomData,
                },
                v,
            )
        })
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Handle<T>, &mut T)> {
        self.slots.iter_mut().map(|(key, v)| {
            (
                Handle {
                    key,
                    _marker: PhantomData,
                },
                v,
            )
        })
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.slots.values()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.slots.values_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_guid_roundtrip() {
        let guid = AssetGuid::from_hash(b"samples/orca-bistro/bistro.glb");
        let text = guid.to_string();
        assert_eq!(text.len(), 36);
        let parsed: AssetGuid = text.parse().expect("valid uuid");
        assert_eq!(guid, parsed);
    }

    #[test]
    fn flat_slot_pool_detects_stale_handles() {
        let mut pool = FlatSlotPool::new();
        let h1 = pool.insert(42u32);
        assert_eq!(pool.get(h1), Some(&42));
        assert_eq!(pool.remove(h1), Some(42));
        assert_eq!(pool.get(h1), None);
        let h2 = pool.insert(99u32);
        assert_ne!(h1, h2);
        assert_eq!(pool.get(h1), None);
        assert_eq!(pool.get(h2), Some(&99));
    }
}
