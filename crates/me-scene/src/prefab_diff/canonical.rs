use serde::{Serialize, ser::{self, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple, SerializeTupleStruct, SerializeTupleVariant}};

use super::PrefabDiffError;

pub(super) fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, PrefabDiffError> {
    let mut bytes = Vec::new();
    value.serialize(&mut Encoder(&mut bytes))?;
    Ok(bytes)
}

struct Encoder<'a>(&'a mut Vec<u8>);

impl Encoder<'_> {
    fn byte(&mut self, marker: u8) { self.0.push(marker); }

    fn token(&mut self, marker: u8, bytes: &[u8]) {
        self.byte(marker);
        self.0.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        self.0.extend_from_slice(bytes);
    }
}

macro_rules! integers {
    ($($method:ident: $ty:ty => $tag:literal),* $(,)?) => {$(
        fn $method(self, value: $ty) -> Result<(), PrefabDiffError> {
            self.token($tag, &value.to_le_bytes());
            Ok(())
        }
    )*};
}

impl<'a, 'b> ser::Serializer for &'a mut Encoder<'b> {
    type Ok = ();
    type Error = PrefabDiffError;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = MapEncoder<'a, 'b>;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, value: bool) -> Result<(), Self::Error> { self.token(b'b', &[u8::from(value)]); Ok(()) }

    integers! {
        serialize_i8: i8 => b'c', serialize_i16: i16 => b'h', serialize_i32: i32 => b'i', serialize_i64: i64 => b'l', serialize_i128: i128 => b'n',
        serialize_u8: u8 => b'C', serialize_u16: u16 => b'H', serialize_u32: u32 => b'I', serialize_u64: u64 => b'L', serialize_u128: u128 => b'N',
    }

    fn serialize_f32(self, value: f32) -> Result<(), Self::Error> {
        if !value.is_finite() { return Err(PrefabDiffError::NonFinite); }
        self.token(b'f', &(if value == 0.0 { 0 } else { value.to_bits() }).to_le_bytes());
        Ok(())
    }

    fn serialize_f64(self, value: f64) -> Result<(), Self::Error> {
        if !value.is_finite() { return Err(PrefabDiffError::NonFinite); }
        self.token(b'd', &(if value == 0.0 { 0 } else { value.to_bits() }).to_le_bytes());
        Ok(())
    }

    fn serialize_char(self, value: char) -> Result<(), Self::Error> { self.token(b'k', &(value as u32).to_le_bytes()); Ok(()) }
    fn serialize_str(self, value: &str) -> Result<(), Self::Error> { self.token(b's', value.as_bytes()); Ok(()) }
    fn serialize_bytes(self, value: &[u8]) -> Result<(), Self::Error> { self.token(b'x', value); Ok(()) }
    fn serialize_none(self) -> Result<(), Self::Error> { self.byte(b'-'); Ok(()) }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Self::Error> { self.byte(b'+'); value.serialize(self) }
    fn serialize_unit(self) -> Result<(), Self::Error> { self.byte(b'u'); Ok(()) }

    fn serialize_unit_struct(self, name: &'static str) -> Result<(), Self::Error> { self.token(b'U', name.as_bytes()); Ok(()) }

    fn serialize_unit_variant(self, _: &'static str, _: u32, variant: &'static str) -> Result<(), Self::Error> {
        self.token(b'V', variant.as_bytes());
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, name: &'static str, value: &T) -> Result<(), Self::Error> {
        self.token(b'W', name.as_bytes());
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _: &'static str, _: u32, variant: &'static str, value: &T) -> Result<(), Self::Error> {
        self.token(b'v', variant.as_bytes());
        value.serialize(self)
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Self::Error> { self.byte(b'['); Ok(self) }
    fn serialize_tuple(self, _: usize) -> Result<Self, Self::Error> { self.byte(b'('); Ok(self) }

    fn serialize_tuple_struct(self, name: &'static str, _: usize) -> Result<Self, Self::Error> {
        self.token(b'T', name.as_bytes());
        Ok(self)
    }

    fn serialize_tuple_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Self, Self::Error> {
        self.token(b't', variant.as_bytes());
        Ok(self)
    }

    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Ok(MapEncoder { encoder: self, pairs: Vec::with_capacity(len.unwrap_or(0)), key: None })
    }

    fn serialize_struct(self, name: &'static str, _: usize) -> Result<Self, Self::Error> {
        self.token(b'R', name.as_bytes());
        Ok(self)
    }

    fn serialize_struct_variant(self, _: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Self, Self::Error> {
        self.token(b'r', variant.as_bytes());
        Ok(self)
    }
}

macro_rules! collection {
    ($trait:ident, $method:ident) => {
        impl $trait for &mut Encoder<'_> {
            type Ok = ();
            type Error = PrefabDiffError;
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Self::Error> { value.serialize(&mut **self) }
            fn end(self) -> Result<(), Self::Error> { self.byte(b']'); Ok(()) }
        }
    };
}

collection!(SerializeSeq, serialize_element);
collection!(SerializeTuple, serialize_element);
collection!(SerializeTupleStruct, serialize_field);
collection!(SerializeTupleVariant, serialize_field);

macro_rules! record {
    ($trait:ident) => {
        impl $trait for &mut Encoder<'_> {
            type Ok = ();
            type Error = PrefabDiffError;
            fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Result<(), Self::Error> {
                self.token(b':', key.as_bytes());
                value.serialize(&mut **self)
            }
            fn end(self) -> Result<(), Self::Error> { self.byte(b'}'); Ok(()) }
        }
    };
}

record!(SerializeStruct);
record!(SerializeStructVariant);

struct MapEncoder<'a, 'b> {
    encoder: &'a mut Encoder<'b>,
    pairs: Vec<(Vec<u8>, Vec<u8>)>,
    key: Option<Vec<u8>>,
}

impl SerializeMap for MapEncoder<'_, '_> {
    type Ok = ();
    type Error = PrefabDiffError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Self::Error> {
        self.key = Some(encode(key)?);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Self::Error> {
        let key = self.key.take().ok_or_else(|| PrefabDiffError::InvalidValue("map entry missing its key".into()))?;
        self.pairs.push((key, encode(value)?));
        Ok(())
    }

    fn end(mut self) -> Result<(), Self::Error> {
        self.pairs.sort_unstable();
        self.encoder.byte(b'{');
        for (key, value) in self.pairs {
            self.encoder.0.extend(key);
            self.encoder.0.extend(value);
        }
        self.encoder.byte(b'}');
        Ok(())
    }
}
