//! Recover the code key, either by inverting the identified bootstrap's CRC-based
//! target-key fingerprint or from the encoded code itself.
//! Build the affine map from the CRC primitive; no customer keys are embedded.

use std::collections::HashMap;

use crate::codec::{crc16, seed_from_stream};
use crate::Result;

pub(crate) fn repeat16(value: u16) -> u32 {
    u32::from(value) | (u32::from(value) << 16)
}

pub(crate) fn fingerprint(key: u32) -> u32 {
    let [b0, b1, b2, b3] = key.to_le_bytes();
    let bytes = [b0, b1, b2, b3, b3, b2, b1, b0];
    (u32::from(crc16(&bytes[..6], 0x5555)) << 16) | u32::from(crc16(&bytes[2..], 0xaaaa))
}

pub(crate) fn recover_keys(target: u32) -> Result<[u32; 2]> {
    let zero = fingerprint(0);
    let columns: [u32; 32] = std::array::from_fn(|j| fingerprint(1 << j) ^ zero);
    // Each u64 contains 32 coefficients and an augmented right-hand bit at 32.
    let mut rows: [u64; 32] = std::array::from_fn(|i| {
        let mut row = u64::from(((target ^ zero) >> i) & 1) << 32;
        for (j, column) in columns.iter().enumerate() {
            row |= u64::from((column >> i) & 1) << j;
        }
        row
    });
    let mut pivots = Vec::new();
    for column in 0..32 {
        let Some(pivot) = (pivots.len()..32).find(|&i| rows[i] & (1 << column) != 0) else {
            continue;
        };
        let rank = pivots.len();
        rows.swap(rank, pivot);
        let row = rows[rank];
        for (i, other) in rows.iter_mut().enumerate() {
            if i != rank && *other & (1 << column) != 0 {
                *other ^= row;
            }
        }
        pivots.push(column);
    }
    if rows.iter().any(|&row| row as u32 == 0 && row >> 32 != 0) {
        return Err(format!(
            "target fingerprint {target:#010x} has no raw-key solution"
        ));
    }
    if pivots.len() != 31 {
        return Err("unsupported target-key fingerprint matrix rank".into());
    }
    let free = (0..32).find(|column| !pivots.contains(column)).unwrap();
    let mut first = 0u32;
    let mut null = 1u32 << free;
    for (row, &pivot) in rows.iter().zip(&pivots) {
        if row & (1 << 32) != 0 {
            first |= 1 << pivot;
        }
        if row & (1 << free) != 0 {
            null |= 1 << pivot;
        }
    }
    Ok([first, first ^ null])
}

/// Find the XOR base of a bank from `(stored CRC, encoded page)` pairs.
///
/// Encoded zero words are the bare XOR stream, so each one leads back to the same
/// base, while other words scatter. The result is only the best guess: the caller
/// must still check it against the page CRCs.
pub(crate) fn guess_base<'a>(pages: impl Iterator<Item = (u16, &'a [u8])>) -> Option<u32> {
    let mut votes = HashMap::<u32, usize>::new();
    for (crc, page) in pages {
        for (j, word) in page.as_chunks::<4>().0.iter().enumerate() {
            let seed = seed_from_stream(*word, 4 * j);
            *votes.entry(seed ^ u32::from(crc)).or_default() += 1;
        }
    }
    votes
        .into_iter()
        .max_by_key(|&(base, count)| (count, base))
        .map(|(base, _)| base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::xor_stream;

    #[test]
    fn base_is_guessed_from_zero_words_among_other_data() {
        let base = 0x7e3fdebf;
        let pages = [0x1234u16, 0xfedc].map(|crc| {
            let mut page: Vec<u8> = (0..512u32).map(|i| (i * i * 7 + 1) as u8).collect();
            page[300..332].fill(0);
            xor_stream(&mut page, base ^ u32::from(crc));
            (crc, page)
        });
        let pages = pages.iter().map(|(crc, page)| (*crc, page.as_slice()));
        assert_eq!(guess_base(pages), Some(base));
        assert_eq!(guess_base(std::iter::empty()), None);
    }

    #[test]
    fn independent_fingerprint_and_inverse_vectors() {
        assert_eq!(fingerprint(0), 0x05f00be0);
        let mut keys = recover_keys(0x09d4c0cc).unwrap();
        keys.sort();
        assert_eq!(keys, [0x3c990419, 0xb5910419]);
        // The notes' 0x89880000 is a transcription error: these two keys
        // actually differ by 0x89080000, which H maps to the affine zero.
        assert_eq!(keys[0] ^ keys[1], 0x89080000);
    }

    #[test]
    fn other_targets_do_not_reuse_the_reference_key() {
        for key in (0..32).map(|j| 1u32 << j).chain([0, u32::MAX, 0x12345678]) {
            let target = fingerprint(key);
            let candidates = recover_keys(target).unwrap();
            assert!(candidates.contains(&key));
            for candidate in candidates {
                assert_eq!(fingerprint(candidate), target);
            }
        }
    }

    #[test]
    fn inconsistent_fingerprints_are_rejected() {
        // At least one output-bit toggle leaves this rank-31 affine image.
        assert!((0..32).any(|j| recover_keys(0x09d4c0cc ^ (1 << j)).is_err()));
    }
}
