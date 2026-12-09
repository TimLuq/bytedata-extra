//! UTF-8 validation with 256-bit AVX2 and 512-bit AVX-512 vectors.
//!
//! See [`super::utf8_validate`] for a description of the algorithm.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

#[cfg(all(feature = "java", feature = "alloc"))]
use super::utf8_validate::BYTE_2_HIGH_SURROGATES;
use super::utf8_validate::{BYTE_1_HIGH, BYTE_1_LOW, BYTE_2_HIGH, INCOMPLETE_MAX, resume_point};

/// Returns `n` such that `bytes[..n]` is valid UTF-8 and ends on a character boundary.
///
/// ## Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn valid_prefix_avx2(bytes: &[u8]) -> usize {
    // SAFETY: guaranteed by the caller.
    unsafe { valid_prefix_avx2_with(bytes, &BYTE_2_HIGH) }
}

#[cfg(all(feature = "java", feature = "alloc"))]
/// Like [`valid_prefix_avx2`], but UTF-16 surrogates encoded as 3-byte sequences are accepted as well.
///
/// ## Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn valid_prefix_surrogates_avx2(bytes: &[u8]) -> usize {
    // SAFETY: guaranteed by the caller.
    unsafe { valid_prefix_avx2_with(bytes, &BYTE_2_HIGH_SURROGATES) }
}

/// [`valid_prefix_avx2`] with the given table for the high nibble of the second byte.
///
/// ## Safety
///
/// The CPU must support AVX2.
#[inline]
#[target_feature(enable = "avx2")]
#[expect(clippy::cast_ptr_alignment)]
unsafe fn valid_prefix_avx2_with(bytes: &[u8], byte_2_high_table: &[u8; 16]) -> usize {
    use arch::{
        __m128i, __m256i, _mm_loadu_si128, _mm256_alignr_epi8, _mm256_and_si256,
        _mm256_broadcastsi128_si256, _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8,
        _mm256_or_si256, _mm256_permute2x128_si256, _mm256_set1_epi8, _mm256_setzero_si256,
        _mm256_shuffle_epi8, _mm256_srli_epi16, _mm256_subs_epu8, _mm256_testz_si256,
        _mm256_xor_si256,
    };

    #[inline]
    #[target_feature(enable = "avx2")]
    fn table(tbl: &[u8; 16]) -> __m256i {
        // SAFETY: `tbl` is 16 readable bytes.
        let lane = unsafe { _mm_loadu_si128(tbl.as_ptr().cast::<__m128i>()) };
        _mm256_broadcastsi128_si256(lane)
    }

    let byte_1_high = table(&BYTE_1_HIGH);
    let byte_1_low = table(&BYTE_1_LOW);
    let byte_2_high = table(byte_2_high_table);
    let low_nibble = _mm256_set1_epi8(0x0F);
    #[expect(clippy::cast_possible_wrap)]
    let high_bit = _mm256_set1_epi8(0x80_u8 as i8);
    // `0xE0 - 0x80` and `0xF0 - 0x80`: only bytes >= 0xE0 (resp. >= 0xF0) keep their high bit when subtracted
    let third_byte_min = _mm256_set1_epi8(0x60_i8);
    let fourth_byte_min = _mm256_set1_epi8(0x70_i8);

    // SAFETY: `INCOMPLETE_MAX[32..]` is 32 readable bytes.
    let incomplete_max =
        unsafe { _mm256_loadu_si256(INCOMPLETE_MAX[32..].as_ptr().cast::<__m256i>()) };

    // The error flags of the 32 bytes of `input`, given the 32 bytes before them.
    let check = |prev_input: __m256i, input: __m256i| -> __m256i {
        // the previous 1, 2 and 3 bytes for every position
        let carry = _mm256_permute2x128_si256(prev_input, input, 0x21);
        let prev1 = _mm256_alignr_epi8(input, carry, 15);
        let prev2 = _mm256_alignr_epi8(input, carry, 14);
        let prev3 = _mm256_alignr_epi8(input, carry, 13);

        let b1h = _mm256_shuffle_epi8(
            byte_1_high,
            _mm256_and_si256(_mm256_srli_epi16(prev1, 4), low_nibble),
        );
        let b1l = _mm256_shuffle_epi8(byte_1_low, _mm256_and_si256(prev1, low_nibble));
        let b2h = _mm256_shuffle_epi8(
            byte_2_high,
            _mm256_and_si256(_mm256_srli_epi16(input, 4), low_nibble),
        );
        let special = _mm256_and_si256(_mm256_and_si256(b1h, b1l), b2h);

        // continuation bytes that are required by a 3- or 4-byte lead
        let must_continue = _mm256_and_si256(
            _mm256_or_si256(
                _mm256_subs_epu8(prev2, third_byte_min),
                _mm256_subs_epu8(prev3, fourth_byte_min),
            ),
            high_bit,
        );
        _mm256_xor_si256(must_continue, special)
    };
    // The resume point for the first error flag in `error` of the block at `at`.
    let first_error = |error: __m256i, at: usize| -> usize {
        // errors are flagged on the last byte of an offending byte pair, so everything
        // before the character containing the byte preceding the first flag is valid
        #[expect(clippy::cast_sign_loss)]
        let clean = _mm256_movemask_epi8(_mm256_cmpeq_epi8(error, _mm256_setzero_si256())) as u32;
        resume_point(bytes, at + (!clean).trailing_zeros() as usize)
    };

    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut prev_input = _mm256_setzero_si256();
    let mut pos = 0;
    // 128 bytes at a time. Only a group that is ASCII as a whole skips the check: that branch is
    // predictable both for (mostly) pure ASCII and for mixed text, where a single block being ASCII
    // is a coin flip. Every block of other groups is checked, with a single branch for the group.
    while pos + 128 <= len {
        // SAFETY: `pos + 128 <= len`.
        let [in0, in1, in2, in3] = unsafe {
            let at = ptr.wrapping_add(pos).cast::<__m256i>();
            [
                _mm256_loadu_si256(at),
                _mm256_loadu_si256(at.wrapping_add(1)),
                _mm256_loadu_si256(at.wrapping_add(2)),
                _mm256_loadu_si256(at.wrapping_add(3)),
            ]
        };
        let any = _mm256_or_si256(_mm256_or_si256(in0, in1), _mm256_or_si256(in2, in3));
        if _mm256_movemask_epi8(any) == 0_i32 {
            // all ASCII: only a sequence left unfinished by the previous group can be an error
            let incomplete = _mm256_subs_epu8(prev_input, incomplete_max);
            if _mm256_testz_si256(incomplete, incomplete) == 0_i32 {
                return resume_point(bytes, pos);
            }
        } else {
            let err0 = check(prev_input, in0);
            let err1 = check(in0, in1);
            let err2 = check(in1, in2);
            let err3 = check(in2, in3);
            let error = _mm256_or_si256(_mm256_or_si256(err0, err1), _mm256_or_si256(err2, err3));
            if _mm256_testz_si256(error, error) == 0_i32 {
                for (i, err) in [err0, err1, err2, err3].into_iter().enumerate() {
                    if _mm256_testz_si256(err, err) == 0_i32 {
                        return first_error(err, pos + 32 * i);
                    }
                }
            }
        }
        prev_input = in3;
        pos += 128;
    }
    while pos + 32 <= len {
        // SAFETY: `pos + 32 <= len`.
        let input = unsafe { _mm256_loadu_si256(ptr.wrapping_add(pos).cast::<__m256i>()) };
        let error = check(prev_input, input);
        if _mm256_testz_si256(error, error) == 0_i32 {
            return first_error(error, pos);
        }
        prev_input = input;
        pos += 32;
    }
    resume_point(bytes, pos)
}

