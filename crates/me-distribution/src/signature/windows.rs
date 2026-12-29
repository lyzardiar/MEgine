use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::slice;

use windows_sys::Win32::Security::Cryptography::{CERT_CONTEXT, CMSG_DETACHED_FLAG, CMSG_SIGNED, CMSG_SIGNER_COUNT_PARAM, CMSG_TYPE_PARAM, CRYPT_VERIFY_MESSAGE_PARA, CertFreeCertificateContext, CryptMsgClose, CryptMsgGetParam, CryptMsgOpenToDecode, CryptMsgUpdate, CryptVerifyDetachedMessageSignature, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING};

use super::{CERTIFICATE, INVALID_CMS};

pub(super) const UNTRUSTED_SIGNER: &str = "release signer does not match the pinned certificate";
const ENCODING: u32 = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;

pub(super) fn verify(sums: &[u8], cms: &[u8]) -> Result<(), &'static str> {
    if !Message::has_one_signer(cms) {
        return Err(INVALID_CMS);
    }
    let parameters = CRYPT_VERIFY_MESSAGE_PARA {
        cbSize: size_of::<CRYPT_VERIFY_MESSAGE_PARA>() as u32,
        dwMsgAndCertEncodingType: ENCODING,
        ..Default::default()
    };
    let mut signer = Certificate(null_mut());
    let parts = [sums.as_ptr()];
    let lengths = [sums.len() as u32];
    // Input slices and parameters stay live throughout the call; the context belongs to signer.
    let valid = unsafe { CryptVerifyDetachedMessageSignature(&parameters, 0, cms.as_ptr(), cms.len() as u32, 1, parts.as_ptr(), lengths.as_ptr(), &mut signer.0) };
    if valid == 0 {
        return Err(INVALID_CMS);
    }
    if !signer.matches_pin() {
        return Err(UNTRUSTED_SIGNER);
    }
    Ok(())
}

struct Message(*mut c_void);

impl Message {
    fn has_one_signer(cms: &[u8]) -> bool {
        // No streaming callback, external provider, or recipient data is required.
        let message = Self(unsafe { CryptMsgOpenToDecode(ENCODING, CMSG_DETACHED_FLAG, 0, 0, null(), null()) });
        // The CMS slice remains valid for the entire update call. Its length was bounded at entry.
        !message.0.is_null() && unsafe { CryptMsgUpdate(message.0, cms.as_ptr(), cms.len() as u32, 1) } != 0
            && message.param(CMSG_TYPE_PARAM) == Some(CMSG_SIGNED) && message.param(CMSG_SIGNER_COUNT_PARAM) == Some(1)
    }

    fn param(&self, param: u32) -> Option<u32> {
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // The selected parameters are DWORDs. Provide the address and exact capacity of value.
        let ok = unsafe { CryptMsgGetParam(self.0, param, 0, (&mut value as *mut u32).cast(), &mut size) };
        (ok != 0 && size == size_of::<u32>() as u32).then_some(value)
    }
}

impl Drop for Message {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // This handle is owned by the wrapper and closed once.
            unsafe { CryptMsgClose(self.0) };
        }
    }
}

struct Certificate(*mut CERT_CONTEXT);

impl Certificate {
    fn matches_pin(&self) -> bool {
        // The context and its encoded certificate remain valid while the owning wrapper is live.
        let Some(cert) = (unsafe { self.0.as_ref() }) else { return false };
        if cert.pbCertEncoded.is_null() || cert.cbCertEncoded as usize != CERTIFICATE.len() {
            return false;
        }
        let bytes = unsafe { slice::from_raw_parts(cert.pbCertEncoded, CERTIFICATE.len()) };
        bytes == CERTIFICATE
    }
}

impl Drop for Certificate {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // CryptVerifyDetachedMessageSignature transfers this context to the caller.
            unsafe { CertFreeCertificateContext(self.0) };
        }
    }
}
