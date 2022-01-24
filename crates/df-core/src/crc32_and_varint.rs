use crate::error::{DfError, DfResult, ErrorCode};

/// Computes IEEE 802.3 CRC-32 checksum over raw bytes for offline tile and manifest integrity.
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320_u32 & mask);
        }
    }
    !crc
}

/// Encodes an unsigned 64-bit integer using standard Protobuf/MVT LEB128 varint wire format.
pub fn encode_varint_u64(mut val: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (val & 0x7F) as u8;
        val >>= 7;
        if val == 0 {
            out.push(byte);
            break;
        } else {
            out.push(byte | 0x80);
        }
    }
}

/// Decodes a Protobuf/MVT LEB128 unsigned varint from `bytes[offset..]`, returning `(value, next_offset)`.
pub fn decode_varint_u64(bytes: &[u8], offset: usize) -> DfResult<(u64, usize)> {
    let mut result = 0_u64;
    let mut shift = 0_u32;
    let mut pos = offset;

    while pos < bytes.len() {
        let b = bytes[pos];
        pos += 1;
        if shift >= 64 {
            return Err(DfError::new(
                ErrorCode::SerializationFailure,
                "varint overflow exceeds 64 bits",
            ));
        }
        result |= u64::from(b & 0x7F) << shift;
        if (b & 0x80) == 0 {
            return Ok((result, pos));
        }
        shift += 7;
    }

    Err(DfError::new(
        ErrorCode::SerializationFailure,
        "truncated varint buffer",
    ))
}

/// ZigZag encodes a signed integer (`i64 -> u64`) for compact delta coordinate MVT tile encoding.
pub fn zigzag_encode_i64(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

/// ZigZag decodes an unsigned wire integer back to signed `i64`.
pub fn zigzag_decode_i64(u: u64) -> i64 {
    ((u >> 1) as i64) ^ (-((u & 1) as i64))
}

/// Encodes a sequence of integer tile delta commands using ZigZag + LEB128 varints.
pub fn encode_signed_delta_stream(deltas: &[(i32, i32)]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(deltas.len() * 4);
    encode_varint_u64(deltas.len() as u64, &mut buf);
    for &(dx, dy) in deltas {
        encode_varint_u64(zigzag_encode_i64(i64::from(dx)), &mut buf);
        encode_varint_u64(zigzag_encode_i64(i64::from(dy)), &mut buf);
    }
    buf
}

/// Decodes a ZigZag + LEB128 signed coordinate delta stream back to `(dx, dy)` tuples.
pub fn decode_signed_delta_stream(buf: &[u8]) -> DfResult<Vec<(i32, i32)>> {
    let (cnt, mut pos) = decode_varint_u64(buf, 0)?;
    let n = (cnt as usize).min(100_000);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let (ux, p1) = decode_varint_u64(buf, pos)?;
        let (uy, p2) = decode_varint_u64(buf, p1)?;
        pos = p2;
        out.push((zigzag_decode_i64(ux) as i32, zigzag_decode_i64(uy) as i32));
    }
    Ok(out)
}
