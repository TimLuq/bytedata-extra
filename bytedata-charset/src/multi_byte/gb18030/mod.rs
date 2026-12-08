mod gb18030_cp;
mod gb18030_cp_ranges;

#[cfg(test)]
mod tests;

/// An encoding for GB18030.
///
/// This is the gb18030 encoding of the [WHATWG Encoding Standard](https://encoding.spec.whatwg.org/#gb18030),
/// a superset of GBK (simplified Chinese) that can encode all Unicode characters using four byte sequences.
/// If possible, use [`UTF-8`] or [`UTF-16`] instead.
///
/// [`UTF-8`]: crate::Utf8Encoding
/// [`UTF-16`]: crate::Utf16Encoding
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[non_exhaustive]
#[cfg_attr(docsrs, doc(cfg(feature = "gb18030")))]
pub struct Gb18030Encoding {
    pub(super) gbk: bool,
}

/// An encoding for GB18030.
#[cfg_attr(docsrs, doc(cfg(feature = "gb18030")))]
pub static GB18030: Gb18030Encoding = Gb18030Encoding::new();

impl Gb18030Encoding {
    /// Create a new GB18030 encoding instance.
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self { gbk: false }
    }

    /// Decode a GB18030 byte sequence.
    #[inline]
    #[must_use]
    pub const fn decode_const(&self, bytes: &[u8]) -> crate::DecodeResult {
        if bytes.is_empty() {
            return crate::DecodeResult::Empty;
        }
        let ascii = crate::ascii7::ascii_prefix_len_const(bytes);
        if ascii != 0 {
            return crate::DecodeResult::Utf8(ascii as u64);
        }
        match decode_char(bytes) {
            Decoded::Char(ch, len) => crate::DecodeResult::Char(ch, len),
            Decoded::Invalid(data, len) => crate::DecodeResult::InvalidChar(data, len),
            Decoded::Incomplete => crate::DecodeResult::Incomplete,
        }
    }

    /// Encode a GB18030 character sequence.
    #[inline]
    #[must_use]
    pub const fn encode_const(&self, chars: &str) -> crate::EncodeResult {
        let bytes = chars.as_bytes();
        if bytes.is_empty() {
            return crate::EncodeResult::Empty;
        }
        let ascii = crate::ascii7::ascii_prefix_len_const(bytes);
        if ascii != 0 {
            return crate::EncodeResult::Utf8(ascii as u64);
        }
        let mut chunk = [0_u8; 14];
        let mut chunk_len = 0;
        let mut consumed = 0;
        // every character in a chunk is non-ASCII
        while consumed < bytes.len() && bytes[consumed] >= 0x80 {
            let (_, rest) = bytes.split_at(consumed);
            let (cp, len) = super::bulk::next_char(rest);
            let (encoded, encoded_len) = encode_char(cp, self.gbk);
            if encoded_len == 0 || chunk_len + encoded_len > chunk.len() {
                break;
            }
            let mut i = 0;
            while i < encoded_len {
                chunk[chunk_len + i] = encoded[i];
                i += 1;
            }
            chunk_len += encoded_len;
            consumed += len;
        }
        if chunk_len == 0 {
            let (cp, len) = super::bulk::next_char(bytes);
            // SAFETY: `cp` was decoded from a `str`.
            let ch = unsafe { char::from_u32_unchecked(cp) };
            #[expect(clippy::cast_possible_truncation)]
            return crate::EncodeResult::InvalidChar(ch, len as u16);
        }
        let chunk = match bytedata::const_slice(&chunk, 0..chunk_len) {
            Some(chunk) => chunk,
            None => &[],
        };
        #[expect(clippy::cast_possible_truncation)]
        crate::EncodeResult::Chunk(bytedata::ByteChunk::from_slice(chunk), consumed as u16)
    }

    /// Detect if the given bytes are GB18030 encoded.
    #[inline]
    #[must_use]
    pub const fn detect_const(bytes: &[u8]) -> crate::detect::DetectionResult {
        if bytes.is_empty() {
            return crate::detect::DetectionResult::Incomplete;
        }
        detect_const_inner(bytes)
    }

    /// Bulk decoding, shared with GBK.
    #[cfg(feature = "alloc")]
    #[inline]
    pub(super) fn decode_into_inner<O: crate::out_buf::StrOut + ?Sized>(
        self,
        bytes: &[u8],
        chars: &mut O,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        // a single byte (`0x80`) decodes into 3 bytes of UTF-8, which is the most per byte
        super::bulk::decode_into(bytes, chars, 3, decode_step, |bytes| {
            self.decode_const(bytes)
        })
    }

    /// Bulk encoding, shared with GBK.
    #[cfg(feature = "alloc")]
    #[inline]
    pub(super) fn encode_into_inner<O: crate::out_buf::BytesOut + ?Sized>(
        self,
        chars: &str,
        bytes: &mut O,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        // a 2 byte UTF-8 character may encode into 4 bytes
        if self.gbk {
            super::bulk::encode_into(
                chars,
                bytes,
                2,
                |cp| encode_char(cp, true),
                |chars| self.encode_const(chars),
            )
        } else {
            super::bulk::encode_into(
                chars,
                bytes,
                2,
                |cp| encode_char(cp, false),
                |chars| self.encode_const(chars),
            )
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gb18030")))]
impl crate::Charset for Gb18030Encoding {
    const CHARSET_NAME: &'static str = "gb18030";

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (1, 4)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[
            // IANA
            Self::CHARSET_NAME,
            "csgb18030",
        ]
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gb18030")))]
impl crate::detect::CharsetDetector for Gb18030Encoding {
    #[inline]
    fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
        Self::detect_const(bytes)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gb18030")))]
impl crate::CharsetDecoding for Gb18030Encoding {
    #[inline]
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
        Self::decode_const(self, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.decode_into_inner(bytes, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        self.decode_into_inner(bytes, chars)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "gb18030")))]
impl crate::CharsetEncoding for Gb18030Encoding {
    #[inline]
    fn encode(&self, chars: &str) -> crate::EncodeResult {
        Self::encode_const(self, chars)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_inner(chars, bytes)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_inner(chars, bytes)
    }

    #[cfg(feature = "bytes_1")]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        self.encode_into_inner(chars, bytes)
    }
}

/// Detect GB18030 by decoding: invalid data makes it irrelevant.
const fn detect_const_inner(mut bytes: &[u8]) -> crate::detect::DetectionResult {
    /// The number of bytes needed for a tentative result.
    const MIN_LEN: usize = 4;
    let mut offset = 0;
    while !bytes.is_empty() {
        let len = if bytes[0] < 0x80 {
            crate::ascii7::ascii_prefix_len_const(bytes)
        } else {
            match decode_char(bytes) {
                Decoded::Char(_, len) => len as usize,
                Decoded::Invalid(..) => return crate::detect::DetectionResult::Irrelevant,
                Decoded::Incomplete => break,
            }
        };
        offset += len;
        let (_, rest) = bytes.split_at(len);
        bytes = rest;
    }
    if offset < MIN_LEN {
        crate::detect::DetectionResult::Incomplete
    } else {
        crate::detect::DetectionResult::Tentative
    }
}

/// A decoded non-ASCII character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decoded {
    /// A character and the number of bytes it was decoded from.
    Char(char, u32),
    /// Invalid data and the number of bytes to skip.
    Invalid(u32, u32),
    /// More bytes are needed.
    Incomplete,
}

/// Decode the non-ASCII character at the start of `bytes`.
#[inline]
#[expect(clippy::missing_asserts_for_indexing)]
const fn decode_char(bytes: &[u8]) -> Decoded {
    let first = bytes[0];
    if first == 0x80 {
        return Decoded::Char('\u{20AC}', 1);
    }
    if first == 0xFF {
        return Decoded::Invalid(first as u32, 1);
    }
    if bytes.len() < 2 {
        return Decoded::Incomplete;
    }
    let second = bytes[1];
    if matches!(second, 0x30..=0x39) {
        return decode_four(bytes);
    }
    if matches!(second, 0x40..=0x7E | 0x80..=0xFE) {
        let offset = if second < 0x7F { 0x40 } else { 0x41 };
        let pointer = (first as usize - 0x81) * 190 + (second as usize - offset);
        let cp = gb18030_cp::GB18030_PTR_TO_CP[pointer];
        // SAFETY: the index holds no surrogates (checked by the tests).
        return Decoded::Char(unsafe { char::from_u32_unchecked(cp as u32) }, 2);
    }
    if second < 0x80 {
        // the second byte is ASCII and decoded on its own
        Decoded::Invalid(first as u32, 1)
    } else {
        Decoded::Invalid(((first as u32) << 8) | second as u32, 2)
    }
}

/// Decode a four byte sequence, whose first two bytes have been checked.
#[inline]
#[expect(clippy::missing_asserts_for_indexing)]
const fn decode_four(bytes: &[u8]) -> Decoded {
    let first = bytes[0];
    if bytes.len() < 3 {
        return Decoded::Incomplete;
    }
    if !matches!(bytes[2], 0x81..=0xFE) {
        return Decoded::Invalid(first as u32, 1);
    }
    if bytes.len() < 4 {
        return Decoded::Incomplete;
    }
    if !matches!(bytes[3], 0x30..=0x39) {
        return Decoded::Invalid(first as u32, 1);
    }
    let pointer = ((first as u32 - 0x81) * (10 * 126 * 10))
        + ((bytes[1] as u32 - 0x30) * (10 * 126))
        + ((bytes[2] as u32 - 0x81) * 10)
        + (bytes[3] as u32 - 0x30);
    let invalid = Decoded::Invalid(
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        4,
    );
    let cp = if pointer >= 189_000 {
        if pointer > 1_237_575 {
            return invalid;
        }
        0x10000 + pointer - 189_000
    } else if pointer >= 39_394 {
        if pointer > 39_419 {
            return invalid;
        }
        0xFFE6 + pointer - 39_394
    } else if pointer == 7457 {
        0xE7C7
    } else {
        #[expect(clippy::cast_possible_truncation)]
        let Some(&(start, cp_start)) =
            b_find_before(pointer as u16, &gb18030_cp_ranges::GB18030_CP_RANGES)
        else {
            return invalid;
        };
        cp_start as u32 + pointer - start as u32
    };
    match char::from_u32(cp) {
        Some(ch) => Decoded::Char(ch, 4),
        None => invalid,
    }
}

/// [`decode_char`] for the bulk decoder.
#[cfg(feature = "alloc")]
#[expect(
    clippy::inline_always,
    reason = "called once per character by the bulk decoder"
)]
#[inline(always)]
const fn decode_step(bytes: &[u8]) -> super::bulk::DecodeStep {
    match decode_char(bytes) {
        Decoded::Char(ch, len) => super::bulk::DecodeStep::Char(ch, len as usize),
        Decoded::Invalid(..) | Decoded::Incomplete => super::bulk::DecodeStep::Stop,
    }
}

