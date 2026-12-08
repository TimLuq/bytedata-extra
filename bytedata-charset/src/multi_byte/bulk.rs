//! Bulk decoding and encoding for ASCII-compatible multi-byte charsets.
//!
//! Runs of ASCII are found with the vectorized ASCII scanner and copied as they are, while the other
//! characters are converted one at a time by a charset-specific function. The output is written
//! directly into the reserved space of the builder.

#![cfg_attr(
    not(feature = "alloc"),
    allow(dead_code, reason = "the bulk conversions are only used with `alloc`")
)]
#![allow(
    clippy::inline_always,
    clippy::multiple_unsafe_ops_per_block,
    clippy::semicolon_outside_block,
    clippy::integer_division,
    clippy::default_numeric_fallback,
    clippy::missing_const_for_fn,
    clippy::missing_asserts_for_indexing,
    clippy::redundant_pub_crate,
    reason = "small hot loops that are inlined into each charset, with checked bounds documented at each unsafe block"
)]

use core::mem::MaybeUninit;

/// The result of decoding one non-ASCII character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DecodeStep {
    /// A character and the number of bytes it was decoded from.
    Char(char, usize),
    /// Two characters decoded from the given number of bytes.
    #[cfg_attr(
        not(feature = "big5"),
        expect(dead_code, reason = "only Big5 decodes into two characters")
    )]
    Pair(char, char, usize),
    /// Decoding has to stop here (an invalid or incomplete character).
    Stop,
}

/// Room that has to be left at the end of the output, as characters are always written with 4 bytes.
const SLACK: usize = 4;

/// Write 4 bytes at `out[at..]`, of which the caller only counts the used ones.
///
/// A fixed size avoids a call to `memcpy` for each character.
///
/// ## Safety
///
/// `out` must have room for 4 more bytes at `at`.
#[inline(always)]
unsafe fn put4(out: &mut [MaybeUninit<u8>], at: usize, bytes: [u8; 4]) {
    // SAFETY: the caller guarantees 4 bytes of room.
    unsafe {
        out.as_mut_ptr()
            .add(at)
            .cast::<[u8; 4]>()
            .write_unaligned(bytes);
    }
}

/// Write `ch` as UTF-8 at `out[at..]` and return the new end.
///
/// ## Safety
///
/// `out` must have room for 4 more bytes at `at`.
#[inline(always)]
unsafe fn put_char(out: &mut [MaybeUninit<u8>], at: usize, ch: char) -> usize {
    let mut buf = [0_u8; 4];
    let len = ch.encode_utf8(&mut buf).len();
    // SAFETY: the caller guarantees 4 bytes of room.
    unsafe { put4(out, at, buf) };
    at + len
}

/// Copy the run of ASCII starting at `input[read]` to `out[written..]` and return its length.
///
/// Short runs are found within a single word to avoid the overhead of the vectorized scanner.
///
/// ## Safety
///
/// `input[read]` must be ASCII, and `out` must have room for `max(8, the run)` more bytes at `written`
/// whenever `read + 8 <= input.len()`, otherwise for the run.
#[inline(always)]
unsafe fn put_ascii(
    out: &mut [MaybeUninit<u8>],
    written: usize,
    input: &[u8],
    read: usize,
) -> usize {
    if read + 8 > input.len() {
        // SAFETY: the caller guarantees room for the run, which starts within `input`.
        let rest = unsafe { input.get_unchecked(read..) };
        let run = rest
            .iter()
            .position(|&byte| byte >= 0x80)
            .unwrap_or(rest.len());
        // SAFETY: as above.
        unsafe { put_bytes(out, written, input, read, run) };
        return run;
    }
    // SAFETY: `read + 8 <= input.len()`.
    let word = unsafe { input.as_ptr().add(read).cast::<[u8; 8]>().read_unaligned() };
    let high = u64::from_le_bytes(word) & 0x8080_8080_8080_8080;
    if high == 0 {
        // SAFETY: `read < input.len()`.
        let run = crate::ascii7::ascii_prefix_len(unsafe { input.get_unchecked(read..) });
        // SAFETY: the caller guarantees room for the run.
        unsafe { put_bytes(out, written, input, read, run) };
        return run;
    }
    // SAFETY: the caller guarantees room for 8 bytes; only the run is counted as written.
    unsafe {
        out.as_mut_ptr()
            .add(written)
            .cast::<[u8; 8]>()
            .write_unaligned(word);
    }
    (high.trailing_zeros() / 8) as usize
}

/// Copy `bytes[at..at + len]` to `out[written..]`.
///
/// ## Safety
///
/// Both ranges must be in bounds.
#[inline(always)]
unsafe fn put_bytes(
    out: &mut [MaybeUninit<u8>],
    written: usize,
    bytes: &[u8],
    at: usize,
    len: usize,
) {
    // SAFETY: the caller guarantees the ranges are in bounds.
    unsafe {
        core::ptr::copy_nonoverlapping(
            bytes.as_ptr().add(at),
            out.as_mut_ptr().add(written).cast::<u8>(),
            len,
        );
    }
}

