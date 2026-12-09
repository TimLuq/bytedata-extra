//! UTF-16 to UTF-8 and UTF-8 to UTF-16 transcoding.
//!
//! The vectorized paths follow the approach of simdutf (Lemire et al.): every code unit (or byte) is
//! expanded to all its possible encodings in parallel, the right one is selected per lane, and a
//! precomputed shuffle compacts the lanes into the variable length output.
//!
//! - UTF-16 to UTF-8 handles 8 code units at a time. Blocks with paired surrogates are vectorized as well;
//!   only blocks with lone surrogates fall back to the scalar implementation.
//! - UTF-8 to UTF-16 handles 16 bytes at a time, and runs of ASCII 64 bytes at a time. Every block is
//!   fully vectorized, with 4-byte sequences becoming surrogate pairs.

use core::mem::MaybeUninit;

use super::V128;
use super::tables::{COMPACT_16, SPREAD_4, UTF8_FROM_2, UTF8_FROM_3, UTF8_FROM_3_LEN};

/// Encode 8 BMP code units (no surrogates) in native `u16` lanes as UTF-8 at `out`.
///
/// Returns the number of bytes produced. Up to 32 bytes may be written.
#[inline(always)]
pub(super) unsafe fn store_utf8_bmp8<V: V128>(units: V, out: *mut u8) -> usize {
    let ascii = units.lt16(0x80);
    let ascii_bits = ascii.mask16();
    if ascii_bits == 0xFF {
        V::narrow16(units, V::zero()).store(out);
        return 8;
    }
    let two = units.lt16(0x800);
    let two_bits = two.mask16();
    if two_bits == 0xFF {
        return store_utf8_2byte8(units, ascii, ascii_bits, out);
    }
    store_utf8_3byte8(units, ascii, ascii_bits, two, two_bits, out)
}

/// Encode 8 BMP code units (no surrogates) in native `u16` lanes as UTF-8 at `out`,
/// given which of them are ASCII and which are below `0x800`, as lane masks and as bits.
///
/// Returns the number of bytes produced. Up to 32 bytes may be written.
#[inline(always)]
unsafe fn store_utf8_3byte8<V: V128>(
    units: V,
    ascii: V,
    ascii_bits: u8,
    two: V,
    two_bits: u8,
    out: *mut u8,
) -> usize {
    let last = units.and(V::splat16(0x3F)).or(V::splat16(0x80));
    let lead2 = units.shr16::<6>().or(V::splat16(0xC0));
    // 1 to 3 byte sequences: each unit becomes a `u32` lane `[b0, b1, b2, 0]`
    let lead3 = units.shr16::<12>().or(V::splat16(0xE0));
    let middle3 = units
        .shr16::<6>()
        .and(V::splat16(0x3F))
        .or(V::splat16(0x80));
    let first = ascii.select(units, two.select(lead2, lead3));
    let second = two.select(last, middle3);
    let low = first.or(second.shl16::<8>());
    let group0 = V::zip_lo16(low, last);
    let group1 = V::zip_hi16(low, last);
    // per unit: length minus one, i.e. the number of the unit's "not shorter than" flags that are clear
    let longer1 = !ascii_bits;
    let longer2 = !two_bits;
    let idx0 =
        usize::from(SPREAD_4[usize::from(longer1 & 0xF)] + SPREAD_4[usize::from(longer2 & 0xF)]);
    let idx1 =
        usize::from(SPREAD_4[usize::from(longer1 >> 4)] + SPREAD_4[usize::from(longer2 >> 4)]);
    V::lookup16(group0, V::load(UTF8_FROM_3[idx0].bytes.as_ptr())).store(out);
    let len0 = usize::from(UTF8_FROM_3_LEN[idx0]);
    V::lookup16(group1, V::load(UTF8_FROM_3[idx1].bytes.as_ptr())).store(out.add(len0));
    len0 + usize::from(UTF8_FROM_3_LEN[idx1])
}

