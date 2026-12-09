//! Shuffle tables for compacting variable length encodings, generated at compile time.
//!
//! Every table entry is a 16-byte shuffle (for [`V128::lookup16`](super::V128::lookup16))
//! padded with `0xFF`, which shuffles in a zero.

/// A shuffle and the number of bytes it produces.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
pub(super) struct Shuffle {
    pub(super) bytes: [u8; 16],
}

const PAD: u8 = 0xFF;

/// UTF-8 output for 8 code units below `0x800`, each in a `u16` lane as `[lead, continuation]`
/// (or `[ascii, 0]`). Indexed by a bit mask with bit `j` set when unit `j` is ASCII.
pub(super) static UTF8_FROM_2: [Shuffle; 256] = {
    let mut out = [Shuffle { bytes: [PAD; 16] }; 256];
    let mut mask = 0;
    while mask < 256 {
        let mut len = 0;
        let mut j = 0;
        while j < 8 {
            out[mask].bytes[len] = (2 * j) as u8;
            len += 1;
            if mask & (1 << j) == 0 {
                out[mask].bytes[len] = (2 * j + 1) as u8;
                len += 1;
            }
            j += 1;
        }
        mask += 1;
    }
    out
};

/// UTF-8 output for 4 BMP code units, each in a `u32` lane as `[b0, b1, b2, 0]`.
/// Indexed by 2 bits per unit holding the encoded length minus one.
pub(super) static UTF8_FROM_3: [Shuffle; 256] = {
    let mut out = [Shuffle { bytes: [PAD; 16] }; 256];
    let mut idx = 0;
    while idx < 256 {
        let mut len = 0;
        let mut j = 0;
        while j < 4 {
            let unit_len = ((idx >> (2 * j)) & 3) + 1;
            // the length code 3 never occurs, so it does not matter what it produces
            let unit_len = if unit_len > 3 { 3 } else { unit_len };
            let mut k = 0;
            while k < unit_len {
                out[idx].bytes[len] = (4 * j + k) as u8;
                len += 1;
                k += 1;
            }
            j += 1;
        }
        idx += 1;
    }
    out
};

/// Lengths of the outputs of [`UTF8_FROM_3`].
pub(super) static UTF8_FROM_3_LEN: [u8; 256] = {
    let mut out = [0_u8; 256];
    let mut idx = 0;
    while idx < 256 {
        let mut len = 0;
        let mut j = 0;
        while j < 4 {
            let unit_len = ((idx >> (2 * j)) & 3) + 1;
            len += if unit_len > 3 { 3 } else { unit_len };
            j += 1;
        }
        out[idx] = len as u8;
        idx += 1;
    }
    out
};

/// Spreads the 4 low bits so that bit `j` moves to bit `2 * j`.
pub(super) static SPREAD_4: [u8; 16] = {
    let mut out = [0_u8; 16];
    let mut bits = 0;
    while bits < 16 {
        let mut j = 0;
        while j < 4 {
            if bits & (1 << j) != 0 {
                out[bits] |= 1 << (2 * j);
            }
            j += 1;
        }
        bits += 1;
    }
    out
};

/// Compacts the selected `u16` lanes to the front. Indexed by a bit mask with bit `j` set to keep lane `j`.
pub(super) static COMPACT_16: [Shuffle; 256] = {
    let mut out = [Shuffle { bytes: [PAD; 16] }; 256];
    let mut mask = 0;
    while mask < 256 {
        let mut len = 0;
        let mut j = 0;
        while j < 8 {
            if mask & (1 << j) != 0 {
                out[mask].bytes[len] = (2 * j) as u8;
                out[mask].bytes[len + 1] = (2 * j + 1) as u8;
                len += 2;
            }
            j += 1;
        }
        mask += 1;
    }
    out
};

/// Compacts the selected bytes of the first 8 to the front. Indexed by a bit mask with bit `j` set to keep byte `j`.
/// Or-ing every index with 8 compacts the last 8 bytes instead, as the padding stays `0xFF`.
pub(super) static COMPACT_8: [Shuffle; 256] = {
    let mut out = [Shuffle { bytes: [PAD; 16] }; 256];
    let mut mask = 0;
    while mask < 256 {
        let mut len = 0;
        let mut j = 0;
        while j < 8 {
            if mask & (1 << j) != 0 {
                out[mask].bytes[len] = j as u8;
                len += 1;
            }
            j += 1;
        }
        mask += 1;
    }
    out
};
