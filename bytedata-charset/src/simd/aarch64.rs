//! [`V128`] for little-endian aarch64 using NEON, which is part of the baseline of the architecture.

use core::arch::aarch64::{
    uint8x16_t, uint8x16x4_t, vaddq_u16, vaddv_u8, vaddvq_u16, vandq_u8, vandq_u16, vbicq_u8,
    vceqq_u8, vceqq_u16, vcltq_u16, vcltzq_s8, vcombine_u8, vdupq_n_u8, vdupq_n_u16, veorq_u8,
    vextq_u8, vget_high_u8, vget_low_u8, vld1q_u8, vld1q_u16, vmaxvq_u8, vmovn_u16, vorrq_u8,
    vqsubq_u8, vqtbl1q_u8, vqtbl4q_u8, vqtbx4q_u8, vreinterpretq_s8_u8, vreinterpretq_u8_u16,
    vreinterpretq_u16_u8, vrev16q_u8, vshlq_n_u16, vshrq_n_u8, vshrq_n_u16, vst1q_u8, vsubq_u8,
    vzip1q_u8, vzip1q_u16, vzip2q_u8, vzip2q_u16,
};

use super::V128;

/// A NEON register.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(crate) struct Neon(uint8x16_t);

impl Neon {
    #[inline(always)]
    unsafe fn u16(self) -> core::arch::aarch64::uint16x8_t {
        vreinterpretq_u16_u8(self.0)
    }

    #[inline(always)]
    unsafe fn from_u16(value: core::arch::aarch64::uint16x8_t) -> Self {
        Self(vreinterpretq_u8_u16(value))
    }
}

/// Bit weights for turning a byte mask into a bit mask.
static BYTE_WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
/// Bit weights for turning a `u16` lane mask into a bit mask.
static LANE_WEIGHTS: [u16; 8] = [1, 2, 4, 8, 16, 32, 64, 128];

