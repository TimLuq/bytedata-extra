//! A portable [`V128`] on plain arrays, used to test the generic algorithms independently of any CPU features.

use super::V128;

/// An emulated vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Emulated(pub(crate) [u8; 16]);

impl Emulated {
    fn map(self, fun: impl Fn(u8) -> u8) -> Self {
        Self(self.0.map(fun))
    }

    fn zip(self, other: Self, fun: impl Fn(u8, u8) -> u8) -> Self {
        let mut out = [0; 16];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = fun(self.0[i], other.0[i]);
        }
        Self(out)
    }

    fn lanes(self) -> [u16; 8] {
        let mut out = [0; 8];
        for (i, lane) in out.iter_mut().enumerate() {
            *lane = u16::from_le_bytes([self.0[2 * i], self.0[2 * i + 1]]);
        }
        out
    }

    fn from_lanes(lanes: [u16; 8]) -> Self {
        let mut out = [0; 16];
        for (i, lane) in lanes.iter().enumerate() {
            out[2 * i..2 * i + 2].copy_from_slice(&lane.to_le_bytes());
        }
        Self(out)
    }

    fn map16(self, fun: impl Fn(u16) -> u16) -> Self {
        Self::from_lanes(self.lanes().map(fun))
    }

    /// Bytes `concat(prev, self)[16 - n + i]`.
    fn prev(self, prev: Self, n: usize) -> Self {
        let mut all = [0; 32];
        all[..16].copy_from_slice(&prev.0);
        all[16..].copy_from_slice(&self.0);
        let mut out = [0; 16];
        out.copy_from_slice(&all[16 - n..32 - n]);
        Self(out)
    }

    fn next(self, n: usize) -> Self {
        let mut out = [0; 16];
        out[..16 - n].copy_from_slice(&self.0[n..]);
        Self(out)
    }
}

