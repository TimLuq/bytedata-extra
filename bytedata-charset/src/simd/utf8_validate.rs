//! SIMD UTF-8 validation.
//!
//! This implements the "lookup" algorithm from John Keiser and Daniel Lemire,
//! *Validating UTF-8 In Less Than One Instruction Per Byte* (Software: Practice and Experience, 2021),
//! as also used by simdjson and simdutf.
//!
//! Every pair of adjacent bytes is classified through three 16-entry nibble lookup tables
//! (high nibble of the first byte, low nibble of the first byte, high nibble of the second byte).
//! AND-ing the three lookups leaves a bit set only for an error class that all three agree on.
//! The only "error" that is expected is a continuation byte following another continuation byte,
//! which is legal exactly when the byte two or three positions back is a 3- or 4-byte lead,
//! and that is checked separately.
//!
//! The SIMD functions only find how far the input is *certainly* valid; they never try to
//! locate the exact error. Once a block reports an error (or the input runs out), they back up
//! to the start of the character that straddles the block boundary and let
//! `core::str::from_utf8` produce the exact result from there.

use super::V128;

// error classes, one bit each (TOO_LARGE_1000 and OVERLONG_4 share a bit as they never overlap)

/// `11______ 0_______` or `11______ 11______`
const TOO_SHORT: u8 = 1 << 0;
/// `0_______ 10______`
const TOO_LONG: u8 = 1 << 1;
/// `11100000 100_____`
const OVERLONG_3: u8 = 1 << 2;
/// `11110100 1001____` and above
const TOO_LARGE: u8 = 1 << 3;
/// `11101101 101_____`
const SURROGATE: u8 = 1 << 4;
/// `1100000_ 10______`
const OVERLONG_2: u8 = 1 << 5;
/// `11110101 1000____` and above
const TOO_LARGE_1000: u8 = 1 << 6;
/// `11110000 1000____`
const OVERLONG_4: u8 = 1 << 6;
/// `10______ 10______`
const TWO_CONTS: u8 = 1 << 7;
/// error classes that do not depend on the low nibble of the first byte
const CARRY: u8 = TOO_SHORT | TOO_LONG | TWO_CONTS;

/// Indexed by the high nibble of the first byte.
pub(super) static BYTE_1_HIGH: [u8; 16] = [
    // 0_______ ________ <ASCII in byte 1>
    TOO_LONG,
    TOO_LONG,
    TOO_LONG,
    TOO_LONG,
    TOO_LONG,
    TOO_LONG,
    TOO_LONG,
    TOO_LONG,
    // 10______ ________ <continuation in byte 1>
    TWO_CONTS,
    TWO_CONTS,
    TWO_CONTS,
    TWO_CONTS,
    // 1100____ ________ <two byte lead in byte 1>
    TOO_SHORT | OVERLONG_2,
    // 1101____ ________ <two byte lead in byte 1>
    TOO_SHORT,
    // 1110____ ________ <three byte lead in byte 1>
    TOO_SHORT | OVERLONG_3 | SURROGATE,
    // 1111____ ________ <four+ byte lead in byte 1>
    TOO_SHORT | TOO_LARGE | TOO_LARGE_1000 | OVERLONG_4,
];

/// Indexed by the low nibble of the first byte.
pub(super) static BYTE_1_LOW: [u8; 16] = [
    // ____0000 ________
    CARRY | OVERLONG_3 | OVERLONG_2 | OVERLONG_4,
    // ____0001 ________
    CARRY | OVERLONG_2,
    // ____001_ ________
    CARRY,
    CARRY,
    // ____0100 ________
    CARRY | TOO_LARGE,
    // ____0101 ________
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    // ____011_ ________
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    // ____1___ ________
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    // ____1101 ________
    CARRY | TOO_LARGE | TOO_LARGE_1000 | SURROGATE,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
    CARRY | TOO_LARGE | TOO_LARGE_1000,
];

