//! UTF-16 to UTF-8 transcoding with AVX-512 VBMI2, 32 code units at a time.
//!
//! Every code unit is expanded to a `u32` lane holding its 1 to 3 UTF-8 bytes, with the bytes it does not
//! produce cleared, and `vpcompressb` packs the bytes that are kept. Unlike the 128-bit version no shuffle
//! tables are needed, and every block of 32 code units takes the same path, whatever characters it mixes.
//!
//! Surrogate pairs are split over their two lanes as in [`super::utf16::store_utf8_pairs8`]:
//! the high surrogate produces the first 2 bytes of the character and the low surrogate the last 2.

use core::arch::x86_64::{
    __m512i, __mmask32, __mmask64, _mm256_storeu_si256, _mm512_add_epi16, _mm512_and_si512,
    _mm512_cmpeq_epi16_mask, _mm512_cmplt_epu16_mask,
    _mm512_cvtepi16_epi8, _mm512_loadu_si512, _mm512_permutex2var_epi16,
    _mm512_mask_mov_epi16, _mm512_maskz_compress_epi8, _mm512_maskz_mov_epi16,
    _mm512_movepi8_mask, _mm512_or_si512, _mm512_permutexvar_epi16, _mm512_set1_epi16,
    _mm512_shldi_epi16, _mm512_slli_epi16, _mm512_srli_epi16,
    _mm512_storeu_si512,
};

/// Lane `i` takes the code unit of lane `i - 1` (lane 0 its own).
static PREVIOUS: [u16; 32] = {
    let mut idx = [0; 32];
    let mut i = 1;
    while i < 32 {
        #[expect(clippy::cast_possible_truncation)]
        let prev = (i - 1) as u16;
        idx[i] = prev;
        i += 1;
    }
    idx
};

/// `vpermt2w` indexes giving `u32` lanes `[a[k], b[k]]` for `k` in `0..16` and in `16..32`.
static INTERLEAVE: [[u16; 32]; 2] = {
    let mut idx = [[0; 32]; 2];
    let mut k = 0;
    while k < 32 {
        #[expect(clippy::cast_possible_truncation)]
        let unit = k as u16;
        idx[k / 16][(k % 16) * 2] = unit;
        idx[k / 16][(k % 16) * 2 + 1] = unit + 32;
        k += 1;
    }
    idx
};

/// Whether [`utf16_to_utf8_avx512`] may be used.
#[inline]
pub(crate) fn has_avx512vbmi2() -> bool {
    is_x86_feature_detected!("avx512vbmi2")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("popcnt")
}

/// All `u16` lanes set to `value`.
#[inline(always)]
#[expect(clippy::cast_possible_wrap)]
unsafe fn splat(value: u16) -> __m512i {
    _mm512_set1_epi16(value as i16)
}

/// Store the bytes of the `u32` lanes of `bytes` that have their high bit set, and the lowest byte of each lane,
/// at `out`, returning their number. 64 bytes are written.
#[inline(always)]
unsafe fn store_kept(bytes: __m512i, out: *mut u8) -> usize {
    /// The lowest byte of every `u32` lane.
    const FIRST: __mmask64 = 0x1111_1111_1111_1111;
    let keep = _mm512_movepi8_mask(bytes) | FIRST;
    _mm512_storeu_si512(out.cast(), _mm512_maskz_compress_epi8(keep, bytes));
    keep.count_ones() as usize
}