/// Encode 8 code units below `0x800` in native `u16` lanes as UTF-8 at `out`,
/// given which of them are ASCII as a lane mask and as bits.
///
/// Returns the number of bytes produced. 16 bytes are written.
#[inline(always)]
unsafe fn store_utf8_2byte8<V: V128>(units: V, ascii: V, ascii_bits: u8, out: *mut u8) -> usize {
    // each lane becomes `[lead, continuation]` or `[ascii, 0]`
    let last = units.and(V::splat16(0x3F)).or(V::splat16(0x80));
    let lead2 = units.shr16::<6>().or(V::splat16(0xC0));
    let pairs = ascii.select(units, lead2.or(last.shl16::<8>()));
    let shuffle = &UTF8_FROM_2[usize::from(ascii_bits)];
    V::lookup16(pairs, V::load(shuffle.bytes.as_ptr())).store(out);
    16 - ascii_bits.count_ones() as usize
}

/// Encode 8 code units in native `u16` lanes that include surrogates as UTF-8 at `out`, given the lane mask of
/// the surrogates. Every high surrogate must be followed by a low surrogate and every low surrogate preceded
/// by a high surrogate, except that a high surrogate in the last lane is left for the next block.
///
/// The 4 bytes of a pair are split over its lanes: the high surrogate gets the first two
/// and the low surrogate the last two, so that every lane produces 1 to 3 bytes.
///
/// Returns the number of input bytes consumed (16, or 14 when the last lane is left)
/// and of bytes produced, or `None` when the surrogates are not paired. Up to 32 bytes may be written.
#[inline(always)]
pub(super) unsafe fn store_utf8_pairs8<V: V128>(
    units: V,
    surrogates: V,
    out: *mut u8,
) -> Option<(usize, usize)> {
    let high = units.and(V::splat16(0xFC00)).eq16(V::splat16(0xD800));
    let low = high.and_not(surrogates);
    let high_bits = high.mask16();
    let low_bits = low.mask16();
    let split = high_bits & 0x80 != 0;
    if low_bits != (high_bits & 0x7F) << 1 {
        return None;
    }
    let ascii = units.lt16(0x80);
    let two = units.lt16(0x800);
    let ascii_bits = ascii.mask16();
    let short_bits = two.mask16() | high_bits | low_bits;

    let last = units.and(V::splat16(0x3F)).or(V::splat16(0x80));
    let lead2 = units.shr16::<6>().or(V::splat16(0xC0));
    let lead3 = units.shr16::<12>().or(V::splat16(0xE0));
    let middle3 = units
        .shr16::<6>()
        .and(V::splat16(0x3F))
        .or(V::splat16(0x80));
    // the high surrogate: `cp >> 10` is its low 10 bits plus `0x40`, giving `0xF0 | cp >> 18`
    // and `0x80 | (cp >> 12) & 0x3F`
    let plane = units.and(V::splat16(0x3FF)).add16(V::splat16(0x40));
    let pair0 = plane.shr16::<8>().or(V::splat16(0xF0));
    let pair1 = plane
        .shr16::<2>()
        .and(V::splat16(0x3F))
        .or(V::splat16(0x80));
    // the low surrogate: `0x80 | (cp >> 6) & 0x3F` takes 2 bits from the high surrogate in the lane before
    let before = units.prev2(V::zero());
    let pair2 = before
        .and(V::splat16(0x03))
        .shl16::<4>()
        .or(units.shr16::<6>().and(V::splat16(0x0F)))
        .or(V::splat16(0x80));

    let first = ascii.select(
        units,
        two.select(lead2, high.select(pair0, low.select(pair2, lead3))),
    );
    let second = two.or(low).select(last, high.select(pair1, middle3));
    let bytes01 = first.or(second.shl16::<8>());
    // `u32` lanes `[b0, b1, b2, 0]`, of which the shuffles take the length of the lane
    let group0 = V::zip_lo16(bytes01, last);
    let group1 = V::zip_hi16(bytes01, last);
    let longer1 = !ascii_bits;
    let longer2 = !short_bits;
    let idx0 =
        usize::from(SPREAD_4[usize::from(longer1 & 0xF)] + SPREAD_4[usize::from(longer2 & 0xF)]);
    let idx1 =
        usize::from(SPREAD_4[usize::from(longer1 >> 4)] + SPREAD_4[usize::from(longer2 >> 4)]);
    V::lookup16(group0, V::load(UTF8_FROM_3[idx0].bytes.as_ptr())).store(out);
    let len0 = usize::from(UTF8_FROM_3_LEN[idx0]);
    V::lookup16(group1, V::load(UTF8_FROM_3[idx1].bytes.as_ptr())).store(out.add(len0));
    let len = len0 + usize::from(UTF8_FROM_3_LEN[idx1]);
    // a high surrogate in the last lane produced 2 bytes at the end, which are dropped
    Some(if split { (14, len - 2) } else { (16, len) })
}

