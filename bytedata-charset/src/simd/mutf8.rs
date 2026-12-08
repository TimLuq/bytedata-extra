//! Helpers for decoding Modified UTF-8.

use super::V128;

/// Whether `bytes[at..]` starts with a UTF-16 surrogate encoded as a 3-byte sequence (`ED A0..=BF`).
#[inline(always)]
fn is_surrogate_at(bytes: &[u8], at: usize) -> bool {
    matches!(bytes.get(at..at + 2), Some(&[0xED, 0xA0..=0xBF]))
}

/// Scalar [`copy_until_surrogate`] from `start`, where everything before `start` has been copied.
///
/// ## Safety
///
/// As for [`copy_until_surrogate`].
unsafe fn copy_until_surrogate_scalar(bytes: &[u8], dst: *mut u8, start: usize) -> usize {
    let end = (start..bytes.len())
        .find(|&at| is_surrogate_at(bytes, at))
        .unwrap_or(bytes.len());
    // SAFETY: `start <= end <= bytes.len()`, and `dst` is valid for `bytes.len()` bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr().add(start), dst.add(start), end - start);
    }
    end
}

/// Vectorized [`copy_until_surrogate`].
///
/// ## Safety
///
/// As for [`copy_until_surrogate`], and the vector operations must be supported.
#[cfg_attr(
    not(any(test, all(target_arch = "aarch64", target_endian = "little"))),
    expect(dead_code, reason = "only used on aarch64 and in the tests")
)]
#[inline(always)]
unsafe fn copy_until_surrogate_generic<V: V128>(bytes: &[u8], dst: *mut u8) -> usize {
    let ptr = bytes.as_ptr();
    let len = bytes.len();
    let mut at = 0;
    // SAFETY: every load and store is within the first `len` bytes, as the second bytes of
    // a block are loaded at an offset of one with `at + 17 <= len`; the caller guarantees the rest.
    unsafe {
        let lead = V::splat8(0xED);
        while at + 65 <= len {
            let blocks = [
                V::load(ptr.add(at)),
                V::load(ptr.add(at + 16)),
                V::load(ptr.add(at + 32)),
                V::load(ptr.add(at + 48)),
            ];
            for (k, block) in blocks.into_iter().enumerate() {
                block.store(dst.add(at + 16 * k));
            }
            let leads = blocks.map(|block| block.eq8(lead));
            let [l0, l1, l2, l3] = leads;
            if l0.or(l1).or(l2.or(l3)).any() {
                // a lead byte that is used for surrogates, but also for other characters
                for (k, block_leads) in leads.into_iter().enumerate() {
                    let second = V::load(ptr.add(at + 16 * k + 1));
                    let found = block_leads.and(second.ge8(0xA0)).high_bits();
                    if found != 0 {
                        return at + 16 * k + found.trailing_zeros() as usize;
                    }
                }
            }
            at += 64;
        }
        while at + 17 <= len {
            let first = V::load(ptr.add(at));
            first.store(dst.add(at));
            let found = first
                .eq8(lead)
                .and(V::load(ptr.add(at + 1)).ge8(0xA0))
                .high_bits();
            if found != 0 {
                return at + found.trailing_zeros() as usize;
            }
            at += 16;
        }
        copy_until_surrogate_scalar(bytes, dst, at)
    }
}

/// [`copy_until_surrogate`] with 256-bit vectors.
///
/// ## Safety
///
/// As for [`copy_until_surrogate`], and the CPU must support AVX2.
#[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
#[target_feature(enable = "avx2")]
#[expect(
    clippy::cast_ptr_alignment,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