/// Indexed by the high nibble of the second byte.
pub(super) static BYTE_2_HIGH: [u8; 16] = [
    // ________ 0_______ <ASCII in byte 2>
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    // ________ 1000____
    TOO_LONG | OVERLONG_2 | TWO_CONTS | OVERLONG_3 | TOO_LARGE_1000 | OVERLONG_4,
    // ________ 1001____
    TOO_LONG | OVERLONG_2 | TWO_CONTS | OVERLONG_3 | TOO_LARGE,
    // ________ 101_____
    TOO_LONG | OVERLONG_2 | TWO_CONTS | SURROGATE | TOO_LARGE,
    TOO_LONG | OVERLONG_2 | TWO_CONTS | SURROGATE | TOO_LARGE,
    // ________ 11______ <lead in byte 2>
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
    TOO_SHORT,
];

#[cfg(all(feature = "java", feature = "alloc"))]
/// [`BYTE_2_HIGH`] without the surrogate class, to validate UTF-8 that may contain
/// UTF-16 surrogates encoded as 3-byte sequences, as Modified UTF-8 (and CESU-8) do.
pub(super) static BYTE_2_HIGH_SURROGATES: [u8; 16] = {
    let mut table = [0_u8; 16];
    let mut i = 0;
    while i < 16 {
        table[i] = BYTE_2_HIGH[i] & !SURROGATE;
        i += 1;
    }
    table
};

/// The last three bytes of a block may not be leads of sequences longer than the remaining bytes.
/// Saturating-subtracting this from a block leaves a non-zero byte for every such lead.
/// Used by the shortcuts over all-ASCII blocks.
pub(super) static INCOMPLETE_MAX: [u8; 64] = {
    let mut max = [0xFF_u8; 64];
    max[61] = 0xF0 - 1;
    max[62] = 0xE0 - 1;
    max[63] = 0xC0 - 1;
    max
};

/// Start of the character containing the byte just before `pos`.
///
/// Everything before the returned index is known-valid UTF-8 when every byte pair
/// ending before `pos` has been checked without errors.
#[inline]
pub(super) const fn resume_point(bytes: &[u8], pos: usize) -> usize {
    if pos == 0 {
        return 0;
    }
    let limit = pos.saturating_sub(4);
    let mut start = pos - 1;
    // at most three continuation bytes can precede a character boundary in valid data
    while start > limit && bytes[start] & 0xC0 == 0x80 {
        start -= 1;
    }
    start
}

/// Returns `n` such that `bytes[..n]` is valid UTF-8 and ends on a character boundary, 16 bytes at a time.
#[cfg_attr(
    not(any(test, all(target_arch = "aarch64", target_endian = "little"))),
    expect(dead_code, reason = "only used on aarch64 and in the tests")
)]
#[inline(always)]
pub(super) unsafe fn valid_prefix_generic<V: V128>(bytes: &[u8]) -> usize {
    valid_prefix_generic_with::<V>(bytes, &BYTE_2_HIGH)
}