/// Read a UTF-16 code unit at byte offset `at`.
#[inline(always)]
unsafe fn read_unit<const BIG: bool>(ptr: *const u8, at: usize) -> u32 {
    let bytes = ptr.add(at).cast::<[u8; 2]>().read();
    u32::from(if BIG {
        u16::from_be_bytes(bytes)
    } else {
        u16::from_le_bytes(bytes)
    })
}

/// Bytes handled by the scalar code before trying the vectorized code again
/// after a block that needed the scalar code, as such blocks tend to come together.
const SCALAR_RUN: usize = 64;

/// Write the UTF-8 encoding of the scalar value `cp` to `out`, returning its length.
#[inline(always)]
#[expect(clippy::cast_possible_truncation)]
unsafe fn write_utf8(cp: u32, out: *mut u8) -> usize {
    if cp < 0x80 {
        out.write(cp as u8);
        1
    } else if cp < 0x800 {
        out.write(0xC0 | (cp >> 6) as u8);
        out.add(1).write(0x80 | (cp & 0x3F) as u8);
        2
    } else if cp < 0x1_0000 {
        out.write(0xE0 | (cp >> 12) as u8);
        out.add(1).write(0x80 | ((cp >> 6) & 0x3F) as u8);
        out.add(2).write(0x80 | (cp & 0x3F) as u8);
        3
    } else {
        out.write(0xF0 | (cp >> 18) as u8);
        out.add(1).write(0x80 | ((cp >> 12) & 0x3F) as u8);
        out.add(2).write(0x80 | ((cp >> 6) & 0x3F) as u8);
        out.add(3).write(0x80 | (cp & 0x3F) as u8);
        4
    }
}

/// Scalar UTF-16 to UTF-8 transcoding of whole characters until at least `limit` input bytes are consumed.
///
/// Stops early at a lone surrogate, a high surrogate at the end of the input,
/// or when the output has less than 4 bytes left. Returns `(consumed, written, reached_limit)`.
pub(super) unsafe fn utf16_to_utf8_scalar(
    input: &[u8],
    big_endian: bool,
    out: *mut u8,
    cap: usize,
    limit: usize,
) -> (usize, usize, bool) {
    if big_endian {
        utf16_to_utf8_scalar_inner::<true>(input, out, cap, limit)
    } else {
        utf16_to_utf8_scalar_inner::<false>(input, out, cap, limit)
    }
}

/// [`utf16_to_utf8_scalar`] for a fixed endianness.
#[inline(always)]
unsafe fn utf16_to_utf8_scalar_inner<const BIG: bool>(
    input: &[u8],
    out: *mut u8,
    cap: usize,
    limit: usize,
) -> (usize, usize, bool) {
    let ptr = input.as_ptr();
    let len = input.len() & !1;
    let mut i = 0;
    let mut w = 0;
    while i < limit {
        if i + 2 > len || cap - w < 4 {
            return (i, w, false);
        }
        let unit = read_unit::<BIG>(ptr, i);
        if !(0xD800..0xE000).contains(&unit) {
            w += write_utf8(unit, out.add(w));
            i += 2;
            continue;
        }
        if unit >= 0xDC00 || i + 4 > len {
            return (i, w, false);
        }
        let low = read_unit::<BIG>(ptr, i + 2);
        if !(0xDC00..0xE000).contains(&low) {
            return (i, w, false);
        }
        let cp = 0x1_0000 + (((unit & 0x3FF) << 10) | (low & 0x3FF));
        w += write_utf8(cp, out.add(w));
        i += 4;
    }
    (i, w, true)
}

