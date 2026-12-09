//! Decoding and encoding ASCII-compatible single-byte code pages.
//!
//! Decoding maps bytes to UTF-16 code units through two 128-entry byte tables (the low and high bytes of the
//! code units of the bytes `0x80..=0xFF`), 16 bytes at a time, and then encodes them as UTF-8 by the
//! same vectorized encoder as is used for UTF-16.
//!
//! Encoding turns 16 bytes of UTF-8 at a time into a code unit per character by the same vectorized code as is
//! used for UTF-16, and maps the units to bytes through two 128-entry byte tables, each covering a window of 128
//! code points. The two windows holding the most characters cover all or almost all characters of most
//! code pages; the others are left to the scalar code.

#![cfg_attr(
    not(any(feature = "ascii7-compat", test)),
    expect(dead_code, reason = "only used by the ASCII-compatible code pages")
)]

use core::mem::MaybeUninit;

use super::V128;
use super::tables::COMPACT_8;
use super::utf16::{Utf8Block, block_units, store_utf8_bmp8};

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
    {
        #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
        let vbmi = tables.bmp && input.len() >= 16 && super::x86::has_avx512vbmi();
        #[cfg(not(all(target_arch = "x86_64", feature = "avx512bw")))]
        let vbmi = false;

        #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
        if vbmi {
            /// AVX-512 VBMI instantiation, for the 128-entry table lookups in a single instruction.
            #[target_feature(enable = "avx2,avx512f,avx512bw,avx512vbmi")]
            unsafe fn run(
                tables: &SingleByteTables,
                chars: &[char; 128],
                input: &[u8],
                out: *mut u8,
                cap: usize,
            ) -> (usize, usize) {
                decode_generic::<super::x86::SseVbmi>(tables, chars, input, out, cap)
            }
            // SAFETY: avx512vbmi, avx512bw and avx2 have been detected, and `out` is valid for `cap` bytes.
            (consumed, written) = unsafe { run(tables, chars, input, out, cap) };
        }

        if !vbmi && tables.bmp && input.len() >= 16 && is_x86_feature_detected!("avx2") {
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

/// Lookup tables for encoding to an ASCII-compatible single-byte code page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SingleByteEncodeTables {
    /// `bytes[k][cp & 0x7F]` is the byte of the code point `cp` in the window `windows[k]`, `0` when there is none.
    bytes: [[u8; 128]; 2],
    /// The code points shifted right by 7 of the two windows with the most characters, `u16::MAX` when unused.
    windows: [u16; 2],
    /// The lead bytes of the 2-byte UTF-8 sequences of the windows, with their lowest bit (which is part of the
    /// index into the window) cleared; `1` (which never matches) for a window that is unused or of 3-byte sequences.
    lead_keys: [u8; 2],
}

impl SingleByteEncodeTables {
    /// Build the tables for the characters of the bytes `0x80..=0xFF`, with `'\0'` for unmapped bytes.
    /// A character of several bytes is encoded as the first of them.
    #[must_use]
    pub(crate) const fn new(chars: &[char; 128]) -> Self {
        let mut windows = [u16::MAX; 2];
        let mut k = 0;
        while k < 2 {
            let mut best_count = 0;
            let mut i = 0;
            while i < 128 {
                let window = window_of(chars[i]);
                let taken = window == u16::MAX || (k == 1 && window == windows[0]);
                if !taken {
                    let mut count = 0;
                    let mut j = 0;
                    while j < 128 {
                        if window_of(chars[j]) == window {
                            count += 1;
                        }
                        j += 1;
                    }
                    if count > best_count {
                        best_count = count;
                        windows[k] = window;
                    }
                }
                i += 1;
            }
            k += 1;
        }
        let mut bytes = [[0_u8; 128]; 2];
        let mut i = 0;
        while i < 128 {
            let window = window_of(chars[i]);
            let mut table = 0;
            while table < 2 {
                let slot = &mut bytes[table][chars[i] as usize & 0x7F];
                if window != u16::MAX && window == windows[table] && *slot == 0 {
                    *slot = 0x80 | i as u8;
                }
                table += 1;
            }
            i += 1;
        }
        let mut lead_keys = [1_u8; 2];
        let mut table = 0;
        while table < 2 {
            // code points below `0x800` are 2-byte sequences `110ccccc 10cccccc`, whose lead holds the bits 6 to 10
            if windows[table] < 0x800 >> 7 {
                lead_keys[table] = 0xC0 | ((windows[table] as u8) << 1);
            }
            table += 1;
        }
        Self {
            bytes,
            windows,
            lead_keys,
        }
    }
}

/// The window of 128 code points of a character of the upper half of a code page,
/// `u16::MAX` for an unmapped byte and for characters that are not in the BMP or are ASCII.
const fn window_of(ch: char) -> u16 {
    let cp = ch as u32;
    if cp < 0x80 || cp > 0xFFFF {
        u16::MAX
    } else {
        (cp >> 7) as u16
    }
}

/// The per-position result of a block: the encoded bytes, and a bit mask of the positions whose
/// character is encoded (ASCII, or a character in the windows that the code page has).
struct Encoded<V> {
    bytes: V,
    encodable: u16,
}

/// Encode a block of ASCII and 2-byte sequences, working on bytes: for a 2-byte sequence
/// `110wwwwi 10iiiiii`, the bits `w` select the window and the bits `i` are the index into it.
#[inline(always)]
unsafe fn encode_block2<V: V128>(bytes: V, tables: &[[V; 8]; 2], lead_keys: [V; 2]) -> Encoded<V> {
    let upper = bytes.ge8(0x80);
    let index_high = bytes
        .and(V::splat8(1))
        .eq8(V::splat8(1))
        .and(V::splat8(0x40));
    let index = upper.select(index_high.or(bytes.next1().and(V::splat8(0x3F))), bytes);
    let key = bytes.and(V::splat8(0xFE));
    let in0 = key.eq8(lead_keys[0]);
    let in1 = key.eq8(lead_keys[1]);
    let found0 = V::lookup128(&tables[0], index);
    // most text only uses one window
    let found1 = if in1.any() {
        in1.and(V::lookup128(&tables[1], index))
    } else {
        V::zero()
    };
    let encoded = upper.select(in0.select(found0, found1), bytes);
    Encoded {
        bytes: encoded,
        encodable: !upper.high_bits() | !encoded.eq8(V::zero()).high_bits(),
    }
}

/// Encode a block of 1 to 3 byte sequences, working on the code units of the positions.
#[inline(always)]
unsafe fn encode_block3<V: V128>(
    bytes: V,
    block: &Utf8Block<V>,
    tables: &[[V; 8]; 2],
    windows: [V; 2],
) -> Encoded<V> {
    let (units0, units1) =
        block_units::<V, false>(bytes, block.lead2, block.lead3_plus, block.lead4);
    // per position, as bytes: the index into the windows, which is the unit itself for ASCII,
    // and whether the unit is ASCII or in either window
    let low7 = V::splat16(0x7F);
    let index = V::narrow16(units0.and(low7), units1.and(low7));
    let lanes = |mask0: V, mask1: V| {
        let byte = V::splat16(0xFF);
        V::narrow16(mask0.and(byte), mask1.and(byte))
    };
    let ascii = lanes(units0.lt16(0x80), units1.lt16(0x80));
    let (of0, of1) = (units0.shr16::<7>(), units1.shr16::<7>());
    let in0 = lanes(of0.eq16(windows[0]), of1.eq16(windows[0]));
    let in1 = lanes(of0.eq16(windows[1]), of1.eq16(windows[1]));
    let found0 = V::lookup128(&tables[0], index);
    let found1 = if in1.any() {
        in1.and(V::lookup128(&tables[1], index))
    } else {
        V::zero()
    };
    let encoded = ascii.select(index, in0.select(found0, found1));
    Encoded {
        bytes: encoded,
        encodable: ascii.high_bits() | !encoded.eq8(V::zero()).high_bits(),
    }
}

/// Store the bytes of `bytes` whose bits are set in `keep`, in order, at `out`.
/// Returns the number of bytes produced. Up to 24 bytes are written.
#[inline(always)]
unsafe fn store_kept<V: V128>(bytes: V, keep: u16, out: *mut u8) -> usize {
    #[expect(clippy::cast_possible_truncation)]
    let (keep0, keep1) = (keep as u8, (keep >> 8) as u8);
    let shuffle0 = V::load(COMPACT_8[usize::from(keep0)].bytes.as_ptr());
    let shuffle1 = V::load(COMPACT_8[usize::from(keep1)].bytes.as_ptr()).or(V::splat8(8));
    V::lookup16(bytes, shuffle0).store(out);
    let len0 = keep0.count_ones() as usize;
    V::lookup16(bytes, shuffle1).store(out.add(len0));
    len0 + keep1.count_ones() as usize
}

/// Finish a block: store its characters, and when one of them is outside the windows, encode it with `find`.
///
/// Returns `(consumed, written)`, or `None` with the bytes before an unencodable character consumed and written.
#[inline(always)]
unsafe fn finish_block<V: V128>(
    encoded: &Encoded<V>,
    keep: u16,
    end: u32,
    ptr: *const u8,
    out: *mut u8,
    find: &impl Fn(u32) -> Option<u8>,
) -> Result<(usize, usize), (usize, usize)> {
    let other = keep & !encoded.encodable;
    if other == 0 {
        return Ok((end as usize, store_kept(encoded.bytes, keep, out)));
    }
    // the characters before the first one that is not in the windows, then that one
    let at = other.trailing_zeros();
    let written = store_kept(encoded.bytes, keep & ((1 << at) - 1), out);
    let at = at as usize;
    let lead = u32::from(*ptr.add(at));
    let continuation = |n: usize| u32::from(*ptr.add(at + n)) & 0x3F;
    let (cp, len) = if lead < 0xE0 {
        (((lead & 0x1F) << 6) | continuation(1), 2)
    } else {
        (
            ((lead & 0x0F) << 12) | (continuation(1) << 6) | continuation(2),
            3,
        )
    };
    let byte = find(cp).ok_or((at, written))?;
    out.add(written).write(byte);
    Ok((at + len, written + 1))
}

/// Vectorized encoding, see [`encode_single_byte`]. May stop early, leaving the rest to the scalar code.
#[inline(always)]
pub(super) unsafe fn encode_generic<V: V128>(
    tables: &SingleByteEncodeTables,
    input: &[u8],
    out: *mut u8,
    cap: usize,
    find: &impl Fn(u32) -> Option<u8>,
) -> (usize, usize) {
    let mut found_tables = [[V::zero(); 8]; 2];
    let mut k = 0;
    while k < 2 {
        let mut t = 0;
        while t < 8 {
            found_tables[k][t] = V::load(tables.bytes[k].as_ptr().add(16 * t));
            t += 1;
        }
        k += 1;
    }
    let windows = tables.windows.map(|window| V::splat16(window));
    let lead_keys = tables.lead_keys.map(|key| V::splat8(key));
    let ptr = input.as_ptr();
    let len = input.len();
    let mut i = 0;
    let mut w = 0;
    while i + 16 <= len && cap - w >= 32 {
        let bytes = V::load(ptr.add(i));
        if !bytes.any_high_bit() {
            bytes.store(out.add(w));
            i += 16;
            w += 16;
            // long runs of ASCII 64 bytes at a time
            while i + 64 <= len && cap - w >= 64 {
                let [b0, b1, b2, b3] = [0, 16, 32, 48].map(|at| V::load(ptr.add(i + at)));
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
        let block = Utf8Block::new(bytes);
        if block.lead4_bits != 0 {
            // characters outside the BMP: left to the scalar code
            break;
        }
        // separate stores in both branches keep the general code from being speculated
        let step = if block.lead3_plus.any() {
            let encoded = encode_block3(bytes, &block, &found_tables, windows);
            finish_block(
                &encoded,
                block.keep,
                block.end,
                ptr.add(i),
                out.add(w),
                find,
            )
        } else {
            let encoded = encode_block2(bytes, &found_tables, lead_keys);
            finish_block(
                &encoded,
                block.keep,
                block.end,
                ptr.add(i),
                out.add(w),
                find,
            )
        };
        match step {
            Ok((consumed, written)) => {
                i += consumed;
                w += written;
            }
            Err((consumed, written)) => return (i + consumed, w + written),
        }
    }
    (i, w)
}

/// Encode UTF-8 to an ASCII-compatible single-byte code page with SIMD, given its tables and `find`, which
/// gives the byte of any code point that the code page has.
///
/// Returns `(consumed, written)` in bytes, or `None` when there is no SIMD support. Encoding stops on a character
/// boundary at the end of the input or earlier, such as at a character that can not be encoded, at a character
/// outside the BMP, or when the output has less than 32 bytes left: the scalar code is to continue from there.
#[inline]
pub(crate) fn encode_single_byte(
    tables: &SingleByteEncodeTables,
    input: &str,
    out: &mut [MaybeUninit<u8>],
    find: &impl Fn(u32) -> Option<u8>,
) -> Option<(usize, usize)> {
    let input = input.as_bytes();
    let cap = out.len();
    let out = out.as_mut_ptr().cast::<u8>();

    #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
    if super::x86::has_avx512vbmi() {
        /// AVX-512 VBMI instantiation, for the 128-entry table lookups in a single instruction.
        #[target_feature(enable = "avx2,avx512f,avx512bw,avx512vbmi")]
        unsafe fn run(
            tables: &SingleByteEncodeTables,
            input: &[u8],
            out: *mut u8,
            cap: usize,
            find: &impl Fn(u32) -> Option<u8>,
        ) -> (usize, usize) {
            encode_generic::<super::x86::SseVbmi>(tables, input, out, cap, find)
        }
        // SAFETY: the CPU features have been detected, the input is valid UTF-8, and `out` is valid for `cap` bytes.
        return Some(unsafe { run(tables, input, out, cap, find) });
    }

    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if is_x86_feature_detected!("avx2") {
        /// AVX2 instantiation.
        #[target_feature(enable = "avx2")]
        unsafe fn run(
            tables: &SingleByteEncodeTables,
            input: &[u8],
            out: *mut u8,
            cap: usize,
            find: &impl Fn(u32) -> Option<u8>,
        ) -> (usize, usize) {
            encode_generic::<super::x86::Sse>(tables, input, out, cap, find)
        }
        // SAFETY: avx2 has been detected, the input is valid UTF-8, and `out` is valid for `cap` bytes.
        return Some(unsafe { run(tables, input, out, cap, find) });
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    {
        // SAFETY: NEON is always available, the input is valid UTF-8, and `out` is valid for `cap` bytes.
        return Some(unsafe {
            encode_generic::<super::aarch64::Neon>(tables, input, out, cap, find)
        });
    }

    #[cfg_attr(
        all(target_arch = "aarch64", target_endian = "little"),
        expect(unreachable_code, reason = "NEON is always available")
    )]
    {
        let _: (&SingleByteEncodeTables, &[u8], *mut u8, usize, _) =
            (tables, input, out, cap, find);
        None
    }
}