/// Encode a non-ASCII code point, see [`super::bulk::Encoded`].
#[inline]
#[expect(clippy::cast_possible_truncation, clippy::integer_division)]
const fn encode_char(cp: u32, gbk: bool) -> super::bulk::Encoded {
    if cp == 0xE5E5 {
        return ([0; 4], 0);
    }
    if gbk && cp == 0x20AC {
        return ([0x80, 0, 0, 0], 1);
    }
    // characters that were mapped to the private use area by earlier versions of GB18030
    let legacy: u16 = match cp {
        0xE78D => 0xA6D9,
        0xE78E => 0xA6DA,
        0xE78F => 0xA6DB,
        0xE790 => 0xA6DC,
        0xE791 => 0xA6DD,
        0xE792 => 0xA6DE,
        0xE793 => 0xA6DF,
        0xE794 => 0xA6EC,
        0xE795 => 0xA6ED,
        0xE796 => 0xA6F3,
        0xE81E => 0xFE59,
        0xE826 => 0xFE61,
        0xE82B => 0xFE66,
        0xE82C => 0xFE67,
        0xE832 => 0xFE6D,
        0xE843 => 0xFE7E,
        0xE854 => 0xFE90,
        0xE864 => 0xFEA0,
        _ => 0,
    };
    if legacy != 0 {
        return ([(legacy >> 8) as u8, legacy as u8, 0, 0], 2);
    }
    if cp <= 0xFFFF {
        let block = ENCODE.block_of[(cp >> 8_u32) as usize];
        if block != 0 {
            let two_byte = ENCODE.blocks[block as usize - 1][(cp & 0xFF) as usize];
            if two_byte != 0 {
                return ([(two_byte >> 8) as u8, two_byte as u8, 0, 0], 2);
            }
        }
    }
    if gbk {
        return ([0; 4], 0);
    }
    let pointer = if cp >= 0x10000 {
        189_000 + cp - 0x10000
    } else if cp >= 0xFFE6 {
        39_394 + cp - 0xFFE6
    } else if cp == 0xE7C7 {
        7457
    } else {
        let Some(&(start, cp_start)) =
            b_find_before_val(cp as u16, &gb18030_cp_ranges::GB18030_CP_RANGES)
        else {
            return ([0; 4], 0);
        };
        start as u32 + cp - cp_start as u32
    };
    let b4 = pointer % 10;
    let pointer = pointer / 10;
    let b3 = pointer % 126;
    let pointer = pointer / 126;
    let b2 = pointer % 10;
    let b1 = pointer / 10;
    (
        [
            b1 as u8 + 0x81,
            b2 as u8 + 0x30,
            b3 as u8 + 0x81,
            b4 as u8 + 0x30,
        ],
        4,
    )
}