/// Decode `bytes` into `out` until the input ends or `step` stops, returning `(consumed, written)`.
///
/// The input is limited so that `out` has room for `max_ratio` bytes of UTF-8 per input byte and [`SLACK`].
#[inline(always)]
fn decode_buf<F: Fn(&[u8]) -> DecodeStep>(
    bytes: &[u8],
    out: &mut [MaybeUninit<u8>],
    max_ratio: usize,
    step: F,
) -> (usize, usize) {
    // the bound below makes every write in bounds:
    // `written <= max_ratio * read` always holds, and `max_ratio * len + SLACK <= out.len()`
    let input = &bytes[..bytes.len().min(out.len().saturating_sub(SLACK) / max_ratio)];
    let len = input.len();
    let mut read = 0;
    let mut written = 0;
    while read < len {
        // SAFETY: `read < len`.
        if unsafe { *input.get_unchecked(read) } < 0x80 {
            // SAFETY: the run is within `input`, and when `read + 8 <= len` there is room for
            // `max_ratio * (read + 8) >= written + 8` bytes.
            let run = unsafe { put_ascii(out, written, input, read) };
            read += run;
            written += run;
            continue;
        }
        // SAFETY: `read < len`.
        match step(unsafe { input.get_unchecked(read..) }) {
            DecodeStep::Char(ch, used) => {
                // SAFETY: every step produces at most `max_ratio` bytes per consumed byte, and the input
                // is limited to `out.len() / max_ratio` bytes, so the output stays within `out`.
                written = unsafe { put_char(out, written, ch) };
                read += used;
            }
            DecodeStep::Pair(first, second, used) => {
                // SAFETY: as above.
                written = unsafe { put_char(out, written, first) };
                // SAFETY: as above.
                written = unsafe { put_char(out, written, second) };
                read += used;
            }
            DecodeStep::Stop => break,
        }
    }
    (read, written)
}

/// Bulk decoding for an ASCII-compatible multi-byte charset, see
/// [`CharsetDecoding::decode_into`](crate::CharsetDecoding::decode_into).
///
/// `step` decodes the non-ASCII character at the start of its input, producing at most
/// `max_ratio` bytes of UTF-8 per consumed byte,
/// while `decode` is the single-step decoder used to describe the first character when nothing could be decoded.
#[cfg(feature = "alloc")]
#[inline(always)]
pub(super) fn decode_into<O: crate::out_buf::StrOut + ?Sized, F: Fn(&[u8]) -> DecodeStep>(
    bytes: &[u8],
    chars: &mut O,
    max_ratio: usize,
    step: F,
    decode: impl FnOnce(&[u8]) -> crate::DecodeResult,
) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
    if bytes.is_empty() {
        return crate::ExhaustiveDecodeResult::Empty;
    }
    let mut consumed = 0;
    let mut appended = 0;
    loop {
        // SAFETY: `consumed <= bytes.len()`.
        let rest = unsafe { bytes.get_unchecked(consumed..) };
        // bounded so that a single reservation stays reasonable for huge inputs
        chars.reserve(rest.len().min(1 << 20).saturating_mul(max_ratio) + SLACK);
        // SAFETY: `decode_buf` only writes complete UTF-8 encoded characters,
        // initializes every byte it reports as written and never reads from `out`.
        let (read, written) = unsafe {
            chars.apply_unfilled_uninit(|out| {
                let result = decode_buf(rest, out, max_ratio, &step);
                (result, result.1)
            })
        };
        consumed += read;
        appended += written;
        if consumed == bytes.len() || read == 0 {
            break;
        }
        // the output may have been full, or a character cut by it; otherwise this is where decoding stops
        // SAFETY: `consumed < bytes.len()`.
        let next = unsafe { bytes.get_unchecked(consumed..) };
        // SAFETY: as above.
        if *unsafe { next.get_unchecked(0) } >= 0x80 && step(next) == DecodeStep::Stop {
            break;
        }
    }
    if consumed == 0 {
        return match decode(bytes) {
            crate::DecodeResult::InvalidChar(ch, len) => {
                crate::ExhaustiveDecodeResult::InvalidChar(ch, len)
            }
            crate::DecodeResult::Incomplete => crate::ExhaustiveDecodeResult::Incomplete,
            // only reachable when the builder is at its size limit
            crate::DecodeResult::Char(..)
            | crate::DecodeResult::MultiChar(..)
            | crate::DecodeResult::Utf8(_)
            | crate::DecodeResult::Empty => crate::ExhaustiveDecodeResult::Empty,
        };
    }
    #[expect(clippy::cast_possible_truncation)]
    crate::ExhaustiveDecodeResult::Decoded((consumed as u32, appended as u32))
}