/// [`valid_prefix_generic`] with the given table for the high nibble of the second byte,
/// such as [`BYTE_2_HIGH_SURROGATES`].
#[cfg_attr(
    not(any(test, all(target_arch = "aarch64", target_endian = "little"))),
    expect(dead_code, reason = "only used on aarch64 and in the tests")
)]
#[inline(always)]
pub(super) unsafe fn valid_prefix_generic_with<V: V128>(
    bytes: &[u8],
    byte_2_high_table: &[u8; 16],
) -> usize {
    let byte_1_high = V::load(BYTE_1_HIGH.as_ptr());
    let byte_1_low = V::load(BYTE_1_LOW.as_ptr());
    let byte_2_high = V::load(byte_2_high_table.as_ptr());
    let low_nibble = V::splat8(0x0F);
    let high_bit = V::splat8(0x80);
    // `0xE0 - 0x80` and `0xF0 - 0x80`: only bytes >= 0xE0 (resp. >= 0xF0) keep their high bit when subtracted
    let third_byte_min = V::splat8(0x60);
    let fourth_byte_min = V::splat8(0x70);

    let incomplete_max = V::load(INCOMPLETE_MAX[48..].as_ptr());

    // The error flags of the 16 bytes of `input`, given the 16 bytes before them.
    let check = |prev_input: V, input: V| -> V {
        let prev1 = input.prev1(prev_input);
        let prev2 = input.prev2(prev_input);
        let prev3 = input.prev3(prev_input);
        let b1h = V::lookup16(byte_1_high, prev1.shr4_8());
        let b1l = V::lookup16(byte_1_low, prev1.and(low_nibble));
        let b2h = V::lookup16(byte_2_high, input.shr4_8());
        let special = b1h.and(b1l).and(b2h);
        // continuation bytes that are required by a 3- or 4-byte lead
        let must_continue = prev2
            .subs8(third_byte_min)
            .or(prev3.subs8(fourth_byte_min))
            .and(high_bit);
        must_continue.xor(special)
    };
    // The resume point for the first error flag in `error` of the block at `at`.
    let first_error = |error: V, at: usize| -> usize {
        // errors are flagged on the last byte of an offending byte pair, so everything
        // before the character containing the byte preceding the first flag is valid
        let clean = error.eq8(V::zero()).high_bits();
        resume_point(bytes, at + (!clean).trailing_zeros() as usize)
    };

    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut prev_input = V::zero();
    let mut pos = 0;
    // 64 bytes at a time. Only a group that is ASCII as a whole skips the check: that branch is
    // predictable both for (mostly) pure ASCII and for mixed text, where a single block being ASCII
    // is a coin flip. Every block of other groups is checked, with a single branch for the group.
    while pos + 64 <= len {
        let in0 = V::load(ptr.add(pos));
        let in1 = V::load(ptr.add(pos + 16));
        let in2 = V::load(ptr.add(pos + 32));
        let in3 = V::load(ptr.add(pos + 48));
        if in0.or(in1).or(in2.or(in3)).any_high_bit() {
            let err0 = check(prev_input, in0);
            let err1 = check(in0, in1);
            let err2 = check(in1, in2);
            let err3 = check(in2, in3);
            if err0.or(err1).or(err2.or(err3)).any() {
                for (i, err) in [err0, err1, err2, err3].into_iter().enumerate() {
                    if err.any() {
                        return first_error(err, pos + 16 * i);
                    }
                }
            }
        } else if prev_input.subs8(incomplete_max).any() {
            // all ASCII: only a sequence left unfinished by the previous group can be an error
            return resume_point(bytes, pos);
        } else {
            // all ASCII and nothing unfinished
        }
        prev_input = in3;
        pos += 64;
    }
    while pos + 16 <= len {
        let input = V::load(ptr.add(pos));
        let error = check(prev_input, input);
        if error.any() {
            return first_error(error, pos);
        }
        prev_input = input;
        pos += 16;
    }
    resume_point(bytes, pos)
}

/// Returns an index `n` such that `bytes[..n]` is known to be valid UTF-8 ending on a character boundary,
/// using the widest SIMD implementation available. Returns `0` when there is none.
#[inline]
pub(crate) fn utf8_valid_start(bytes: &[u8]) -> usize {
    #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
    if bytes.len() >= 64 && super::utf8_x86::has_avx512bw() {
        // SAFETY: avx512bw (and thereby avx512f) has been detected.
        return unsafe { super::utf8_x86::valid_prefix_avx512bw(bytes) };
    }

    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if bytes.len() >= 32 && is_x86_feature_detected!("avx2") {
        // SAFETY: avx2 has been detected.
        return unsafe { super::utf8_x86::valid_prefix_avx2(bytes) };
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if bytes.len() >= 16 {
        // SAFETY: NEON is always available on aarch64.
        return unsafe { valid_prefix_generic::<super::aarch64::Neon>(bytes) };
    }

    let _: &[u8] = bytes;
    0
}

#[cfg(all(feature = "java", feature = "alloc"))]
/// Like [`utf8_valid_start`], but UTF-16 surrogates encoded as 3-byte sequences are accepted as well.
#[inline]
pub(crate) fn utf8_valid_start_surrogates(bytes: &[u8]) -> usize {
    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if bytes.len() >= 32 && is_x86_feature_detected!("avx2") {
        // SAFETY: avx2 has been detected.
        return unsafe { super::utf8_x86::valid_prefix_surrogates_avx2(bytes) };
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if bytes.len() >= 16 {
        // SAFETY: NEON is always available on aarch64.
        return unsafe {
            valid_prefix_generic_with::<super::aarch64::Neon>(bytes, &BYTE_2_HIGH_SURROGATES)
        };
    }

    let _: &[u8] = bytes;
    0
}
