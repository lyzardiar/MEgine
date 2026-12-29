#[cfg(any(windows, test))]
mod der;
#[cfg(windows)]
mod windows;

pub(crate) const CERTIFICATE: &[u8] = include_bytes!("../../../releases/windows/MEngine-CodeSigning.cer");

#[cfg(windows)]
const MAX_BYTES: usize = 64 * 1024;
#[cfg(windows)]
const INVALID_CMS: &str = "invalid detached SHA-256 CMS signature";

#[cfg(windows)]
pub(crate) fn verify(sums: &[u8], cms: &[u8]) -> Result<(), &'static str> {
    if sums.is_empty() || sums.len() > MAX_BYTES || cms.len() > MAX_BYTES {
        return Err("release signature input size is invalid");
    }
    der::signed_data(cms).ok_or(INVALID_CMS)?;
    windows::verify(sums, cms)
}

#[cfg(not(windows))]
pub(crate) fn verify(_sums: &[u8], _cms: &[u8]) -> Result<(), &'static str> {
    Err("release CMS verification requires Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &[u8] = include_bytes!("../../../releases/windows/mengine-v2.0.0-alpha.0/SHA256SUMS.txt");
    const CMS: &[u8] = include_bytes!("../../../releases/windows/mengine-v2.0.0-alpha.0/SHA256SUMS.txt.p7s");

    #[test]
    fn published_der_rejects_truncation_trailing_data_and_indefinite_length() {
        assert_eq!(der::signed_data(CMS), Some(()));
        for len in 0..CMS.len() {
            assert_eq!(der::signed_data(&CMS[..len]), None);
        }
        let mut trailing = CMS.to_vec();
        trailing.push(0);
        assert_eq!(der::signed_data(&trailing), None);
        let mut indefinite = CMS.to_vec();
        indefinite[1] = 0x80;
        assert_eq!(der::signed_data(&indefinite), None);
    }

    #[cfg(windows)]
    #[test]
    fn verifies_published_signature_and_rejects_tampering() {
        assert_eq!(verify(SUMS, CMS), Ok(()));
        let mut sums = SUMS.to_vec();
        sums.push(b'\n');
        assert_eq!(verify(&sums, CMS), Err(INVALID_CMS));
        let mut cms = CMS.to_vec();
        *cms.last_mut().unwrap() ^= 1;
        assert_eq!(verify(SUMS, &cms), Err(INVALID_CMS));
    }

    #[cfg(windows)]
    #[test]
    fn rejects_replacement_certificate_with_same_public_key() {
        let mut cms = CMS.to_vec();
        let start = cms.windows(CERTIFICATE.len()).position(|encoded| encoded == CERTIFICATE).unwrap();
        // Change the certificate signature while leaving the CMS signer identity and key intact.
        cms[start + CERTIFICATE.len() - 1] ^= 1;
        assert_eq!(verify(SUMS, &cms), Err(windows::UNTRUSTED_SIGNER));
    }

    #[cfg(windows)]
    #[test]
    fn rejects_oversize_signature_and_manifest() {
        let oversize = vec![0; MAX_BYTES + 1];
        assert_eq!(verify(SUMS, &oversize), Err("release signature input size is invalid"));
        assert_eq!(verify(&oversize, CMS), Err("release signature input size is invalid"));
    }

    #[cfg(not(windows))]
    #[test]
    fn rejects_verification_without_windows() {
        assert_eq!(verify(SUMS, CMS), Err("release CMS verification requires Windows"));
    }
}