/// The number of blocks of 256 BMP code points that have two-byte encodings.
const fn encode_blocks() -> usize {
    let mut used = [false; 256];
    let mut blocks = 0;
    let mut pointer = 0;
    while pointer < gb18030_cp::GB18030_PTR_TO_CP.len() {
        let block = (gb18030_cp::GB18030_PTR_TO_CP[pointer] >> 8_u32) as usize;
        if !used[block] {
            used[block] = true;
            blocks += 1;
        }
        pointer += 1;
    }
    blocks
}

/// The number of blocks of [`EncodeTables`].
const ENCODE_BLOCKS: usize = encode_blocks();
const _: () = assert!(ENCODE_BLOCKS < 256, "the blocks are indexed with `u8`");

/// Tables from BMP code points to two-byte encodings, built at compile time from the decoding index.
struct EncodeTables {
    /// For each block of 256 code points, the index plus one into `blocks`, or `0` when there is none.
    block_of: [u8; 256],
    /// The two bytes of each code point as `lead << 8 | trail`, `0` when there are none.
    blocks: [[u16; 256]; ENCODE_BLOCKS],
}

impl EncodeTables {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::integer_division,
        clippy::large_stack_arrays,
        reason = "only evaluated at compile time, with at most 255 blocks"
    )]
    const fn new() -> Self {
        let mut tables = Self {
            block_of: [0; 256],
            blocks: [[0; 256]; ENCODE_BLOCKS],
        };
        let mut blocks = 0_usize;
        let mut pointer = 0;
        while pointer < gb18030_cp::GB18030_PTR_TO_CP.len() {
            let cp = gb18030_cp::GB18030_PTR_TO_CP[pointer];
            let block = (cp >> 8_u32) as usize;
            if tables.block_of[block] == 0 {
                blocks += 1;
                tables.block_of[block] = blocks as u8;
            }
            let slot =
                &mut tables.blocks[tables.block_of[block] as usize - 1][(cp & 0xFF) as usize];
            // a code point with several pointers is encoded with the first
            if *slot == 0 {
                let trail = pointer % 190;
                let offset = if trail < 0x3F { 0x40 } else { 0x41 };
                *slot = (((pointer / 190 + 0x81) << 8_u32) | (trail + offset)) as u16;
            }
            pointer += 1;
        }
        tables
    }
}