unsafe fn copy_until_surrogate_avx2(bytes: &[u8], dst: *mut u8) -> usize {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::{
        __m256i, _mm256_and_si256, _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_max_epu8,
        _mm256_movemask_epi8, _mm256_or_si256, _mm256_set1_epi8, _mm256_storeu_si256,
        _mm256_testz_si256,
    };
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::{
        __m256i, _mm256_and_si256, _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_max_epu8,
        _mm256_movemask_epi8, _mm256_or_si256, _mm256_set1_epi8, _mm256_storeu_si256,
        _mm256_testz_si256,
    };

    let ptr = bytes.as_ptr();
    let len = bytes.len();
    let lead = _mm256_set1_epi8(0xED_u8 as i8);
    let second_min = _mm256_set1_epi8(0xA0_u8 as i8);
    // the positions of surrogates in the 32 bytes at `at`, given the lead flags of these bytes
    // SAFETY (of the uses): `at + 33 <= len`.
    let surrogates = |at: usize, leads: __m256i| -> u32 {
        // SAFETY: guaranteed at the uses.
        let second = unsafe { _mm256_loadu_si256(ptr.add(at + 1).cast::<__m256i>()) };
        let second_ok = _mm256_cmpeq_epi8(_mm256_max_epu8(second, second_min), second);
        _mm256_movemask_epi8(_mm256_and_si256(leads, second_ok)) as u32
    };
    let mut at = 0;
    // SAFETY: every load and store is within the first `len` bytes, as the second bytes of
    // a block are loaded at an offset of one with `at + 33 <= len`; the caller guarantees the rest.
    unsafe {
        while at + 65 <= len {
            let in0 = _mm256_loadu_si256(ptr.add(at).cast::<__m256i>());
            let in1 = _mm256_loadu_si256(ptr.add(at + 32).cast::<__m256i>());
            _mm256_storeu_si256(dst.add(at).cast::<__m256i>(), in0);
            _mm256_storeu_si256(dst.add(at + 32).cast::<__m256i>(), in1);
            let lead0 = _mm256_cmpeq_epi8(in0, lead);
            let lead1 = _mm256_cmpeq_epi8(in1, lead);
            let any_lead = _mm256_or_si256(lead0, lead1);
            if _mm256_testz_si256(any_lead, any_lead) == 0 {
                // a lead byte that is used for surrogates, but also for other characters
                let found_first = surrogates(at, lead0);
                if found_first != 0 {
                    return at + found_first.trailing_zeros() as usize;
                }
                let found_second = surrogates(at + 32, lead1);
                if found_second != 0 {
                    return at + 32 + found_second.trailing_zeros() as usize;
                }
            }
            at += 64;
        }
        while at + 33 <= len {
            let input = _mm256_loadu_si256(ptr.add(at).cast::<__m256i>());
            _mm256_storeu_si256(dst.add(at).cast::<__m256i>(), input);
            let found = surrogates(at, _mm256_cmpeq_epi8(input, lead));
            if found != 0 {
                return at + found.trailing_zeros() as usize;
            }
            at += 32;
        }
        copy_until_surrogate_scalar(bytes, dst, at)
    }
}

/// Copy `bytes` to `dst` up to the first UTF-16 surrogate encoded as a 3-byte sequence (`ED A0..=BF`),
/// returning its index, or `bytes.len()` when there is none. Bytes after it may be written as well.
///
/// ## Safety
///
/// `dst` must be valid for writing `bytes.len()` bytes.
#[inline]
pub(crate) unsafe fn copy_until_surrogate(bytes: &[u8], dst: *mut u8) -> usize {
    #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
    if bytes.len() >= 17 && is_x86_feature_detected!("avx2") {
        // SAFETY: avx2 has been detected, the rest is guaranteed by the caller.
        return unsafe { copy_until_surrogate_avx2(bytes, dst) };
    }

    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if bytes.len() >= 17 {
        // SAFETY: NEON is always available on aarch64, the rest is guaranteed by the caller.
        return unsafe { copy_until_surrogate_generic::<super::aarch64::Neon>(bytes, dst) };
    }

    // SAFETY: guaranteed by the caller.
    unsafe { copy_until_surrogate_scalar(bytes, dst, 0) }
}

#[cfg(test)]
#[expect(clippy::shadow_unrelated, reason = "tests")]
mod tests {
    /// A copying function with a check of the copied bytes.
    fn checked(copy: unsafe fn(&[u8], *mut u8) -> usize, bytes: &[u8]) -> usize {
        let mut out = alloc::vec![0_u8; bytes.len()];
        // SAFETY: `out` has room for `bytes.len()` bytes.
        let end = unsafe { copy(bytes, out.as_mut_ptr()) };
        assert_eq!(out[..end], bytes[..end]);
        end
    }

    #[test]
    fn finds_the_first_surrogate() {
        check(super::copy_until_surrogate);
        check(super::copy_until_surrogate_generic::<super::super::emulated::Emulated>);
        #[cfg(all(any(target_arch = "x86_64", target_arch = "x86"), feature = "avx"))]
        if std::is_x86_feature_detected!("avx2") {
            /// The generic code with SSE, without the AVX2 code of the dispatch.
            #[target_feature(enable = "avx2")]
            unsafe fn sse(bytes: &[u8], dst: *mut u8) -> usize {
                unsafe { super::copy_until_surrogate_generic::<super::super::x86::Sse>(bytes, dst) }
            }
            check(sse);
        }
    }

    fn check(copy: unsafe fn(&[u8], *mut u8) -> usize) {
        let find_surrogate = |bytes: &[u8]| checked(copy, bytes);
        for len in 0..150 {
            for at in 0..len {
                for (second, found) in [(0xA0, true), (0xBF, true), (0x9F, false), (0x80, false)] {
                    let mut bytes = alloc::vec![b'a'; len];
                    bytes[at] = 0xED;
                    if at + 1 < len {
                        bytes[at + 1] = second;
                    }
                    let expected = if found && at + 1 < len { at } else { len };
                    assert_eq!(find_surrogate(&bytes), expected, "{len} {at} {second:X}");
                    // a later surrogate does not matter
                    if at + 4 < len {
                        bytes[at + 3] = 0xED;
                        bytes[at + 4] = 0xB0;
                        let expected = if found { at } else { at + 3 };
                        assert_eq!(find_surrogate(&bytes), expected, "{len} {at} {second:X}");
                    }
                }
            }
        }
    }
}