impl V128 for Emulated {
    unsafe fn load(ptr: *const u8) -> Self {
        // SAFETY: the caller guarantees 16 readable bytes.
        Self(unsafe { ptr.cast::<[u8; 16]>().read_unaligned() })
    }
    unsafe fn store(self, ptr: *mut u8) {
        // SAFETY: the caller guarantees 16 writable bytes.
        unsafe { ptr.cast::<[u8; 16]>().write_unaligned(self.0) };
    }
    unsafe fn splat8(byte: u8) -> Self {
        Self([byte; 16])
    }
    unsafe fn splat16(value: u16) -> Self {
        Self::from_lanes([value; 8])
    }
    unsafe fn zero() -> Self {
        Self([0; 16])
    }
    unsafe fn and(self, other: Self) -> Self {
        self.zip(other, |a, b| a & b)
    }
    unsafe fn or(self, other: Self) -> Self {
        self.zip(other, |a, b| a | b)
    }
    unsafe fn xor(self, other: Self) -> Self {
        self.zip(other, |a, b| a ^ b)
    }
    unsafe fn select(self, if_set: Self, if_clear: Self) -> Self {
        let mut out = [0; 16];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = (self.0[i] & if_set.0[i]) | (!self.0[i] & if_clear.0[i]);
        }
        Self(out)
    }
    unsafe fn ge8(self, bound: u8) -> Self {
        self.map(|a| if a >= bound { 0xFF } else { 0 })
    }
    unsafe fn any_high_bit(self) -> bool {
        self.0.iter().any(|&byte| byte >= 0x80)
    }
    unsafe fn lookup128(tables: &[Self; 8], idx: Self) -> Self {
        idx.map(|i| {
            let i = usize::from(i);
            if i < 128 { tables[i / 16].0[i % 16] } else { 0 }
        })
    }
    unsafe fn and_not(self, other: Self) -> Self {
        self.zip(other, |a, b| !a & b)
    }
    unsafe fn eq8(self, other: Self) -> Self {
        self.zip(other, |a, b| if a == b { 0xFF } else { 0 })
    }
    unsafe fn subs8(self, other: Self) -> Self {
        self.zip(other, u8::saturating_sub)
    }
    unsafe fn shr4_8(self) -> Self {
        self.map(|a| a >> 4)
    }
    unsafe fn high_bits(self) -> u16 {
        let mut bits = 0;
        for (i, byte) in self.0.iter().enumerate() {
            bits |= u16::from(byte >> 7) << i;
        }
        bits
    }
    unsafe fn any(self) -> bool {
        self.0.iter().any(|&byte| byte != 0)
    }
    unsafe fn lookup16(table: Self, idx: Self) -> Self {
        idx.map(|i| if i < 16 { table.0[usize::from(i)] } else { 0 })
    }
    unsafe fn prev1(self, prev: Self) -> Self {
        self.prev(prev, 1)
    }
    unsafe fn prev2(self, prev: Self) -> Self {
        self.prev(prev, 2)
    }
    unsafe fn prev3(self, prev: Self) -> Self {
        self.prev(prev, 3)
    }
    unsafe fn next1(self) -> Self {
        self.next(1)
    }
    unsafe fn next2(self) -> Self {
        self.next(2)
    }
    unsafe fn shr16<const N: i32>(self) -> Self {
        self.map16(|a| a >> N)
    }
    unsafe fn shl16<const N: i32>(self) -> Self {
        self.map16(|a| a << N)
    }
    unsafe fn lt16(self, bound: u16) -> Self {
        self.map16(|a| if a < bound { 0xFFFF } else { 0 })
    }
    unsafe fn eq16(self, other: Self) -> Self {
        let other = other.lanes();
        let mut lanes = self.lanes();
        for (i, lane) in lanes.iter_mut().enumerate() {
            *lane = if *lane == other[i] { 0xFFFF } else { 0 };
        }
        Self::from_lanes(lanes)
    }
    unsafe fn mask16(self) -> u8 {
        let mut bits = 0;
        for (i, lane) in self.lanes().iter().enumerate() {
            bits |= u8::from(*lane != 0) << i;
        }
        bits
    }
    unsafe fn narrow16(lo: Self, hi: Self) -> Self {
        let mut out = [0; 16];
        for (i, lane) in lo.lanes().iter().chain(hi.lanes().iter()).enumerate() {
            assert!(*lane < 0x100, "narrowed lanes must fit in a byte");
            out[i] = *lane as u8;
        }
        Self(out)
    }
    unsafe fn zip_lo16(a: Self, b: Self) -> Self {
        let (a, b) = (a.lanes(), b.lanes());
        Self::from_lanes([a[0], b[0], a[1], b[1], a[2], b[2], a[3], b[3]])
    }
    unsafe fn zip_hi16(a: Self, b: Self) -> Self {
        let (a, b) = (a.lanes(), b.lanes());
        Self::from_lanes([a[4], b[4], a[5], b[5], a[6], b[6], a[7], b[7]])
    }
    unsafe fn zip_lo8(a: Self, b: Self) -> Self {
        let mut out = [0; 16];
        for i in 0..8 {
            out[2 * i] = a.0[i];
            out[2 * i + 1] = b.0[i];
        }
        Self(out)
    }
    unsafe fn zip_hi8(a: Self, b: Self) -> Self {
        let mut out = [0; 16];
        for i in 0..8 {
            out[2 * i] = a.0[8 + i];
            out[2 * i + 1] = b.0[8 + i];
        }
        Self(out)
    }
    unsafe fn swap16(self) -> Self {
        self.map16(u16::swap_bytes)
    }
    unsafe fn add16(self, other: Self) -> Self {
        let other = other.lanes();
        let mut lanes = self.lanes();
        for (i, lane) in lanes.iter_mut().enumerate() {
            *lane = lane.wrapping_add(other[i]);
        }
        Self::from_lanes(lanes)
    }
    unsafe fn store_widened(self, out: *mut u8, big_endian: bool) {
        for (i, &byte) in self.0.iter().enumerate() {
            let unit = u16::from(byte);
            let bytes = if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            };
            // SAFETY: the caller guarantees 32 writable bytes.
            unsafe { out.add(2 * i).cast::<[u8; 2]>().write(bytes) };
        }
    }
}
