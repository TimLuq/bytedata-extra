//! UTF-16 to UTF-8 and UTF-8 to UTF-16 transcoding.
//!
//! The vectorized paths follow the approach of simdutf (Lemire et al.): every code unit (or byte) is
//! expanded to all its possible encodings in parallel, the right one is selected per lane, and a
//! precomputed shuffle compacts the lanes into the variable length output.
//!
//! - UTF-16 to UTF-8 handles 8 code units at a time. Blocks without surrogates are fully vectorized;
//!   blocks containing surrogates fall back to the scalar implementation.
//! - UTF-8 to UTF-16 handles 16 bytes at a time. Blocks with only 1 to 3 byte sequences are fully
//!   vectorized; blocks containing 4-byte sequences fall back to the scalar implementation.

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
        if units.and(surrogate_mask).eq16(surrogate).mask16() == 0 {
            w += store_utf8_bmp8(units, out.add(w));
            i += 16;
            continue;
        }
        // surrogates: continue with the scalar code for a while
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

    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if input.len() >= 16 && is_x86_feature_detected!("avx2") {
        /// AVX2 instantiation.
        #[target_feature(enable = "avx2")]
        unsafe fn run(input: &[u8], big_endian: bool, out: *mut u8, cap: usize) -> (usize, usize) {
            utf16_to_utf8_generic::<super::x86::Sse>(input, big_endian, out, cap)
        }
        // SAFETY: avx2 has been detected, and `out` is valid for `cap` bytes.
        (consumed, written) = unsafe { run(input, big_endian, out, cap) };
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

/// Vectorized UTF-8 to UTF-16 transcoding, see [`utf8_to_utf16`]. May stop early, leaving the rest to the scalar code.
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
    let zero = V::zero();
    while i + 16 <= len && cap - w >= 32 {
        let bytes = V::load(ptr.add(i));
        if !bytes.any_high_bit() {
            let mut first = V::zip_lo8(bytes, zero);
            let mut second = V::zip_hi8(bytes, zero);
            if big_endian {
                first = first.swap16();
                second = second.swap16();
            }
            first.store(out.add(w));
            second.store(out.add(w + 16));
            i += 16;
            w += 32;
            continue;
        }
        let lead3 = bytes.ge8(0xE0);
        if bytes.ge8(0xF0).high_bits() != 0 {
            // 4-byte sequences: continue with the scalar code for a while
            let (consumed, written) = utf8_to_utf16_scalar(
                input.get_unchecked(i..),
                big_endian,
                out.add(w),
                cap - w,
                SCALAR_RUN,
            );
            i += consumed;
            w += written;
            if consumed < SCALAR_RUN && i < len {
                break;
            }
            continue;
        }
        let lead2 = lead3.and_not(bytes.ge8(0xC0));
        let continuation = bytes.and(V::splat8(0xC0)).eq8(V::splat8(0x80)).high_bits();
        let lead2_bits = lead2.high_bits();
        let lead3_bits = lead3.high_bits();
        // leave a sequence that continues into the next block for the next iteration
        let end: u32 = if (lead2_bits | lead3_bits) & 0x8000 != 0 {
            15
        } else if lead3_bits & 0x4000 != 0 {
            14
        } else {
            16
        };
        #[expect(clippy::cast_possible_truncation)]
        let keep = !continuation & (((1_u32 << end) - 1) as u16);

        let next1 = bytes.next1();
        let next2 = bytes.next2();
        let low6 = V::splat16(0x3F);
        // one half (8 positions) at a time, as `u16` lanes
        let half = |byte: V, n1: V, n2: V, is2: V, is3: V| -> V {
            let two = byte.and(V::splat16(0x1F)).shl16::<6>().or(n1.and(low6));
            let three = byte
                .and(V::splat16(0x0F))
                .shl16::<12>()
                .or(n1.and(low6).shl16::<6>())
                .or(n2.and(low6));
            is3.select(three, is2.select(two, byte))
        };
        let units0 = half(
            V::zip_lo8(bytes, zero),
            V::zip_lo8(next1, zero),
            V::zip_lo8(next2, zero),
            V::zip_lo8(lead2, lead2),
            V::zip_lo8(lead3, lead3),
        );
        let units1 = half(
            V::zip_hi8(bytes, zero),
            V::zip_hi8(next1, zero),
            V::zip_hi8(next2, zero),
            V::zip_hi8(lead2, lead2),
            V::zip_hi8(lead3, lead3),
        );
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
        compact0.store(out.add(w));
        w += 2 * keep0.count_ones() as usize;
        compact1.store(out.add(w));
        w += 2 * keep1.count_ones() as usize;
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
