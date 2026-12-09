//! SIMD implementations shared by the charsets.
//!
//! Most algorithms are written once, generically over the 128-bit vector abstraction [`V128`],
//! and instantiated for every supported backend:
//!
//! - x86/x86-64: SSE up to SSE4.1, compiled inside functions that enable AVX2 after runtime detection,
//! - aarch64 (little endian): NEON, which is always available,
//! - tests: a portable emulation on plain arrays, used to check the algorithms themselves.
//!
//! The UTF-8 validator additionally has dedicated 256-bit AVX2 and 512-bit AVX-512 versions in [`utf8_x86`],
//! and UTF-16 to UTF-8 transcoding a 512-bit AVX-512 VBMI2 version in `utf16_avx512`.

#![cfg_attr(
    any(
        not(feature = "alloc"),
        not(any(
            all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"),
            all(target_arch = "aarch64", target_endian = "little")
        ))
    ),
    allow(
        dead_code,
        unused_imports,
        unused_variables,
        reason = "the bulk conversions need `alloc`, and the generic SIMD algorithms a platform implementation"
    )
)]
#![allow(
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block,
    clippy::inline_always,
    clippy::redundant_pub_crate,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_ptr_alignment,
    clippy::default_numeric_fallback,
    clippy::min_ident_chars,
    clippy::missing_const_for_fn,
    clippy::unnecessary_safety_doc,
    clippy::integer_division,
    clippy::semicolon_outside_block,
    unsafe_op_in_unsafe_fn,
    reason = "the SIMD primitives are thin, always inlined wrappers around intrinsics, and tables are built with casts"
)]

#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
pub(crate) mod utf8_x86;

#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
mod x86;

#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod aarch64;

#[cfg(test)]
mod emulated;

mod ascii;
#[cfg(all(feature = "java", feature = "alloc"))]
mod mutf8;
mod single_byte;
mod tables;
mod utf16;
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
mod utf16_avx512;
mod utf8_validate;

#[cfg(test)]
mod tests;

pub(crate) use ascii::ascii_prefix_len_simd;
#[cfg(all(feature = "java", feature = "alloc"))]
pub(crate) use mutf8::copy_until_surrogate;
#[cfg_attr(
    not(any(feature = "ascii7-compat", test)),
    expect(
        unused_imports,
        reason = "only used by the ASCII-compatible code pages"
    )
)]
pub(crate) use single_byte::{
    SingleByteEncodeTables, SingleByteTables, decode_single_byte, encode_single_byte,
};
pub(crate) use utf8_validate::utf8_valid_start;
#[cfg(all(feature = "java", feature = "alloc"))]
pub(crate) use utf8_validate::utf8_valid_start_surrogates;
pub(crate) use utf16::{utf8_to_utf16, utf16_to_utf8};

/// A 128-bit vector, viewed as 16 `u8` lanes or 8 `u16` lanes (in native little-endian order).
///
/// ## Safety
///
/// All methods are `unsafe` as implementations may use instructions that require CPU features.
/// Callers must only use an implementation when its required features are available,
/// which is ensured by only instantiating the generic algorithms from the dispatch functions.
#[cfg_attr(
    not(any(test, all(target_arch = "aarch64", target_endian = "little"))),
    expect(
        dead_code,
        reason = "some operations are only used by the aarch64 UTF-8 validator and the tests"
    )
)]
pub(crate) trait V128: Copy {
    /// Load 16 bytes from an unaligned pointer.
    unsafe fn load(ptr: *const u8) -> Self;
    /// Store 16 bytes to an unaligned pointer.
    unsafe fn store(self, ptr: *mut u8);
    /// All bytes set to `byte`.
    unsafe fn splat8(byte: u8) -> Self;
    /// All `u16` lanes set to `value`.
    unsafe fn splat16(value: u16) -> Self;
    /// All bits cleared.
    unsafe fn zero() -> Self;

    /// Bitwise and.
    unsafe fn and(self, other: Self) -> Self;
    /// Bitwise or.
    unsafe fn or(self, other: Self) -> Self;
    /// Bitwise exclusive or.
    unsafe fn xor(self, other: Self) -> Self;
    /// Lane-wise select: bits from `if_set` where `self` is set, otherwise from `if_clear`.
    #[inline(always)]
    unsafe fn select(self, if_set: Self, if_clear: Self) -> Self {
        self.and(if_set).or(self.and_not(if_clear))
    }
    /// `!self & other`
    unsafe fn and_not(self, other: Self) -> Self;

    /// Byte lanes: `0xFF` where equal, otherwise `0`.
    unsafe fn eq8(self, other: Self) -> Self;
    /// Byte lanes: saturating unsigned subtraction.
    unsafe fn subs8(self, other: Self) -> Self;
    /// Byte lanes: logical shift right by 4.
    unsafe fn shr4_8(self) -> Self;
    /// Byte lanes: unsigned `self >= bound`, as `0xFF` or `0`.
    #[inline(always)]
    unsafe fn ge8(self, bound: u8) -> Self {
        // `bound - self` saturates to 0 exactly when `self >= bound`
        Self::splat8(bound).subs8(self).eq8(Self::zero())
    }