/// Transcode the 64 input bytes at `i` (and, as pairs can be cut by the blocks, up to 14 more)
/// 8 code units at a time, for blocks that may include surrogates.
///
/// Returns the new `i` and `w`, and whether a lone surrogate was found.
#[inline(always)]
unsafe fn utf16_to_utf8_pairs_group<V: V128>(
    ptr: *const u8,
    big_endian: bool,
    mut i: usize,
    out: *mut u8,
    mut w: usize,
    cap: usize,
) -> (usize, usize, bool) {
    let end = i + 64 - 16;
    while i <= end && cap - w >= 32 {
        let mut units = V::load(ptr.add(i));
        if big_endian {
            units = units.swap16();
        }
        // every block takes the path that handles all lanes, as text with surrogates
        // tends to mix them with all other kinds of characters
        let surrogates = units.and(V::splat16(0xF800)).eq16(V::splat16(0xD800));
        let Some((consumed, written)) = store_utf8_pairs8(units, surrogates, out.add(w)) else {
            return (i, w, true);
        };
        i += consumed;
        w += written;
    }
    (i, w, false)
}

/// Vectorized UTF-16 to UTF-8 transcoding, see [`utf16_to_utf8`]. May stop early, leaving the rest to the scalar code.
#[inline(always)]
pub(super) unsafe fn utf16_to_utf8_generic<V: V128>(
    input: &[u8],
    big_endian: bool,
    out: *mut u8,
    cap: usize,
) -> (usize, usize) {
    let ptr = input.as_ptr();
    let len = input.len() & !1;
    let mut i = 0;
    let mut w = 0;
    let surrogate_mask = V::splat16(0xF800);
    let surrogate = V::splat16(0xD800);
    while i + 16 <= len && cap - w >= 32 {
        if i + 64 <= len && cap - w >= 64 {
            // 32 code units at once, without unpredictable branches for text mixing ASCII with
            // other characters below `0x800`, such as most European text
            let mut blocks = [
                V::load(ptr.add(i)),
                V::load(ptr.add(i + 16)),
                V::load(ptr.add(i + 32)),
                V::load(ptr.add(i + 48)),
            ];
            if big_endian {
                blocks = blocks.map(|block| block.swap16());
            }
            let [b0, b1, b2, b3] = blocks;
            // as the bounds are powers of two, the bitwise or of the units is below them exactly when every unit is
            let any = b0.or(b1).or(b2.or(b3));
            if any.lt16(0x80).mask16() == 0xFF {
                V::narrow16(b0, b1).store(out.add(w));
                V::narrow16(b2, b3).store(out.add(w + 16));
                i += 64;
                w += 32;
                continue;
            }
            if any.lt16(0x800).mask16() == 0xFF {
                for block in blocks {
                    let ascii = block.lt16(0x80);
                    w += store_utf8_2byte8(block, ascii, ascii.mask16(), out.add(w));
                }
                i += 64;
                continue;
            }
            let [s0, s1, s2, s3] = blocks.map(|block| block.and(surrogate_mask).eq16(surrogate));
            let surrogates = s0.or(s1).or(s2.or(s3));
            if surrogates.mask16() == 0 && cap - w >= 32 * 4 {
                for block in blocks {
                    let ascii = block.lt16(0x80);
                    let two = block.lt16(0x800);
                    w += store_utf8_3byte8(
                        block,
                        ascii,
                        ascii.mask16(),
                        two,
                        two.mask16(),
                        out.add(w),
                    );
                }
                i += 64;
                continue;
            }
            // surrogates: 8 code units at a time through the group, instead of checking it again
            // after every block (a pair cut by the end of a block makes the blocks shift)
            let lone;
            (i, w, lone) = utf16_to_utf8_pairs_group::<V>(ptr, big_endian, i, out, w, cap);
            if !lone {
                continue;
            }
        }
        let mut units = V::load(ptr.add(i));
        if big_endian {
            units = units.swap16();
        }
        if i + 32 <= len {
            // 16 ASCII code units at once
            let mut next = V::load(ptr.add(i + 16));
            if big_endian {
                next = next.swap16();
            }
            if units.or(next).lt16(0x80).mask16() == 0xFF {
                V::narrow16(units, next).store(out.add(w));
                i += 32;
                w += 16;
                continue;
            }
        }
        let surrogates = units.and(surrogate_mask).eq16(surrogate);
        if surrogates.mask16() == 0 {
            w += store_utf8_bmp8(units, out.add(w));
            i += 16;
            continue;
        }
        if let Some((consumed, written)) = store_utf8_pairs8(units, surrogates, out.add(w)) {
            i += consumed;
            w += written;
            continue;
        }
        // a lone surrogate, or a pair split by the block: continue with the scalar code for a while
        let (consumed, written, done) = utf16_to_utf8_scalar(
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
    }
    (i, w)
}

/// Transcode UTF-16 code units, given as bytes in the given endianness, to UTF-8.
///
/// Returns `(consumed, written)` in bytes. Transcoding stops on a character boundary at the end of the input,
/// at a lone surrogate, at a high surrogate at the end of the input, or when the output cannot fit the next character.
#[inline]
pub(crate) fn utf16_to_utf8(
    input: &[u8],
    big_endian: bool,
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

    #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
    if input.len() >= 64 && super::utf16_avx512::has_avx512vbmi2() {
        // SAFETY: the features have been detected, and `out` is valid for `cap` bytes.
        (consumed, written) =
            unsafe { super::utf16_avx512::utf16_to_utf8_avx512(input, big_endian, out, cap) };
    }

    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if input.len() - consumed >= 16 && is_x86_feature_detected!("avx2") {
        /// AVX2 instantiation.
        #[target_feature(enable = "avx2")]
        unsafe fn run(input: &[u8], big_endian: bool, out: *mut u8, cap: usize) -> (usize, usize) {
            utf16_to_utf8_generic::<super::x86::Sse>(input, big_endian, out, cap)
        }
        // SAFETY: avx2 has been detected, `consumed <= input.len()`,
        // and `out` is valid for `cap - written` more bytes.
        let (more_consumed, more_written) = unsafe {
            run(
                input.get_unchecked(consumed..),
                big_endian,
                out.add(written),
                cap - written,
            )
        };
        consumed += more_consumed;
        written += more_written;
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if input.len() >= 16 {
        // SAFETY: NEON is always available on aarch64, and `out` is valid for `cap` bytes.
        (consumed, written) =
            unsafe { utf16_to_utf8_generic::<super::aarch64::Neon>(input, big_endian, out, cap) };
    }

    // SAFETY: `consumed <= input.len()` and `out` is valid for `cap - written` more bytes.
    let (rest_consumed, rest_written, _) = unsafe {
        utf16_to_utf8_scalar(
            input.get_unchecked(consumed..),
            big_endian,
            out.add(written),
            cap - written,
            usize::MAX,
        )
    };
    (consumed + rest_consumed, written + rest_written)
}

/// Scalar UTF-8 to UTF-16 transcoding of valid UTF-8, until at least `limit` input bytes are consumed.
///
/// Stops early when the output cannot fit the next character. Returns `(consumed, written)` in bytes.
pub(super) unsafe fn utf8_to_utf16_scalar(
    input: &[u8],
    big_endian: bool,
    out: *mut u8,
    cap: usize,
    limit: usize,
) -> (usize, usize) {
    if big_endian {
        utf8_to_utf16_scalar_inner::<true>(input, out, cap, limit)
    } else {
        utf8_to_utf16_scalar_inner::<false>(input, out, cap, limit)
    }
}

/// [`utf8_to_utf16_scalar`] for a fixed endianness.
#[inline(always)]
unsafe fn utf8_to_utf16_scalar_inner<const BIG: bool>(
    input: &[u8],
    out: *mut u8,
    cap: usize,
    limit: usize,
) -> (usize, usize) {
    #[inline(always)]
    #[expect(clippy::cast_possible_truncation)]
    unsafe fn put<const BIG: bool>(out: *mut u8, unit: u32) {
        let unit = unit as u16;
        let bytes = if BIG {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        };
        out.cast::<[u8; 2]>().write(bytes);
    }
    let ptr = input.as_ptr();
    let len = input.len();
    let mut i = 0;
    let mut w = 0;
    while i < limit && i < len {
        let first = u32::from(*ptr.add(i));
        let (cp, seq_len) = if first < 0x80 {
            (first, 1)
        } else if first < 0xE0 {
            (
                ((first & 0x1F) << 6) | (u32::from(*ptr.add(i + 1)) & 0x3F),
                2,
            )
        } else if first < 0xF0 {
            let cp = ((first & 0x0F) << 12)
                | ((u32::from(*ptr.add(i + 1)) & 0x3F) << 6)
                | (u32::from(*ptr.add(i + 2)) & 0x3F);
            (cp, 3)
        } else {
            let cp = ((first & 0x07) << 18)
                | ((u32::from(*ptr.add(i + 1)) & 0x3F) << 12)
                | ((u32::from(*ptr.add(i + 2)) & 0x3F) << 6)
                | (u32::from(*ptr.add(i + 3)) & 0x3F);
            (cp, 4)
        };
        if cp < 0x1_0000 {
            if cap - w < 2 {
                break;
            }
            put::<BIG>(out.add(w), cp);
            w += 2;
        } else {
            if cap - w < 4 {
                break;
            }
            let offset = cp - 0x1_0000;
            put::<BIG>(out.add(w), 0xD800 | (offset >> 10));
            put::<BIG>(out.add(w + 2), 0xDC00 | (offset & 0x3FF));
            w += 4;
        }
        i += seq_len;
    }
    (i, w)
}

/// The code units of 8 byte positions as `u16` lanes, given the bytes and the next two bytes of every
/// position zero-extended to `u16`, and lane masks of the leads of 2-byte and of 3- or 4-byte sequences.
///
/// The lanes of the leads of 1 to 3 byte sequences get their code units, the other lanes are unspecified.
#[inline(always)]
unsafe fn units_3byte<V: V128>(byte: V, next1: V, next2: V, is2: V, is3: V) -> V {
    let low6 = V::splat16(0x3F);
    let two = byte.and(V::splat16(0x1F)).shl16::<6>().or(next1.and(low6));
    let three = byte
        .and(V::splat16(0x0F))
        .shl16::<12>()
        .or(next1.and(low6).shl16::<6>())
        .or(next2.and(low6));
    is3.select(three, is2.select(two, byte))
}

/// Like [`units_3byte`], with the lane masks `[is2, is3, is4, is_low]`: `is4` for the leads of 4-byte sequences,
/// which get their high surrogates, and `is_low` for the bytes after them, which get the low surrogates.
/// `is3` may include the leads of 4-byte sequences.
#[inline(always)]
unsafe fn units_4byte<V: V128>(byte: V, next1: V, next2: V, [is2, is3, is4, is_low]: [V; 4]) -> V {
    let low6 = V::splat16(0x3F);
    let base = units_3byte(byte, next1, next2, is2, is3);
    // `0xD800 | ((cp - 0x1_0000) >> 10)`, which is `0xD7C0 + (cp >> 10)` for every 4-byte sequence
    let high = byte
        .and(V::splat16(0x07))
        .shl16::<8>()
        .or(next1.and(low6).shl16::<2>())
        .or(next2.shr16::<4>().and(V::splat16(0x03)))
        .add16(V::splat16(0xD7C0));
    // `0xDC00 | (cp & 0x3FF)`, from the two bytes after the first continuation byte
    let low = next1
        .and(V::splat16(0x0F))
        .shl16::<6>()
        .or(next2.and(low6))
        .or(V::splat16(0xDC00));
    is4.select(high, is_low.select(low, base))
}

/// The structure of a block of 16 bytes of valid UTF-8 that starts on a character boundary.
pub(super) struct Utf8Block<V> {
    /// Lane mask of the leads of 2-byte sequences.
    pub(super) lead2: V,
    /// Lane mask of the leads of 3- and 4-byte sequences.
    pub(super) lead3_plus: V,
    /// Lane mask of the leads of 4-byte sequences.
    pub(super) lead4: V,
    /// Bit mask of the leads of 4-byte sequences.
    pub(super) lead4_bits: u16,
    /// Bit mask of the positions that produce a UTF-16 code unit: the leads of the sequences that end in the block,
    /// and the first continuation byte of a 4-byte sequence for its low surrogate.
    pub(super) keep: u16,
    /// The number of bytes up to the first sequence that continues into the next block, at least 13.
    pub(super) end: u32,
}

impl<V: V128> Utf8Block<V> {
    #[inline(always)]
    pub(super) unsafe fn new(bytes: V) -> Self {
        let lead2_plus = bytes.ge8(0xC0);
        let lead3_plus = bytes.ge8(0xE0);
        let lead4 = bytes.ge8(0xF0);
        let lead2 = lead3_plus.and_not(lead2_plus);
        let lead2_plus_bits = lead2_plus.high_bits();
        let lead3_plus_bits = lead3_plus.high_bits();
        let lead4_bits = lead4.high_bits();
        let continuation = bytes.high_bits() & !lead2_plus_bits;
        // leave a sequence that continues into the next block for the next iteration
        let straddling =
            (lead2_plus_bits & 0x8000) | (lead3_plus_bits & 0x4000) | (lead4_bits & 0x2000);
        let end = if straddling == 0 {
            16
        } else {
            straddling.trailing_zeros()
        };
        #[expect(clippy::cast_possible_truncation)]
        let keep = (!continuation | (lead4_bits << 1)) & (((1_u32 << end) - 1) as u16);
        Self {
            lead2,
            lead3_plus,
            lead4,
            lead4_bits,
            keep,
            end,
        }
    }
}

/// The code units of the 16 byte positions of `bytes` as two vectors of `u16` lanes, given lane masks of the leads
/// of 2-byte sequences, of 3- or 4-byte sequences, and of 4-byte sequences. `HAS4` must be set when there are any of the latter.
///
/// See [`units_3byte`] and [`units_4byte`] for the lanes that are specified.
#[inline(always)]
pub(super) unsafe fn block_units<V: V128, const HAS4: bool>(
    bytes: V,
    lead2: V,
    lead3_plus: V,
    lead4: V,
) -> (V, V) {
    let zero = V::zero();
    let next1 = bytes.next1();
    let next2 = bytes.next2();
    if HAS4 {
        let low = lead4.prev1(zero);
        (
            units_4byte(
                V::zip_lo8(bytes, zero),
                V::zip_lo8(next1, zero),
                V::zip_lo8(next2, zero),
                [
                    V::zip_lo8(lead2, lead2),
                    V::zip_lo8(lead3_plus, lead3_plus),
                    V::zip_lo8(lead4, lead4),
                    V::zip_lo8(low, low),
                ],
            ),
            units_4byte(
                V::zip_hi8(bytes, zero),
                V::zip_hi8(next1, zero),
                V::zip_hi8(next2, zero),
                [
                    V::zip_hi8(lead2, lead2),
                    V::zip_hi8(lead3_plus, lead3_plus),
                    V::zip_hi8(lead4, lead4),
                    V::zip_hi8(low, low),
                ],
            ),
        )
    } else {
        (
            units_3byte(
                V::zip_lo8(bytes, zero),
                V::zip_lo8(next1, zero),
                V::zip_lo8(next2, zero),
                V::zip_lo8(lead2, lead2),
                V::zip_lo8(lead3_plus, lead3_plus),
            ),
            units_3byte(
                V::zip_hi8(bytes, zero),
                V::zip_hi8(next1, zero),
                V::zip_hi8(next2, zero),
                V::zip_hi8(lead2, lead2),
                V::zip_hi8(lead3_plus, lead3_plus),
            ),
        )
    }
}

/// Store the `u16` lanes of `units0` and `units1` whose bits are set in `keep`, in order and in the given
/// byte order, at `out`. Returns the number of bytes produced. Up to 32 bytes are written.
#[inline(always)]
unsafe fn store_compacted<V: V128>(
    units0: V,
    units1: V,
    keep: u16,
    big_endian: bool,
    out: *mut u8,
) -> usize {
    #[expect(clippy::cast_possible_truncation)]
    let (keep0, keep1) = (keep as u8, (keep >> 8) as u8);
    let mut compact0 = V::lookup16(
        units0,
        V::load(COMPACT_16[usize::from(keep0)].bytes.as_ptr()),
    );
    let mut compact1 = V::lookup16(
        units1,
        V::load(COMPACT_16[usize::from(keep1)].bytes.as_ptr()),
    );
    if big_endian {
        compact0 = compact0.swap16();
        compact1 = compact1.swap16();
    }
    compact0.store(out);
    let len0 = 2 * keep0.count_ones() as usize;
    compact1.store(out.add(len0));
    len0 + 2 * keep1.count_ones() as usize
}

/// Vectorized UTF-8 to UTF-16 transcoding, see [`utf8_to_utf16`]. May stop early, leaving the rest to the scalar code.
///
/// The input must be valid UTF-8. Every block of 16 bytes is handled by vector code:
///
/// - ASCII is zero-extended, 64 bytes at a time when the following blocks are ASCII as well;
/// - otherwise every byte position gets a `u16` lane computed from the byte and the two bytes after it.
///   A lead byte of a 1 to 3 byte sequence gets its code unit, the lead byte of a 4-byte sequence the high
///   surrogate and the byte after it the low surrogate. The other lanes are dropped by a compacting shuffle.
///   A sequence that continues into the next block is left for the next iteration.
#[inline(always)]
pub(super) unsafe fn utf8_to_utf16_generic<V: V128>(
    input: &[u8],
    big_endian: bool,
    out: *mut u8,
    cap: usize,
) -> (usize, usize) {
    let ptr = input.as_ptr();
    let len = input.len();
    let mut i = 0;
    let mut w = 0;
    while i + 16 <= len && cap - w >= 32 {
        let bytes = V::load(ptr.add(i));
        if !bytes.any_high_bit() {
            // ASCII tends to come in runs: try the following 48 bytes as well, with a single branch
            if i + 64 <= len && cap - w >= 128 {
                let bytes1 = V::load(ptr.add(i + 16));
                let bytes2 = V::load(ptr.add(i + 32));
                let bytes3 = V::load(ptr.add(i + 48));
                if !bytes1.or(bytes2).or(bytes3).any_high_bit() {
                    bytes.store_widened(out.add(w), big_endian);
                    bytes1.store_widened(out.add(w + 32), big_endian);
                    bytes2.store_widened(out.add(w + 64), big_endian);
                    bytes3.store_widened(out.add(w + 96), big_endian);
                    i += 64;
                    w += 128;
                    continue;
                }
            }
            bytes.store_widened(out.add(w), big_endian);
            i += 16;
            w += 32;
            continue;
        }
        let Utf8Block {
            lead2,
            lead3_plus,
            lead4,
            lead4_bits,
            keep,
            end,
        } = Utf8Block::new(bytes);
        // separate stores in both branches keep the code for 4-byte sequences from being speculated
        if lead4_bits == 0 {
            let (units0, units1) = block_units::<V, false>(bytes, lead2, lead3_plus, lead4);
            w += store_compacted(units0, units1, keep, big_endian, out.add(w));
        } else {
            let (units0, units1) = block_units::<V, true>(bytes, lead2, lead3_plus, lead4);
            w += store_compacted(units0, units1, keep, big_endian, out.add(w));
        }
        i += end as usize;
    }
    (i, w)
}

/// Transcode UTF-8 to UTF-16 code units, written as bytes in the given endianness.
///
/// Returns `(consumed, written)` in bytes. Transcoding stops on a character boundary
/// at the end of the input or when the output cannot fit the next character.
#[inline]
pub(crate) fn utf8_to_utf16(
    input: &str,
    big_endian: bool,
    out: &mut [MaybeUninit<u8>],
) -> (usize, usize) {
    let input = input.as_bytes();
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
    if input.len() >= 16 && is_x86_feature_detected!("avx2") {
        /// AVX2 instantiation.
        #[target_feature(enable = "avx2")]
        unsafe fn run(input: &[u8], big_endian: bool, out: *mut u8, cap: usize) -> (usize, usize) {
            utf8_to_utf16_generic::<super::x86::Sse>(input, big_endian, out, cap)
        }
        // SAFETY: avx2 has been detected, the input is valid UTF-8, and `out` is valid for `cap` bytes.
        (consumed, written) = unsafe { run(input, big_endian, out, cap) };
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if input.len() >= 16 {
        // SAFETY: NEON is always available, the input is valid UTF-8, and `out` is valid for `cap` bytes.
        (consumed, written) =
            unsafe { utf8_to_utf16_generic::<super::aarch64::Neon>(input, big_endian, out, cap) };
    }

    // SAFETY: `consumed` is on a character boundary of the valid UTF-8 input,
    // and `out` is valid for `cap - written` more bytes.
    let (rest_consumed, rest_written) = unsafe {
        utf8_to_utf16_scalar(
            input.get_unchecked(consumed..),
            big_endian,
            out.add(written),
            cap - written,
            usize::MAX,
        )
    };
    (consumed + rest_consumed, written + rest_written)
}
