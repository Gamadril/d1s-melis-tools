//! Integer-only Bluetrum primitives; neither transform is AES or compression.

pub fn crc16(bytes: &[u8], initial: u16) -> u16 {
    let mut crc = initial;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

pub fn xor_stream(bytes: &mut [u8], mut seed: u32) {
    for byte in bytes {
        *byte ^= seed as u8;
        for _ in 0..8 {
            seed = if seed & 1 != 0 {
                (seed >> 1) ^ 0xa3000000
            } else {
                seed >> 1
            };
        }
    }
}

/// Recover the `xor_stream` seed from four stream bytes found at `offset`.
pub fn seed_from_stream(stream: [u8; 4], offset: usize) -> u32 {
    // The first three bytes are the generator state itself; by the fourth, its
    // feedback has reached the output and has to be removed.
    let mut seed = u32::from_le_bytes(stream);
    let mut feedback = [0; 4];
    xor_stream(&mut feedback, seed & 0xffffff);
    seed ^= u32::from(feedback[3]) << 24;
    for _ in 0..8 * offset {
        seed = if seed >> 31 != 0 {
            ((seed ^ 0xa3000000) << 1) | 1
        } else {
            seed << 1
        };
    }
    seed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_check_vector() {
        assert_eq!(crc16(b"123456789", 0xffff), 0x29b1);
        assert_eq!(crc16(b"", 0x1234), 0x1234);
    }

    #[test]
    fn stream_outputs_before_advancing() {
        let mut bytes = [0; 4];
        xor_stream(&mut bytes, 1);
        assert_eq!(bytes, [1, 0, 0, 0x46]);
        xor_stream(&mut bytes, 1);
        assert_eq!(bytes, [0; 4]);
    }

    #[test]
    fn seed_is_recovered_from_any_stream_offset() {
        for seed in [0, 1, 0x12345678, 0x80000001, u32::MAX] {
            let mut bytes = [0; 104];
            xor_stream(&mut bytes, seed);
            for (j, word) in bytes.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(seed_from_stream(*word, 4 * j), seed);
            }
        }
    }
}