    /// Bit `i` is set when the high bit of byte `i` is set.
    unsafe fn high_bits(self) -> u16;
    /// Whether the high bit of any byte is set.
    #[inline(always)]
    unsafe fn any_high_bit(self) -> bool {
        self.high_bits() != 0
    }
    /// Whether any bit is set.
    unsafe fn any(self) -> bool;

    /// Table lookup: `out[i] = table[idx[i]]` for `idx[i] < 16`, `0` when `idx[i] == 0xFF`.
    unsafe fn lookup16(table: Self, idx: Self) -> Self;
    /// Table lookup in 128 entries: `out[i] = tables[idx[i] / 16][idx[i] % 16]` for `idx[i] < 128`.
    #[inline(always)]
    unsafe fn lookup128(tables: &[Self; 8], idx: Self) -> Self {
        lookup128_nibbles(tables, idx)
    }

    /// The bytes of `prev` and `self` concatenated, shifted to give each lane the byte 1 position before it.
    unsafe fn prev1(self, prev: Self) -> Self;
    /// Like [`V128::prev1`] but 2 positions before.
    unsafe fn prev2(self, prev: Self) -> Self;
    /// Like [`V128::prev1`] but 3 positions before.
    unsafe fn prev3(self, prev: Self) -> Self;
    /// Each lane gets the byte 1 position after it, with zero shifted in at the end.
    unsafe fn next1(self) -> Self;
    /// Each lane gets the byte 2 positions after it, with zeros shifted in at the end.
    unsafe fn next2(self) -> Self;

    /// `u16` lanes: logical shift right.
    unsafe fn shr16<const N: i32>(self) -> Self;
    /// `u16` lanes: shift left.
    unsafe fn shl16<const N: i32>(self) -> Self;
    /// `u16` lanes: unsigned `self < bound`, as `0xFFFF` or `0`. `bound` must not be `0`.
    unsafe fn lt16(self, bound: u16) -> Self;
    /// `u16` lanes: `0xFFFF` where equal, otherwise `0`.
    unsafe fn eq16(self, other: Self) -> Self;
    /// Bit `i` is set when `u16` lane `i` is set (lanes must be `0xFFFF` or `0`).
    unsafe fn mask16(self) -> u8;
    /// Narrow the `u16` lanes of `lo` and `hi` (all `< 0x100`) into one vector of bytes.
    unsafe fn narrow16(lo: Self, hi: Self) -> Self;
    /// Interleave the low halves: `u16` lanes `[a0, b0, a1, b1, a2, b2, a3, b3]`.
    unsafe fn zip_lo16(a: Self, b: Self) -> Self;
    /// Interleave the high halves: `u16` lanes `[a4, b4, a5, b5, a6, b6, a7, b7]`.
    unsafe fn zip_hi16(a: Self, b: Self) -> Self;
    /// Interleave the low halves of the bytes: `[a0, b0, a1, b1, ..., a7, b7]`.
    unsafe fn zip_lo8(a: Self, b: Self) -> Self;
    /// Interleave the high halves of the bytes: `[a8, b8, ..., a15, b15]`.
    unsafe fn zip_hi8(a: Self, b: Self) -> Self;
    /// Swap the bytes of every `u16` lane.
    unsafe fn swap16(self) -> Self;
    /// `u16` lanes: wrapping addition.
    unsafe fn add16(self, other: Self) -> Self;
    /// Zero-extend the 16 bytes to `u16` and store them as 32 bytes at `out`,
    /// in big-endian byte order when `big_endian` is set and little-endian otherwise.
    #[inline(always)]
    unsafe fn store_widened(self, out: *mut u8, big_endian: bool) {
        let zero = Self::zero();
        if big_endian {
            Self::zip_lo8(zero, self).store(out);
            Self::zip_hi8(zero, self).store(out.add(16));
        } else {
            Self::zip_lo8(self, zero).store(out);
            Self::zip_hi8(self, zero).store(out.add(16));
        }
    }
}

/// [`V128::lookup128`] from 16-entry lookups: one per table, each selected by the high nibble of the index.
#[inline(always)]
pub(crate) unsafe fn lookup128_nibbles<V: V128>(tables: &[V; 8], idx: V) -> V {
    let high = idx.and(V::splat8(0x70));
    let low = idx.and(V::splat8(0x0F));
    let mut out = V::zero();
    let mut i = 0;
    while i < 8 {
        #[expect(clippy::cast_possible_truncation)]
        let select = high.eq8(V::splat8((i as u8) << 4));
        out = out.or(select.and(V::lookup16(tables[i], low)));
        i += 1;
    }
    out
}
