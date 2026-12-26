//! Reads the CRX3 container header (the format Chrome uses for packed extensions).
//! Layout: "Cr24", version (u32 LE, 3), header length (u32 LE), protobuf header, then the zip.
//! This reader only splits the file. It does not verify signatures yet, so the caller must refuse
//! to install a .crx until `verify_signatures` exists and passes.

use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum CrxError {
    TooShort,
    BadMagic,
    UnsupportedVersion(u32),
    HeaderTooLong,
    BadProtobuf,
}

impl fmt::Display for CrxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CrxError::TooShort => write!(f, "file is too short to be a CRX"),
            CrxError::BadMagic => write!(f, "not a CRX file (bad magic)"),
            CrxError::UnsupportedVersion(v) => write!(f, "CRX version {v} is not supported (only 3)"),
            CrxError::HeaderTooLong => write!(f, "CRX header runs past the end of the file"),
            CrxError::BadProtobuf => write!(f, "CRX header is not valid protobuf"),
        }
    }
}

/// The parts of a CRX3 file needed to check it and to unpack it.
#[derive(Debug, PartialEq, Eq)]
pub struct CrxParts<'a> {
    /// Each signer's public key (DER SubjectPublicKeyInfo) with its signature, in file order.
    pub proofs: Vec<(Vec<u8>, Vec<u8>)>,
    /// Bytes the signatures cover, "signed_header_data" from the header.
    pub signed_header_data: Vec<u8>,
    /// The zip archive that follows the header.
    pub zip: &'a [u8],
}

const MAGIC: &[u8; 4] = b"Cr24";
const FIELD_SHA256_WITH_RSA: u64 = 2;
const FIELD_SHA256_WITH_ECDSA: u64 = 3;
const FIELD_SIGNED_HEADER_DATA: u64 = 10000;

pub fn parse_crx3(file: &[u8]) -> Result<CrxParts<'_>, CrxError> {
    if file.len() < 12 {
        return Err(CrxError::TooShort);
    }
    if &file[0..4] != MAGIC {
        return Err(CrxError::BadMagic);
    }
    let version = u32::from_le_bytes([file[4], file[5], file[6], file[7]]);
    if version != 3 {
        return Err(CrxError::UnsupportedVersion(version));
    }
    let header_len = u32::from_le_bytes([file[8], file[9], file[10], file[11]]) as usize;
    let header_end = 12usize.checked_add(header_len).ok_or(CrxError::HeaderTooLong)?;
    if header_end > file.len() {
        return Err(CrxError::HeaderTooLong);
    }
    let header = &file[12..header_end];

    let mut proofs = Vec::new();
    let mut signed_header_data = Vec::new();
    let mut pos = 0usize;
    while pos < header.len() {
        let (tag, next) = read_varint(header, pos)?;
        pos = next;
        let field = tag >> 3;
        let wire = tag & 7;
        if wire != 2 {
            // Every field we read is length-delimited. Anything else is skipped below.
            pos = skip_field(header, pos, wire)?;
            continue;
        }
        let (len, next) = read_varint(header, pos)?;
        let end = next.checked_add(len as usize).ok_or(CrxError::BadProtobuf)?;
        if end > header.len() {
            return Err(CrxError::BadProtobuf);
        }
        let body = &header[next..end];
        match field {
            FIELD_SHA256_WITH_RSA | FIELD_SHA256_WITH_ECDSA => proofs.push(parse_proof(body)?),
            FIELD_SIGNED_HEADER_DATA => signed_header_data = body.to_vec(),
            _ => {}
        }
        pos = end;
    }

    Ok(CrxParts { proofs, signed_header_data, zip: &file[header_end..] })
}

fn parse_proof(body: &[u8]) -> Result<(Vec<u8>, Vec<u8>), CrxError> {
    let mut key = Vec::new();
    let mut sig = Vec::new();
    let mut pos = 0usize;
    while pos < body.len() {
        let (tag, next) = read_varint(body, pos)?;
        pos = next;
        if tag & 7 != 2 {
            pos = skip_field(body, pos, tag & 7)?;
            continue;
        }
        let (len, next) = read_varint(body, pos)?;
        let end = next.checked_add(len as usize).ok_or(CrxError::BadProtobuf)?;
        if end > body.len() {
            return Err(CrxError::BadProtobuf);
        }
        match tag >> 3 {
            1 => key = body[next..end].to_vec(),
            2 => sig = body[next..end].to_vec(),
            _ => {}
        }
        pos = end;
    }
    Ok((key, sig))
}

fn read_varint(buf: &[u8], mut pos: usize) -> Result<(u64, usize), CrxError> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *buf.get(pos).ok_or(CrxError::BadProtobuf)?;
        pos += 1;
        value |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Ok((value, pos));
        }
    }
    Err(CrxError::BadProtobuf)
}

fn skip_field(buf: &[u8], pos: usize, wire: u64) -> Result<usize, CrxError> {
    match wire {
        0 => read_varint(buf, pos).map(|(_, p)| p),
        1 => pos.checked_add(8).filter(|&p| p <= buf.len()).ok_or(CrxError::BadProtobuf),
        5 => pos.checked_add(4).filter(|&p| p <= buf.len()).ok_or(CrxError::BadProtobuf),
        _ => Err(CrxError::BadProtobuf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }

    fn field(num: u64, body: &[u8]) -> Vec<u8> {
        let mut out = varint((num << 3) | 2);
        out.extend(varint(body.len() as u64));
        out.extend_from_slice(body);
        out
    }

    fn crx(header: &[u8], zip: &[u8]) -> Vec<u8> {
        let mut out = b"Cr24".to_vec();
        out.extend(3u32.to_le_bytes());
        out.extend((header.len() as u32).to_le_bytes());
        out.extend_from_slice(header);
        out.extend_from_slice(zip);
        out
    }

    #[test]
    fn splits_header_proofs_and_zip() {
        let mut proof = field(1, b"PUBKEY");
        proof.extend(field(2, b"SIG"));
        let mut header = field(FIELD_SHA256_WITH_ECDSA, &proof);
        header.extend(field(FIELD_SIGNED_HEADER_DATA, b"SIGNED"));
        let file = crx(&header, b"PK\x03\x04zip");
        let parts = parse_crx3(&file).unwrap();
        assert_eq!(parts.proofs, vec![(b"PUBKEY".to_vec(), b"SIG".to_vec())]);
        assert_eq!(parts.signed_header_data, b"SIGNED");
        assert_eq!(parts.zip, b"PK\x03\x04zip");
    }

    #[test]
    fn rejects_bad_magic_version_and_length() {
        let mut bad_magic = crx(&[], b"");
        bad_magic[0] = b'X';
        assert_eq!(parse_crx3(&bad_magic), Err(CrxError::BadMagic));

        let mut v2 = crx(&[], b"");
        v2[4] = 2;
        assert_eq!(parse_crx3(&v2), Err(CrxError::UnsupportedVersion(2)));

        let mut long = crx(&[], b"");
        long[8] = 0xff;
        assert_eq!(parse_crx3(&long), Err(CrxError::HeaderTooLong));

        assert_eq!(parse_crx3(b"Cr24"), Err(CrxError::TooShort));
    }

    #[test]
    fn truncated_protobuf_is_an_error_not_a_panic() {
        // Field 2, length 50, but only 3 bytes follow.
        let header = [varint(2 << 3 | 2), varint(50), vec![1, 2, 3]].concat();
        assert_eq!(parse_crx3(&crx(&header, b"")), Err(CrxError::BadProtobuf));
    }
}
