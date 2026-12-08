//! Decoding ASCII-compatible single-byte code pages to UTF-8.
//!
//! Bytes are mapped to UTF-16 code units through two 128-entry byte tables (the low and high bytes of the
//! code units of the bytes `0x80..=0xFF`), 16 bytes at a time, and then encoded as UTF-8 by the
//! same vectorized encoder as is used for UTF-16.

#![cfg_attr(
    not(any(feature = "ascii7-compat", test)),
    expect(dead_code, reason = "only used by the ASCII-compatible code pages")
)]

use core::mem::MaybeUninit;

use super::V128;
use super::utf16::store_utf8_bmp8;

/// Lookup tables for the upper half of an ASCII-compatible single-byte code page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SingleByteTables {
    /// Low bytes of the code units of `0x80..=0xFF`; together with `high` zero for an unmapped byte.
    low: [u8; 128],
    /// High bytes of the code units of `0x80..=0xFF`.
    high: [u8; 128],
    /// Whether all characters are in the BMP, which the vectorized path requires.
    bmp: bool,
}

impl SingleByteTables {
    /// Build the tables for the characters of the bytes `0x80..=0xFF`, with `'\0'` for unmapped bytes.
    #[must_use]
    pub(crate) const fn new(chars: &[char; 128]) -> Self {
        let mut low = [0_u8; 128];
        let mut high = [0_u8; 128];
        let mut bmp = true;
        let mut i = 0;
        while i < 128 {
            let cp = chars[i] as u32;
            if cp > 0xFFFF {
                bmp = false;
            }
            low[i] = cp as u8;
            high[i] = (cp >> 8) as u8;
            i += 1;
        }
        Self { low, high, bmp }
    }
}