impl V128 for Neon {
    #[inline(always)]
    unsafe fn load(ptr: *const u8) -> Self {
        Self(vld1q_u8(ptr))
    }
    #[inline(always)]
    unsafe fn store(self, ptr: *mut u8) {
        vst1q_u8(ptr, self.0);
    }
    #[inline(always)]
    unsafe fn splat8(byte: u8) -> Self {
        Self(vdupq_n_u8(byte))
    }
    #[inline(always)]
    unsafe fn splat16(value: u16) -> Self {
        Self::from_u16(vdupq_n_u16(value))
    }
    #[inline(always)]
    unsafe fn zero() -> Self {
        Self(vdupq_n_u8(0))
    }
    #[inline(always)]
    unsafe fn and(self, other: Self) -> Self {
        Self(vandq_u8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn or(self, other: Self) -> Self {
        Self(vorrq_u8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn xor(self, other: Self) -> Self {
        Self(veorq_u8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn and_not(self, other: Self) -> Self {
        // `vbic(a, b)` is `a & !b`
        Self(vbicq_u8(other.0, self.0))
    }
    #[inline(always)]
    unsafe fn eq8(self, other: Self) -> Self {
        Self(vceqq_u8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn subs8(self, other: Self) -> Self {
        Self(vqsubq_u8(self.0, other.0))
    }
    #[inline(always)]
    unsafe fn shr4_8(self) -> Self {
        Self(vshrq_n_u8::<4>(self.0))
    }
    #[inline(always)]
    unsafe fn high_bits(self) -> u16 {
        let set = vcltzq_s8(vreinterpretq_s8_u8(self.0));
        let weighted = vandq_u8(set, vld1q_u8(BYTE_WEIGHTS.as_ptr()));
        let low = u16::from(vaddv_u8(vget_low_u8(weighted)));
        let high = u16::from(vaddv_u8(vget_high_u8(weighted)));
        low | (high << 8)
    }
    #[inline(always)]
    unsafe fn any_high_bit(self) -> bool {
        vmaxvq_u8(self.0) >= 0x80
    }
    #[inline(always)]
    unsafe fn any(self) -> bool {
        vmaxvq_u8(self.0) != 0
    }
    #[inline(always)]
    unsafe fn lookup16(table: Self, idx: Self) -> Self {
        // `tbl` yields zero for out of range indices, such as `0xFF`
        Self(vqtbl1q_u8(table.0, idx.0))
    }
    #[inline(always)]
    unsafe fn lookup128(tables: &[Self; 8], idx: Self) -> Self {
        let first = uint8x16x4_t(tables[0].0, tables[1].0, tables[2].0, tables[3].0);
        let second = uint8x16x4_t(tables[4].0, tables[5].0, tables[6].0, tables[7].0);
        let out = vqtbl4q_u8(first, idx.0);
        // `tbx` keeps the existing lane for out of range indices
        Self(vqtbx4q_u8(out, second, vsubq_u8(idx.0, vdupq_n_u8(64))))
    }
    #[inline(always)]
    unsafe fn prev1(self, prev: Self) -> Self {
        Self(vextq_u8::<15>(prev.0, self.0))
    }
    #[inline(always)]
    unsafe fn prev2(self, prev: Self) -> Self {
        Self(vextq_u8::<14>(prev.0, self.0))
    }
    #[inline(always)]
    unsafe fn prev3(self, prev: Self) -> Self {
        Self(vextq_u8::<13>(prev.0, self.0))
    }
    #[inline(always)]
    unsafe fn next1(self) -> Self {
        Self(vextq_u8::<1>(self.0, vdupq_n_u8(0)))
    }
    #[inline(always)]
    unsafe fn next2(self) -> Self {
        Self(vextq_u8::<2>(self.0, vdupq_n_u8(0)))
    }
    #[inline(always)]
    unsafe fn shr16<const N: i32>(self) -> Self {
        Self::from_u16(vshrq_n_u16::<N>(self.u16()))
    }
    #[inline(always)]
    unsafe fn shl16<const N: i32>(self) -> Self {
        Self::from_u16(vshlq_n_u16::<N>(self.u16()))
    }
    #[inline(always)]
    unsafe fn lt16(self, bound: u16) -> Self {
        Self::from_u16(vcltq_u16(self.u16(), vdupq_n_u16(bound)))
    }
    #[inline(always)]
    unsafe fn eq16(self, other: Self) -> Self {
        Self::from_u16(vceqq_u16(self.u16(), other.u16()))
    }
    #[inline(always)]
    unsafe fn mask16(self) -> u8 {
        let weighted = vandq_u16(self.u16(), vld1q_u16(LANE_WEIGHTS.as_ptr()));
        #[expect(clippy::cast_possible_truncation)]
        let bits = vaddvq_u16(weighted) as u8;
        bits
    }
    #[inline(always)]
    unsafe fn narrow16(lo: Self, hi: Self) -> Self {
        Self(vcombine_u8(vmovn_u16(lo.u16()), vmovn_u16(hi.u16())))
    }
    #[inline(always)]
    unsafe fn zip_lo16(a: Self, b: Self) -> Self {
        Self::from_u16(vzip1q_u16(a.u16(), b.u16()))
    }
    #[inline(always)]
    unsafe fn zip_hi16(a: Self, b: Self) -> Self {
        Self::from_u16(vzip2q_u16(a.u16(), b.u16()))
    }
    #[inline(always)]
    unsafe fn zip_lo8(a: Self, b: Self) -> Self {
        Self(vzip1q_u8(a.0, b.0))
    }
    #[inline(always)]
    unsafe fn zip_hi8(a: Self, b: Self) -> Self {
        Self(vzip2q_u8(a.0, b.0))
    }
    #[inline(always)]
    unsafe fn swap16(self) -> Self {
        Self(vrev16q_u8(self.0))
    }
    #[inline(always)]
    unsafe fn add16(self, other: Self) -> Self {
        Self::from_u16(vaddq_u16(self.u16(), other.u16()))
    }
}
