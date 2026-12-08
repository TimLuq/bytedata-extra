//! The JIS X 0208 and JIS X 0212 indexes, shared by `Shift_JIS` and EUC-JP.

#![allow(
    clippy::indexing_slicing,
    clippy::missing_asserts_for_indexing,
    clippy::cast_possible_truncation,
    clippy::large_stack_arrays,
    clippy::redundant_pub_crate,
    reason = "const table construction with checked bounds"
)]

mod jis0208_cp;
#[cfg(feature = "euc-jp")]
mod jis0212_cp;

#[cfg(test)]
mod tests;

pub(super) use jis0208_cp::JIS0208_CP;
#[cfg(feature = "euc-jp")]
pub(super) use jis0212_cp::JIS0212_CP;

use super::table::EncodeTable;

/// The number of blocks of [`ENCODE`].
const BLOCKS: usize = super::table::block_count(&JIS0208_CP, JIS0208_CP.len());

/// The table from code points to their first pointer in [`JIS0208_CP`], as used by EUC-JP.
pub(super) static ENCODE: EncodeTable<BLOCKS> = EncodeTable::new(&JIS0208_CP, JIS0208_CP.len());

/// The first pointer that `Shift_JIS` does not encode with (the NEC selected IBM extensions).
#[cfg(feature = "shift_jis")]
const SJIS_EXCLUDED_START: usize = 8272;
/// The last pointer that `Shift_JIS` does not encode with.
#[cfg(feature = "shift_jis")]
const SJIS_EXCLUDED_END: usize = 8835;

/// For first pointers in the range `Shift_JIS` does not encode with, the first pointer of the same code point
/// after that range (in the IBM extensions), or `0` when the pointer is not the first of its code point.
#[cfg(feature = "shift_jis")]
static SJIS_REMAP: [u16; SJIS_EXCLUDED_END + 1 - SJIS_EXCLUDED_START] = {
    let mut remap = [0_u16; SJIS_EXCLUDED_END + 1 - SJIS_EXCLUDED_START];
    let mut pointer = SJIS_EXCLUDED_END + 1;
    while pointer < JIS0208_CP.len() {
        let cp = JIS0208_CP[pointer];
        if cp != 0
            && let Some(first) = ENCODE.pointer(cp as u32)
            && first >= SJIS_EXCLUDED_START
            && first <= SJIS_EXCLUDED_END
            && remap[first - SJIS_EXCLUDED_START] == 0
        {
            remap[first - SJIS_EXCLUDED_START] = pointer as u16;
        }
        pointer += 1;
    }
    remap
};

/// The pointer that `Shift_JIS` encodes `cp` with: its first pointer outside of the NEC selected IBM extensions.
#[cfg(feature = "shift_jis")]
#[inline]
pub(super) const fn sjis_pointer(cp: u32) -> Option<usize> {
    match ENCODE.pointer(cp) {
        Some(pointer) if pointer >= SJIS_EXCLUDED_START && pointer <= SJIS_EXCLUDED_END => {
            match SJIS_REMAP[pointer - SJIS_EXCLUDED_START] {
                0 => None,
                remapped => Some(remapped as usize),
            }
        }
        other => other,
    }
}