/// Transcode UTF-16 code units, given as bytes in the given endianness, to UTF-8, see [`super::utf16_to_utf8`].
///
/// Handles whole blocks of 32 code units only, and stops at a lone surrogate (after transcoding a few scalar
/// characters around it), returning `(consumed, written)` in bytes for the other code to go on from.
///
/// ## Safety
///
/// AVX-512 VBMI2, AVX-512BW and POPCNT must be available, and `out` must be valid for `cap` bytes.
#[target_feature(enable = "avx512f,avx512bw,avx512vbmi2,popcnt")]
pub(crate) unsafe fn utf16_to_utf8_avx512(
    input: &[u8],
    big_endian: bool,
    out: *mut u8,
    cap: usize,
) -> (usize, usize) {
    let ptr = input.as_ptr();
    let len = input.len() & !1;
    let previous = _mm512_loadu_si512(PREVIOUS.as_ptr().cast());
    let interleave0 = _mm512_loadu_si512(INTERLEAVE[0].as_ptr().cast());
    let interleave1 = _mm512_loadu_si512(INTERLEAVE[1].as_ptr().cast());
    let mut i = 0;
    let mut w = 0;
    // a block produces at most 96 bytes, and the second of its two stores writes 64 bytes from up to 48 bytes in
    while i + 64 <= len && cap - w >= 112 {
        let mut units = _mm512_loadu_si512(ptr.add(i).cast());
        if big_endian {
            // rotate every lane by 8 bits
            units = _mm512_shldi_epi16::<8>(units, units);
        }
        let ascii: __mmask32 = _mm512_cmplt_epu16_mask(units, splat(0x80));
        if ascii == u32::MAX {
            _mm256_storeu_si256(out.add(w).cast(), _mm512_cvtepi16_epi8(units));
            i += 64;
            w += 32;
            continue;
        }
        let two = _mm512_cmplt_epu16_mask(units, splat(0x800));
        if two == u32::MAX {
            // 1 or 2 bytes per code unit, in place in the `u16` lanes
            let lead2 = _mm512_or_si512(_mm512_srli_epi16::<6>(units), splat(0xC0));
            let last = _mm512_or_si512(_mm512_and_si512(units, splat(0x3F)), splat(0x80));
            let pairs = _mm512_mask_mov_epi16(
                _mm512_or_si512(lead2, _mm512_slli_epi16::<8>(last)),
                ascii,
                units,
            );
            /// The lowest byte of every `u16` lane.
            const FIRST: __mmask64 = 0x5555_5555_5555_5555;
            let keep = _mm512_movepi8_mask(pairs) | FIRST;
            _mm512_storeu_si512(out.add(w).cast(), _mm512_maskz_compress_epi8(keep, pairs));
            i += 64;
            w += keep.count_ones() as usize;
            continue;
        }
        let last = _mm512_or_si512(_mm512_and_si512(units, splat(0x3F)), splat(0x80));
        let shifted6 = _mm512_srli_epi16::<6>(units);
        let lead2 = _mm512_or_si512(shifted6, splat(0xC0));
        let lead3 = _mm512_or_si512(_mm512_srli_epi16::<12>(units), splat(0xE0));
        let middle3 = _mm512_or_si512(_mm512_and_si512(shifted6, splat(0x3F)), splat(0x80));
        let mut first = _mm512_mask_mov_epi16(lead3, two, lead2);
        first = _mm512_mask_mov_epi16(first, ascii, units);
        // the bytes after the first are all `>= 0x80`, and cleared where the lane produces fewer bytes
        let mut second = _mm512_mask_mov_epi16(middle3, two, last);
        second = _mm512_maskz_mov_epi16(!ascii, second);
        let mut third = _mm512_maskz_mov_epi16(!two, last);

        let surrogates =
            _mm512_cmpeq_epi16_mask(_mm512_and_si512(units, splat(0xF800)), splat(0xD800));
        let mut split = 0;
        if surrogates != 0 {
            let high =
                _mm512_cmpeq_epi16_mask(_mm512_and_si512(units, splat(0xFC00)), splat(0xD800));
            let low = surrogates & !high;
            // every low surrogate follows a high surrogate, and every high surrogate is followed by a low
            // surrogate, except one in the last lane that is left for the next block
            if low != high << 1_u32 {
                let (consumed, written, done) = super::utf16::utf16_to_utf8_scalar(
                    input.get_unchecked(i..),
                    big_endian,
                    out.add(w),
                    cap - w,
                    SCALAR_RUN,
                );
                i += consumed;
                w += written;
                if !done {
                    break;
                }
                continue;
            }
            split = (high >> 31_u32) as usize;
            // the high surrogate: `cp >> 10` is its low 10 bits plus `0x40`
            let plane = _mm512_add_epi16(_mm512_and_si512(units, splat(0x3FF)), splat(0x40));
            let pair0 = _mm512_or_si512(_mm512_srli_epi16::<8>(plane), splat(0xF0));
            let pair1 = _mm512_or_si512(
                _mm512_and_si512(_mm512_srli_epi16::<2>(plane), splat(0x3F)),
                splat(0x80),
            );
            // the low surrogate takes 2 bits from the high surrogate in the lane before
            let before = _mm512_permutexvar_epi16(previous, units);
            let pair2 = _mm512_or_si512(
                _mm512_or_si512(
                    _mm512_slli_epi16::<4>(_mm512_and_si512(before, splat(0x03))),
                    _mm512_and_si512(shifted6, splat(0x0F)),
                ),
                splat(0x80),
            );
            first = _mm512_mask_mov_epi16(first, high, pair0);
            first = _mm512_mask_mov_epi16(first, low, pair2);
            second = _mm512_mask_mov_epi16(second, high, pair1);
            second = _mm512_mask_mov_epi16(second, low, last);
            third = _mm512_maskz_mov_epi16(!surrogates, third);
        }
        let first_two = _mm512_or_si512(first, _mm512_slli_epi16::<8>(second));
        // `u32` lanes `[first, second, third, 0]`
        let bytes0 = _mm512_permutex2var_epi16(first_two, interleave0, third);
        let bytes1 = _mm512_permutex2var_epi16(first_two, interleave1, third);
        let len0 = store_kept(bytes0, out.add(w));
        let len1 = store_kept(bytes1, out.add(w + len0));
        // a high surrogate in the last lane produced 2 bytes at the end, which are dropped
        w += len0 + len1 - (split << 1_u8);
        i += 64 - (split << 1_u8);
    }
    (i, w)
}

/// Bytes handled by the scalar code at a lone surrogate before trying the vectorized code again.
const SCALAR_RUN: usize = 64;