/// Scalar decoding until the input ends, an unmapped byte is found or the output has less than 4 bytes left.
unsafe fn decode_scalar(
    chars: &[char; 128],
    input: &[u8],
    out: *mut u8,
    cap: usize,
) -> (usize, usize) {
    let mut written = 0;
    for (i, &byte) in input.iter().enumerate() {
        if cap - written < 4 {
            return (i, written);
        }
        if byte < 0x80 {
            out.add(written).write(byte);
            written += 1;
            continue;
        }
        let ch = chars[usize::from(byte & 0x7F)];
        if ch == '\0' {
            return (i, written);
        }
        let mut buf = [0_u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        core::ptr::copy_nonoverlapping(encoded.as_ptr(), out.add(written), encoded.len());
        written += encoded.len();
    }
    (input.len(), written)
}

/// Vectorized decoding, see [`decode_single_byte`]. May stop early, leaving the rest to the scalar code.
#[inline(always)]
pub(super) unsafe fn decode_generic<V: V128>(
    tables: &SingleByteTables,
    chars: &[char; 128],
    input: &[u8],
    out: *mut u8,
    cap: usize,
) -> (usize, usize) {
    let mut low = [V::zero(); 8];
    let mut high = [V::zero(); 8];
    let mut t = 0;
    while t < 8 {
        low[t] = V::load(tables.low.as_ptr().add(16 * t));
        high[t] = V::load(tables.high.as_ptr().add(16 * t));
        t += 1;
    }
    let ptr = input.as_ptr();
    let len = input.len();
    let zero = V::zero();
    let mut i = 0;
    let mut w = 0;
    while i + 16 <= len && cap - w >= 64 {
        let bytes = V::load(ptr.add(i));
        let high_bits = bytes.high_bits();
        // clearing the lowest set bit twice leaves nothing when at most 2 bits are set
        let rest_bits = high_bits & high_bits.wrapping_sub(1);
        if rest_bits & rest_bits.wrapping_sub(1) != 0 {
            // mostly other characters
            let upper = bytes.ge8(0x80);
            let idx = bytes.and(V::splat8(0x7F));
            let unit_low = V::lookup128(&low, idx);
            let unit_high = V::lookup128(&high, idx);
            if upper.and(unit_low.or(unit_high).eq8(zero)).any() {
                // an unmapped byte: leave it to the scalar code
                break;
            }
            let unit_low = upper.select(unit_low, bytes);
            let unit_high = upper.and(unit_high);
            w += store_utf8_bmp8(V::zip_lo8(unit_low, unit_high), out.add(w));
            w += store_utf8_bmp8(V::zip_hi8(unit_low, unit_high), out.add(w));
            i += 16;
            continue;
        }
        if high_bits == 0 {
            bytes.store(out.add(w));
            i += 16;
            w += 16;
            // long runs of ASCII 64 bytes at a time
            while i + 64 <= len && cap - w >= 128 {
                let blocks = [
                    V::load(ptr.add(i)),
                    V::load(ptr.add(i + 16)),
                    V::load(ptr.add(i + 32)),
                    V::load(ptr.add(i + 48)),
                ];
                let [b0, b1, b2, b3] = blocks;
                if b0.or(b1).or(b2.or(b3)).any_high_bit() {
                    break;
                }
                b0.store(out.add(w));
                b1.store(out.add(w + 16));
                b2.store(out.add(w + 32));
                b3.store(out.add(w + 48));
                i += 64;
                w += 64;
            }
            continue;
        }
        // one or two other characters, as in mostly ASCII text: copy the ASCII before the first of them,
        // and convert that one character
        bytes.store(out.add(w));
        let ascii = high_bits.trailing_zeros() as usize;
        i += ascii;
        w += ascii;
        let ch = *chars.get_unchecked(usize::from(*ptr.add(i) & 0x7F));
        if ch == '\0' {
            // an unmapped byte: leave it to the scalar code
            break;
        }
        let mut buf = [0_u8; 4];
        let encoded_len = ch.encode_utf8(&mut buf).len();
        out.add(w).cast::<[u8; 4]>().write_unaligned(buf);
        i += 1;
        w += encoded_len;
    }
    (i, w)
}

/// Decode bytes of an ASCII-compatible single-byte code page to UTF-8,
/// given its tables and the characters of the bytes `0x80..=0xFF` they were built from.
///
/// Returns `(consumed, written)` in bytes. Decoding stops at the end of the input,
/// at an unmapped byte, or when the output has less than 4 bytes left.
#[inline]
pub(crate) fn decode_single_byte(
    tables: &SingleByteTables,
    chars: &[char; 128],
    input: &[u8],
    out: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    let cap = out.len();
    let out = out.as_mut_ptr().cast::<u8>();
    #[cfg_attr(
        not(any(
            all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"),
            all(target_arch = "aarch64", target_endian = "little")
        )),
        expect(unused_mut, reason = "only mutated with SIMD support")
    )]
    let (mut consumed, mut written) = (0, 0);

    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if tables.bmp && input.len() >= 16 && is_x86_feature_detected!("avx2") {
        /// AVX2 instantiation.
        #[target_feature(enable = "avx2")]
        unsafe fn run(
            tables: &SingleByteTables,
            chars: &[char; 128],
            input: &[u8],
            out: *mut u8,
            cap: usize,
        ) -> (usize, usize) {
            decode_generic::<super::x86::Sse>(tables, chars, input, out, cap)
        }
        // SAFETY: avx2 has been detected, and `out` is valid for `cap` bytes.
        (consumed, written) = unsafe { run(tables, chars, input, out, cap) };
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if tables.bmp && input.len() >= 16 {
        // SAFETY: NEON is always available on aarch64, and `out` is valid for `cap` bytes.
        (consumed, written) =
            unsafe { decode_generic::<super::aarch64::Neon>(tables, chars, input, out, cap) };
    }

    // SAFETY: `consumed <= input.len()`, and `out` is valid for `cap - written` more bytes.
    let (rest_consumed, rest_written) = unsafe {
        decode_scalar(
            chars,
            input.get_unchecked(consumed..),
            out.add(written),
            cap - written,
        )
    };
    (consumed + rest_consumed, written + rest_written)
}