/// The code point and UTF-8 length of the first character of valid UTF-8 `bytes`.
#[inline(always)]
pub(super) const fn next_char(bytes: &[u8]) -> (u32, usize) {
    let first = bytes[0];
    if first < 0xE0 {
        (((first as u32 & 0x1F) << 6) | (bytes[1] as u32 & 0x3F), 2)
    } else if first < 0xF0 {
        (
            ((first as u32 & 0x0F) << 12)
                | ((bytes[1] as u32 & 0x3F) << 6)
                | (bytes[2] as u32 & 0x3F),
            3,
        )
    } else {
        (
            ((first as u32 & 0x07) << 18)
                | ((bytes[1] as u32 & 0x3F) << 12)
                | ((bytes[2] as u32 & 0x3F) << 6)
                | (bytes[3] as u32 & 0x3F),
            4,
        )
    }
}

/// An encoded character: the bytes and how many of them are used, `0` when it can not be encoded.
pub(super) type Encoded = ([u8; 4], usize);

/// Encode `chars` into `out` until the input ends or a character can not be encoded, returning `(consumed, written)`.
///
/// The input is limited so that `out` has room for `max_ratio` bytes per input byte and [`SLACK`].
#[inline(always)]
fn encode_buf<F: Fn(u32) -> Encoded>(
    chars: &[u8],
    out: &mut [MaybeUninit<u8>],
    max_ratio: usize,
    step: F,
) -> (usize, usize) {
    let mut limit = chars.len().min(out.len().saturating_sub(SLACK) / max_ratio);
    // only stop on a character boundary
    while limit < chars.len() && limit > 0 && (chars[limit] & 0xC0) == 0x80 {
        limit -= 1;
    }
    let input = &chars[..limit];
    let len = input.len();
    let mut read = 0;
    let mut written = 0;
    while read < len {
        // SAFETY: `read < len`.
        if unsafe { *input.get_unchecked(read) } < 0x80 {
            // SAFETY: as in `decode_buf`.
            let run = unsafe { put_ascii(out, written, input, read) };
            read += run;
            written += run;
            continue;
        }
        // SAFETY: `read` is on a character boundary of valid UTF-8 within `input`.
        let (cp, used) = next_char(unsafe { input.get_unchecked(read..) });
        let (encoded, encoded_len) = step(cp);
        if encoded_len == 0 {
            break;
        }
        // SAFETY: every character encodes into at most `max_ratio` bytes per UTF-8 byte,
        // so `written <= max_ratio * read`, which leaves room for [`SLACK`] more bytes.
        unsafe { put4(out, written, encoded) };
        written += encoded_len;
        read += used;
    }
    (read, written)
}

/// Bulk encoding for an ASCII-compatible multi-byte charset, see
/// [`CharsetEncoding::encode_into`](crate::CharsetEncoding::encode_into).
///
/// `step` encodes a non-ASCII code point into at most `max_ratio` bytes per UTF-8 byte of the character, while `encode` is the single-step encoder used to describe the first character
/// when nothing could be encoded.
#[cfg(feature = "alloc")]
#[inline(always)]
pub(super) fn encode_into<O: crate::out_buf::BytesOut + ?Sized, F: Fn(u32) -> Encoded>(
    chars: &str,
    bytes: &mut O,
    max_ratio: usize,
    step: F,
    encode: impl FnOnce(&str) -> crate::EncodeResult,
) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
    if chars.is_empty() {
        return crate::ExhaustiveEncodeResult::Empty;
    }
    let input = chars.as_bytes();
    let mut consumed = 0;
    let mut appended = 0;
    loop {
        // SAFETY: `consumed <= input.len()`.
        let rest = unsafe { input.get_unchecked(consumed..) };
        bytes.reserve(rest.len().min(1 << 20).saturating_mul(max_ratio) + SLACK);
        // SAFETY: `encode_buf` initializes every byte it reports as written and never reads from `out`.
        let (read, written) = unsafe {
            bytes.apply_unfilled_uninit(|out| {
                let result = encode_buf(rest, out, max_ratio, &step);
                (result, result.1)
            })
        };
        consumed += read;
        appended += written;
        if consumed == input.len() || read == 0 {
            break;
        }
        // the output may have been full; otherwise this is a character that can not be encoded
        // SAFETY: `consumed < input.len()` is on a character boundary.
        let next = unsafe { input.get_unchecked(consumed..) };
        // SAFETY: as above.
        if *unsafe { next.get_unchecked(0) } >= 0x80 && step(next_char(next).0).1 == 0 {
            break;
        }
    }
    if consumed == 0 {
        return match encode(chars) {
            crate::EncodeResult::InvalidChar(ch, len) => {
                crate::ExhaustiveEncodeResult::InvalidChar(ch, len)
            }
            crate::EncodeResult::Incomplete => crate::ExhaustiveEncodeResult::Incomplete,
            // only reachable when the builder is at its size limit
            crate::EncodeResult::Chunk(..)
            | crate::EncodeResult::Utf8(_)
            | crate::EncodeResult::Empty => crate::ExhaustiveEncodeResult::Overflow,
        };
    }
    #[expect(clippy::cast_possible_truncation)]
    crate::ExhaustiveEncodeResult::Encoded((consumed as u32, appended as u32))
}
