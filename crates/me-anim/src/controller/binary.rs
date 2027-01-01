//! Binary `MEBIN02` encoding for `AnimatorController`.

use super::AnimatorController;
use rkyv::rancor::Error;

pub const MEBIN02_MAGIC: &[u8; 8] = b"MEBIN02\0";

/// Recognize a current `MEBIN02` controller binary header.
pub fn is_controller_binary(bytes: &[u8]) -> bool {
    bytes.starts_with(MEBIN02_MAGIC)
}

/// Serialize an `AnimatorController` with the current `MEBIN02` layout.
pub fn encode_controller_bin(controller: &AnimatorController) -> Result<Vec<u8>, String> {
    for state in &controller.states {
        state.validate_cartesian_motion(&controller.parameters)?;
    }
    let payload = rkyv::to_bytes::<Error>(controller).map_err(|error| error.to_string())?;
    let mut out = Vec::with_capacity(MEBIN02_MAGIC.len() + payload.len());
    out.extend_from_slice(MEBIN02_MAGIC);
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Validate and decode a `MEBIN02` controller binary.
pub fn decode_controller_bin(bytes: &[u8]) -> Result<AnimatorController, String> {
    let payload = bytes
        .strip_prefix(MEBIN02_MAGIC)
        .ok_or("missing MEBIN02 header for AnimatorController")?;
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    let payload = if payload.as_ptr().align_offset(16) == 0 {
        payload
    } else {
        aligned.extend_from_slice(payload);
        aligned.as_slice()
    };
    let controller =
        rkyv::from_bytes::<AnimatorController, Error>(payload).map_err(|error| error.to_string())?;
    for state in &controller.states {
        state.validate_cartesian_motion(&controller.parameters)?;
    }
    Ok(controller)
}