/// The encoding tables.
static ENCODE: EncodeTables = EncodeTables::new();

const fn b_find_before(key: u16, arr: &[(u16, u16)]) -> Option<&(u16, u16)> {
    let size = arr.len();
    if size == 0 || key < arr[0].0 {
        return None;
    }
    let mut base = 0;
    let mut lim = size;
    while base < lim {
        #[expect(clippy::integer_division)]
        let mid = base + (lim - base) / 2;
        let mid_val = arr[mid].0;
        if mid_val < key {
            base = mid + 1;
        } else if mid_val > key {
            lim = mid;
        } else {
            return Some(&arr[mid]);
        }
    }
    Some(&arr[base - 1])
}

const fn b_find_before_val(val: u16, arr: &[(u16, u16)]) -> Option<&(u16, u16)> {
    let size = arr.len();
    if size == 0 || val < arr[0].1 {
        return None;
    }
    let mut base = 0;
    let mut lim = size;
    while base < lim {
        #[expect(clippy::integer_division)]
        let mid = base + (lim - base) / 2;
        let mid_val = arr[mid].1;
        if mid_val < val {
            base = mid + 1;
        } else if mid_val > val {
            lim = mid;
        } else {
            return Some(&arr[mid]);
        }
    }
    Some(&arr[base - 1])
}
