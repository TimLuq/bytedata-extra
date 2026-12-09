//! [`V128`] for x86 using SSE2 to SSE4.1 instructions.
//!
//! The generic algorithms are only instantiated with [`Sse`] inside functions that enable AVX2
//! (which implies all of the SSE extensions used here) after runtime detection.
//! Operations that produce more than 128 bits, such as [`V128::store_widened`], use AVX2 directly.
//!
//! [`SseVbmi`] additionally uses AVX-512 VBMI for [`V128::lookup128`], and is only instantiated inside
//! functions that enable it (with AVX-512F, AVX-512BW and AVX2) after runtime detection.

#[cfg(target_arch = "x86")]
use core::arch::x86 as arch;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64 as arch;

use arch::{
    __m128i, __m256i, _mm_add_epi16, _mm_alignr_epi8, _mm_and_si128, _mm_andnot_si128,
    _mm_cmpeq_epi8, _mm_cmpeq_epi16, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
    _mm_packs_epi16, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_setr_epi8,
    _mm_setzero_si128, _mm_shuffle_epi8, _mm_slli_epi16, _mm_srli_epi16, _mm_srli_si128,
    _mm_storeu_si128, _mm_subs_epu8, _mm_subs_epu16, _mm_testz_si128, _mm_unpackhi_epi8,
    _mm_unpackhi_epi16, _mm_unpacklo_epi8, _mm_unpacklo_epi16, _mm_xor_si128, _mm256_cvtepu8_epi16,
    _mm256_slli_epi16, _mm256_storeu_si256,
};

use super::V128;

/// An SSE register, with `VBMI` set when AVX-512 VBMI may be used.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(crate) struct SseImpl<const VBMI: bool>(__m128i);

/// An SSE register for use where AVX2 is enabled.
pub(crate) type Sse = SseImpl<false>;

/// An SSE register for use where AVX-512 VBMI (and AVX-512F, AVX-512BW and AVX2) is enabled.
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
pub(crate) type SseVbmi = SseImpl<true>;

/// Cached runtime detection of everything [`SseVbmi`] requires.
#[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
#[inline]
pub(crate) fn has_avx512vbmi() -> bool {
    is_x86_feature_detected!("avx512vbmi")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("avx2")
}