/// Cached runtime detection of AVX-512BW.
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[inline]
pub(crate) fn has_avx512bw() -> bool {
    is_x86_feature_detected!("avx512bw")
}

/// Returns `n` such that `bytes[..n]` is valid UTF-8 and ends on a character boundary.
///
/// ## Safety
///
/// The CPU must support AVX-512F and AVX-512BW.
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[target_feature(enable = "avx512bw", enable = "avx512f")]
#[expect(clippy::cast_ptr_alignment)]
pub(crate) unsafe fn valid_prefix_avx512bw(bytes: &[u8]) -> usize {
    use arch::{
        __m128i, __m512i, _mm_loadu_si128, _mm512_alignr_epi8, _mm512_and_si512,
        _mm512_broadcast_i32x4, _mm512_cmpgt_epu8_mask, _mm512_loadu_si512, _mm512_movepi8_mask,
        _mm512_or_si512, _mm512_permutex2var_epi64, _mm512_set_epi64, _mm512_set1_epi8,
        _mm512_setzero_si512, _mm512_shuffle_epi8, _mm512_srli_epi16, _mm512_subs_epu8,
        _mm512_test_epi8_mask, _mm512_test_epi64_mask, _mm512_xor_si512,
    };

    #[inline]
    #[target_feature(enable = "avx512bw", enable = "avx512f")]
    fn table(tbl: &[u8; 16]) -> __m512i {
        // SAFETY: `tbl` is 16 readable bytes.
        let lane = unsafe { _mm_loadu_si128(tbl.as_ptr().cast::<__m128i>()) };
        _mm512_broadcast_i32x4(lane)
    }

    let byte_1_high = table(&BYTE_1_HIGH);
    let byte_1_low = table(&BYTE_1_LOW);
    let byte_2_high = table(&BYTE_2_HIGH);
    let low_nibble = _mm512_set1_epi8(0x0F);
    #[expect(clippy::cast_possible_wrap)]
    let high_bit = _mm512_set1_epi8(0x80_u8 as i8);
    // `0xE0 - 0x80` and `0xF0 - 0x80`: only bytes >= 0xE0 (resp. >= 0xF0) keep their high bit when subtracted
    let third_byte_min = _mm512_set1_epi8(0x60_i8);
    let fourth_byte_min = _mm512_set1_epi8(0x70_i8);
    // SAFETY: `INCOMPLETE_MAX` is 64 readable bytes.
    let incomplete_max = unsafe { _mm512_loadu_si512(INCOMPLETE_MAX.as_ptr().cast::<__m512i>()) };
    // qwords 6 and 7 of the previous block followed by qwords 0 to 5 of the current block,
    // i.e. the current block moved up by one 128-bit lane
    let lane_shift = _mm512_set_epi64(13, 12, 11, 10, 9, 8, 7, 6);

    // The error flags of the 64 bytes of `input`, given the 64 bytes before them.
    let check = |prev_input: __m512i, input: __m512i| -> __m512i {
        // the previous 1, 2 and 3 bytes for every position
        let carry = _mm512_permutex2var_epi64(prev_input, lane_shift, input);
        let prev1 = _mm512_alignr_epi8(input, carry, 15);
        let prev2 = _mm512_alignr_epi8(input, carry, 14);
        let prev3 = _mm512_alignr_epi8(input, carry, 13);

        let b1h = _mm512_shuffle_epi8(
            byte_1_high,
            _mm512_and_si512(_mm512_srli_epi16(prev1, 4), low_nibble),
        );
        let b1l = _mm512_shuffle_epi8(byte_1_low, _mm512_and_si512(prev1, low_nibble));
        let b2h = _mm512_shuffle_epi8(
            byte_2_high,
            _mm512_and_si512(_mm512_srli_epi16(input, 4), low_nibble),
        );
        let special = _mm512_and_si512(_mm512_and_si512(b1h, b1l), b2h);

        // continuation bytes that are required by a 3- or 4-byte lead
        let must_continue = _mm512_and_si512(
            _mm512_or_si512(
                _mm512_subs_epu8(prev2, third_byte_min),
                _mm512_subs_epu8(prev3, fourth_byte_min),
            ),
            high_bit,
        );
        _mm512_xor_si512(must_continue, special)
    };
    // The resume point for the first error flag in `error` of the block at `at`.
    let first_error = |error: __m512i, at: usize| -> usize {
        // everything before the character containing the byte before the first flag is valid
        let flagged = _mm512_test_epi8_mask(error, error);
        resume_point(bytes, at + flagged.trailing_zeros() as usize)
    };
    // whether a sequence is left unfinished at the end of `prev_input`, which is a byte above its maximum
    let incomplete = |prev_input: __m512i| _mm512_cmpgt_epu8_mask(prev_input, incomplete_max) != 0;

    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut prev_input = _mm512_setzero_si512();
    let mut pos = 0;
    // 128 bytes at a time with one branch for an all-ASCII group and one for errors: a branch per block makes pure
    // ASCII a third slower, while groups of 256 bytes are rarely all ASCII in mostly ASCII text.
    while pos + 128 <= len {
        // SAFETY: `pos + 128 <= len`.
        let [in0, in1] = unsafe {
            let at = ptr.wrapping_add(pos).cast::<__m512i>();
            [
                _mm512_loadu_si512(at),
                _mm512_loadu_si512(at.wrapping_add(1)),
            ]
        };
        if _mm512_movepi8_mask(_mm512_or_si512(in0, in1)) == 0 {
            // all ASCII: only a sequence left unfinished at the end of the previous group can be an error
            if incomplete(prev_input) {
                return resume_point(bytes, pos);
            }
        } else {
            let err0 = check(prev_input, in0);
            let err1 = check(in0, in1);
            let error = _mm512_or_si512(err0, err1);
            if _mm512_test_epi64_mask(error, error) != 0 {
                if _mm512_test_epi64_mask(err0, err0) != 0 {
                    return first_error(err0, pos);
                }
                return first_error(err1, pos + 64);
            }
        }
        prev_input = in1;
        pos += 128;
    }
    while pos + 64 <= len {
        // SAFETY: `pos + 64 <= len`.
        let input = unsafe { _mm512_loadu_si512(ptr.wrapping_add(pos).cast::<__m512i>()) };
        if _mm512_movepi8_mask(input) == 0 {
            if incomplete(prev_input) {
                return resume_point(bytes, pos);
            }
        } else {
            let error = check(prev_input, input);
            if _mm512_test_epi64_mask(error, error) != 0 {
                return first_error(error, pos);
            }
        }
        prev_input = input;
        pos += 64;
    }
    // SAFETY: AVX-512BW implies AVX2.
    unsafe { finish_avx512bw(bytes, pos) }
}

/// Finish [`valid_prefix_avx512bw`] after the whole blocks: everything before `pos` has been checked.
///
/// ## Safety
///
/// The CPU must support AVX2.
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[inline]
unsafe fn finish_avx512bw(bytes: &[u8], pos: usize) -> usize {
    if bytes.len() - pos >= 32 {
        // finish the tail with AVX2, seeded from a character boundary
        let start = resume_point(bytes, pos);
        // SAFETY: `start <= len`.
        #[cfg(feature = "avx")]
        let tail = unsafe { bytes.get_unchecked(start..) };
        // SAFETY: guaranteed by the caller.
        #[cfg(feature = "avx")]
        return start + unsafe { valid_prefix_avx2(tail) };
        #[cfg(not(feature = "avx"))]
        return start;
    }
    resume_point(bytes, pos)
}
