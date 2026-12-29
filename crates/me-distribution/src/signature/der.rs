const SIGNED_DATA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x07\x02";
const DATA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x07\x01";
const SHA256: &[u8] = b"\x60\x86\x48\x01\x65\x03\x04\x02\x01";

pub(super) fn signed_data(mut der: &[u8]) -> Option<()> {
    let mut outer = take(&mut der, 0x30)?;
    if !der.is_empty() || take(&mut outer, 0x06)? != SIGNED_DATA {
        return None;
    }
    let mut explicit = take(&mut outer, 0xa0)?;
    let mut signed = take(&mut explicit, 0x30)?;
    if !outer.is_empty() || !explicit.is_empty() || !matches!(take(&mut signed, 0x02)?, [1 | 3 | 4 | 5]) {
        return None;
    }

    let mut digests = take(&mut signed, 0x31)?;
    sha256_identifier(&mut digests)?;
    let mut encap = take(&mut signed, 0x30)?;
    if !digests.is_empty() || take(&mut encap, 0x06)? != DATA || !encap.is_empty() {
        return None;
    }

    skip_optional(&mut signed, 0xa0)?; // Certificates.
    skip_optional(&mut signed, 0xa1)?; // Revocation information.
    let mut signers = take(&mut signed, 0x31)?;
    let mut signer = take(&mut signers, 0x30)?;
    if !signed.is_empty() || !signers.is_empty() {
        return None;
    }
    let sid_tag = match take(&mut signer, 0x02)? {
        [1] => 0x30, // IssuerAndSerialNumber.
        [3] => 0x80, // SubjectKeyIdentifier.
        _ => return None,
    };
    take(&mut signer, sid_tag)?;
    sha256_identifier(&mut signer)?;
    skip_optional(&mut signer, 0xa0)?; // Signed attributes.
    take(&mut signer, 0x30)?; // Signature algorithm.
    if take(&mut signer, 0x04)?.is_empty() {
        return None;
    }
    skip_optional(&mut signer, 0xa1)?; // Unsigned attributes.
    signer.is_empty().then_some(())
}

fn sha256_identifier(input: &mut &[u8]) -> Option<()> {
    let mut algorithm = take(input, 0x30)?;
    if take(&mut algorithm, 0x06)? != SHA256 {
        return None;
    }
    matches!(algorithm, [] | [0x05, 0]).then_some(())
}

fn skip_optional(input: &mut &[u8], tag: u8) -> Option<()> {
    if input.first() == Some(&tag) {
        take(input, tag)?;
    }
    Some(())
}

fn take<'a>(input: &mut &'a [u8], expected_tag: u8) -> Option<&'a [u8]> {
    let [tag, length, bytes @ ..] = *input else { return None };
    if *tag != expected_tag {
        return None;
    }
    // The input limit makes two length octets sufficient. Reject non-minimal and indefinite lengths.
    let (length, bytes) = match (*length, bytes) {
        (0..=0x7f, bytes) => (*length as usize, bytes),
        (0x81, [first, rest @ ..]) if *first >= 0x80 => (*first as usize, rest),
        (0x82, [first, second, rest @ ..]) if *first != 0 => (u16::from_be_bytes([*first, *second]) as usize, rest),
        _ => return None,
    };
    let value = bytes.get(..length)?;
    *input = &bytes[length..];
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_embedded_content_multiple_signers_and_wrong_digests() {
        let sha256 = tlv(0x30, &[&tlv(0x06, &[SHA256])]);
        let sha384 = tlv(0x30, &[&tlv(0x06, &[b"\x60\x86\x48\x01\x65\x03\x04\x02\x02"])]);
        let signer = tlv(0x30, &[&[0x02, 1, 1, 0x30, 0], &sha256, &[0x30, 0, 0x04, 1, 1]]);
        let wrong_signer = tlv(0x30, &[&[0x02, 1, 1, 0x30, 0], &sha384, &[0x30, 0, 0x04, 1, 1]]);

        assert_eq!(signed_data(&cms(&[&sha256], &[], &[&signer])), Some(()));
        assert_eq!(signed_data(&cms(&[&sha256], &[0xa0, 2, 0x04, 0], &[&signer])), None);
        assert_eq!(signed_data(&cms(&[&sha256], &[], &[&signer, &signer])), None);
        assert_eq!(signed_data(&cms(&[&sha256], &[], &[])), None);
        assert_eq!(signed_data(&cms(&[&sha256, &sha256], &[], &[&signer])), None);
        assert_eq!(signed_data(&cms(&[&sha384], &[], &[&signer])), None);
        assert_eq!(signed_data(&cms(&[&sha256], &[], &[&wrong_signer])), None);
    }

    fn cms(digests: &[&[u8]], content: &[u8], signers: &[&[u8]]) -> Vec<u8> {
        let encap = tlv(0x30, &[&tlv(0x06, &[DATA]), content]);
        let body = tlv(0x30, &[&[0x02, 1, 1], &tlv(0x31, digests), &encap, &tlv(0x31, signers)]);
        tlv(0x30, &[&tlv(0x06, &[SIGNED_DATA]), &tlv(0xa0, &[&body])])
    }

    fn tlv(tag: u8, values: &[&[u8]]) -> Vec<u8> {
        let length = values.iter().map(|value| value.len()).sum::<usize>();
        assert!(length < 128);
        let mut buffer = vec![tag, length as u8];
        for value in values {
            buffer.extend_from_slice(value);
        }
        buffer
    }
}