#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
impl<const VBMI: bool> V128 for SseImpl<VBMI> {
    #[inline(always)]
    unsafe fn load(ptr: *const u8) -> Self {
        Self(_mm_loadu_si128(ptr.cast::<__m128i>()))
    }
    #[inline(always)]
    unsafe fn store(self, ptr: *mut u8) {
        _mm_storeu_si128(ptr.cast::<__m128i>(), self.0);
    }
    #[inline(always)]
    unsafe fn splat8(byte: u8) -> Self {
        Self(_mm_set1_epi8(byte as i8))
    }
    #[inline(always)]
    unsafe fn splat16(value: u16) -> Self {
        Self(_mm_set1_epi16(value as i16))
    }
    #[inline(always)]
    unsafe fn zero() -> Self {
        Self(_mm_setzero_si128())
    }
    #[inline(always)]
    unsafe fn and(self, other: Self) -> Self {
        Self(_mm_and_si128(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn or(self, other: Self) -> Self {
        Self(_mm_or_si128(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn xor(self, other: Self) -> Self {
        Self(_mm_xor_si128(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn and_not(self, other: Self) -> Self {
        Self(_mm_andnot_si128(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn eq8(self, other: Self) -> Self {
        Self(_mm_cmpeq_epi8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn subs8(self, other: Self) -> Self {
        Self(_mm_subs_epu8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn shr4_8(self) -> Self {
        Self(_mm_and_si128(
            _mm_srli_epi16::<4>(self.0),
            _mm_set1_epi8(0x0F),
        ))
    }
    #[inline(always)]
    unsafe fn high_bits(self) -> u16 {
        _mm_movemask_epi8(self.0) as u16
    }
    #[inline(always)]
    unsafe fn any(self) -> bool {
        _mm_testz_si128(self.0, self.0) == 0
    }
    #[inline(always)]
    unsafe fn lookup16(table: Self, idx: Self) -> Self {
        // `pshufb` yields zero for indices with the high bit set, such as `0xFF`
        Self(_mm_shuffle_epi8(table.0, idx.0))
    }
    #[inline(always)]
    unsafe fn lookup128(tables: &[Self; 8], idx: Self) -> Self {
        #[cfg(all(target_arch = "x86_64", feature = "avx512bw"))]
        if VBMI {
            use arch::{
                __m512i, _mm512_castsi128_si512, _mm512_castsi512_si128, _mm512_loadu_si512,
                _mm512_permutex2var_epi8,
            };
            // the 8 tables are 128 contiguous bytes: a single `vpermi2b` over two registers, using the
            // low 7 bits of each index; the upper lanes of the index register are don't-cares
            let at = tables.as_ptr().cast::<__m512i>();
            let first = _mm512_loadu_si512(at);
            let second = _mm512_loadu_si512(at.add(1));
            let found = _mm512_permutex2var_epi8(first, _mm512_castsi128_si512(idx.0), second);
            return Self(_mm512_castsi512_si128(found));
        }
        super::lookup128_nibbles(tables, idx)
    }
    #[inline(always)]
    unsafe fn prev1(self, prev: Self) -> Self {
        Self(_mm_alignr_epi8::<15>(self.0, prev.0))
    }
    #[inline(always)]
    unsafe fn prev2(self, prev: Self) -> Self {
        Self(_mm_alignr_epi8::<14>(self.0, prev.0))
    }
    #[inline(always)]
    unsafe fn prev3(self, prev: Self) -> Self {
        Self(_mm_alignr_epi8::<13>(self.0, prev.0))
    }
    #[inline(always)]
    unsafe fn next1(self) -> Self {
        Self(_mm_srli_si128::<1>(self.0))
    }
    #[inline(always)]
    unsafe fn next2(self) -> Self {
        Self(_mm_srli_si128::<2>(self.0))
    }
    #[inline(always)]
    unsafe fn shr16<const N: i32>(self) -> Self {
        Self(_mm_srli_epi16::<N>(self.0))
    }
    #[inline(always)]
    unsafe fn shl16<const N: i32>(self) -> Self {
        Self(_mm_slli_epi16::<N>(self.0))
    }
    #[inline(always)]
    unsafe fn lt16(self, bound: u16) -> Self {
        // `self < bound` exactly when `self - (bound - 1)` saturates to zero
        let diff = _mm_subs_epu16(self.0, _mm_set1_epi16((bound - 1) as i16));
        Self(_mm_cmpeq_epi16(diff, _mm_setzero_si128()))
    }
    #[inline(always)]
    unsafe fn eq16(self, other: Self) -> Self {
        Self(_mm_cmpeq_epi16(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn mask16(self) -> u8 {
        // signed saturation keeps `0xFFFF` as `0xFF` and `0` as `0`
        _mm_movemask_epi8(_mm_packs_epi16(self.0, _mm_setzero_si128())) as u8
    }
    #[inline(always)]
    unsafe fn narrow16(lo: Self, hi: Self) -> Self {
        Self(_mm_packus_epi16(lo.0, hi.0))
    }
    #[inline(always)]
    unsafe fn zip_lo16(a: Self, b: Self) -> Self {
        Self(_mm_unpacklo_epi16(a.0, b.0))
    }
    #[inline(always)]
    unsafe fn zip_hi16(a: Self, b: Self) -> Self {
        Self(_mm_unpackhi_epi16(a.0, b.0))
    }
    #[inline(always)]
    unsafe fn zip_lo8(a: Self, b: Self) -> Self {
        Self(_mm_unpacklo_epi8(a.0, b.0))
    }
    #[inline(always)]
    unsafe fn zip_hi8(a: Self, b: Self) -> Self {
        Self(_mm_unpackhi_epi8(a.0, b.0))
    }
    #[inline(always)]
    unsafe fn swap16(self) -> Self {
        let order = _mm_setr_epi8(1, 0, 3, 2, 5, 4, 7, 6, 9, 8, 11, 10, 13, 12, 15, 14);
        Self(_mm_shuffle_epi8(self.0, order))
    }
    #[inline(always)]
    unsafe fn add16(self, other: Self) -> Self {
        Self(_mm_add_epi16(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn store_widened(self, out: *mut u8, big_endian: bool) {
        // a single 256-bit `vpmovzxbw` and store, as this type is only used where AVX2 is enabled
        let wide = _mm256_cvtepu8_epi16(self.0);
        // a zero-extended byte shifted into the high half is its big-endian representation
        let wide = if big_endian {
            _mm256_slli_epi16::<8>(wide)
        } else {
            wide
        };
        _mm256_storeu_si256(out.cast::<__m256i>(), wide);
    }
}
