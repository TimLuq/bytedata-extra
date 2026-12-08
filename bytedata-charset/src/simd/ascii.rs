//! Finding the end of a run of ASCII bytes.

use super::V128;

/// Returns the number of leading bytes in `bytes` that are ASCII, 32 bytes at a time.
#[cfg_attr(
    not(any(test, all(target_arch = "aarch64", target_endian = "little"))),
    expect(dead_code, reason = "only used on aarch64 and in the tests")
)]
#[inline(always)]
pub(super) unsafe fn ascii_prefix_len_generic<V: V128>(bytes: &[u8]) -> usize {
    let len = bytes.len();
    let ptr = bytes.as_ptr();
    let mut i = 0;
    while i + 32 <= len {
        let first = V::load(ptr.add(i));
        let second = V::load(ptr.add(i + 16));
        if first.or(second).any_high_bit() {
            let bits = u32::from(first.high_bits()) | (u32::from(second.high_bits()) << 16);
            return i + bits.trailing_zeros() as usize;
        }
        i += 32;
    }
    if i + 16 <= len {
        let bits = V::load(ptr.add(i)).high_bits();
        if bits != 0 {
            return i + bits.trailing_zeros() as usize;
        }
        i += 16;
    }
    i + crate::ascii7::ascii_prefix_len_const(bytes.get_unchecked(i..))
}

/// SIMD implementations of finding the end of a run of ASCII bytes for architectures
/// that are not handled directly by [`crate::ascii7`]. Returns `None` when there is none.
#[inline]
#[cfg_attr(
    not(all(target_arch = "aarch64", target_endian = "little")),
    expect(clippy::missing_const_for_fn, reason = "not const on aarch64")
)]
pub(crate) fn ascii_prefix_len_simd(bytes: &[u8]) -> Option<usize> {
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if bytes.len() >= 16 {
        // SAFETY: NEON is always available on aarch64.
        return Some(unsafe { ascii_prefix_len_generic::<super::aarch64::Neon>(bytes) });
    }
    let _: &[u8] = bytes;
    None
}
