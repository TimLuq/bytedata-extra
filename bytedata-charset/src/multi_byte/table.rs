//! Shared building blocks of the double-byte charsets with indexes of BMP code points (EUC-KR, `Shift_JIS` and EUC-JP).

#![allow(
    clippy::inline_always,
    clippy::indexing_slicing,
    clippy::missing_asserts_for_indexing,
    clippy::cast_possible_truncation,
    reason = "const table construction and small inlined lookups with checked bounds"
)]

/// A decoded non-ASCII character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Decoded {
    /// A character and the number of bytes it was decoded from.
    Char(char, usize),
    /// Invalid data and the number of bytes to skip.
    Invalid(u32, u32),
    /// More bytes are needed.
    Incomplete,
}

impl Decoded {
    /// The decoded code point of an index entry, where `0` is no entry.
    #[inline(always)]
    pub(super) const fn from_index(cp: u16, len: usize) -> Option<Self> {
        if cp == 0 {
            return None;
        }
        match char::from_u32(cp as u32) {
            Some(ch) => Some(Self::Char(ch, len)),
            None => None,
        }
    }

    /// The invalid sequence of `bytes`, in the order they appear.
    #[inline(always)]
    pub(super) const fn invalid(bytes: &[u8], len: usize) -> Self {
        let mut data = 0_u32;
        let mut at = 0_usize;
        while at < len {
            data = (data << 8_u32) | bytes[at] as u32;
            at += 1;
        }
        Self::Invalid(data, len as u32)
    }

    /// As a [`DecodeResult`](crate::DecodeResult).
    #[inline(always)]
    pub(super) const fn to_result(self) -> crate::DecodeResult {
        match self {
            Self::Char(ch, len) => crate::DecodeResult::Char(ch, len as u32),
            Self::Invalid(data, len) => crate::DecodeResult::InvalidChar(data, len),
            Self::Incomplete => crate::DecodeResult::Incomplete,
        }
    }

    /// As a step of the bulk decoder.
    #[cfg(feature = "alloc")]
    #[inline(always)]
    pub(super) const fn to_step(self) -> super::bulk::DecodeStep {
        match self {
            Self::Char(ch, len) => super::bulk::DecodeStep::Char(ch, len),
            Self::Invalid(..) | Self::Incomplete => super::bulk::DecodeStep::Stop,
        }
    }
}

/// The number of blocks of 256 code points that the first `end` pointers of `index` use.
pub(super) const fn block_count(index: &[u16], end: usize) -> usize {
    let mut used = [false; 256];
    let mut blocks = 0_usize;
    let mut pointer = 0_usize;
    while pointer < end {
        let cp = index[pointer];
        if cp != 0 && !used[(cp >> 8_u32) as usize] {
            used[(cp >> 8_u32) as usize] = true;
            blocks += 1;
        }
        pointer += 1;
    }
    blocks
}

/// A table from BMP code points to the first pointer they have in an index, built at compile time.
pub(super) struct EncodeTable<const BLOCKS: usize> {
    /// For each block of 256 code points, the index plus one into `blocks`, or `0` when there is none.
    block_of: [u8; 256],
    /// The pointers plus one of the code points, `0` when there is none.
    blocks: [[u16; 256]; BLOCKS],
}

impl<const BLOCKS: usize> EncodeTable<BLOCKS> {
    /// Build the table of the first `end` pointers of `index`, where the first pointer of a code point is used.
    ///
    /// `BLOCKS` must be [`block_count`] of the same pointers.
    pub(super) const fn new(index: &[u16], end: usize) -> Self {
        let mut table = Self {
            block_of: [0; 256],
            blocks: [[0; 256]; BLOCKS],
        };
        let mut blocks = 0_usize;
        let mut pointer = 0_usize;
        while pointer < end {
            let cp = index[pointer];
            if cp != 0 {
                let block = (cp >> 8_u32) as usize;
                if table.block_of[block] == 0 {
                    blocks += 1;
                    table.block_of[block] = blocks as u8;
                }
                let slot =
                    &mut table.blocks[table.block_of[block] as usize - 1][(cp & 0xFF) as usize];
                if *slot == 0 {
                    *slot = pointer as u16 + 1;
                }
            }
            pointer += 1;
        }
        table
    }

    /// The first pointer of `cp`, if it has one.
    #[inline(always)]
    pub(super) const fn pointer(&self, cp: u32) -> Option<usize> {
        if cp > 0xFFFF {
            return None;
        }
        let block = self.block_of[(cp >> 8_u32) as usize];
        if block == 0 {
            return None;
        }
        match self.blocks[block as usize - 1][(cp & 0xFF) as usize] {
            0 => None,
            pointer => Some(pointer as usize - 1),
        }
    }
}

/// Define `detect_const_inner` for a charset with a `decode_char(&[u8]) -> Decoded` function.
macro_rules! detect_by_decoding {
    () => {
        /// Detect the charset by decoding: invalid data makes it irrelevant.
        const fn detect_const_inner(mut bytes: &[u8]) -> crate::detect::DetectionResult {
            /// The number of bytes needed for a tentative result.
            const MIN_LEN: usize = 4;
            let mut offset = 0;
            while !bytes.is_empty() {
                let len = if bytes[0] < 0x80 {
                    crate::ascii7::ascii_prefix_len_const(bytes)
                } else {
                    match decode_char(bytes) {
                        super::table::Decoded::Char(_, len) => len,
                        super::table::Decoded::Invalid(..) => {
                            return crate::detect::DetectionResult::Irrelevant;
                        }
                        super::table::Decoded::Incomplete => break,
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
    };
}
pub(super) use detect_by_decoding;

/// Define `encode_const` for a charset with an `encode_char(u32) -> Encoded` function.
///
/// A chunk holds up to 14 bytes of encoded non-ASCII characters.
macro_rules! encode_by_chars {
    () => {
        /// Encode the start of `chars`: an ASCII run, a chunk of non-ASCII characters or the first character that can not be encoded.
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
            while consumed < bytes.len() && chunk_len + 4 <= chunk.len() && bytes[consumed] >= 0x80
            {
                let (_, rest) = bytes.split_at(consumed);
                let (cp, len) = super::bulk::next_char(rest);
                let (encoded, encoded_len) = encode_char(cp);
                if encoded_len == 0 {
                    break;
                }
                let mut at = 0;
                while at < encoded_len {
                    chunk[chunk_len + at] = encoded[at];
                    at += 1;
                }
                chunk_len += encoded_len;
                consumed += len;
            }
            if chunk_len == 0 {
                let (cp, len) = super::bulk::next_char(bytes);
                // SAFETY: `cp` was decoded from a `str`.
                let ch = unsafe { char::from_u32_unchecked(cp) };
                return crate::EncodeResult::InvalidChar(ch, len as u16);
            }
            let chunk = match bytedata::const_slice(&chunk, 0..chunk_len) {
                Some(chunk) => chunk,
                None => &[],
            };
            crate::EncodeResult::Chunk(bytedata::ByteChunk::from_slice(chunk), consumed as u16)
        }
    };
}
pub(super) use encode_by_chars;

/// Implement the charset traits for a double-byte charset with inherent `decode_const`, `encode_const`
/// and `detect_const` functions and the bulk `decode_into_out` and `encode_into_out` functions.
macro_rules! impl_charset {
    ($ty:ty, $feature:literal) => {
        #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
        impl crate::detect::CharsetDetector for $ty {
            #[inline]
            fn detect(&self, bytes: &[u8]) -> crate::detect::DetectionResult {
                Self::detect_const(bytes)
            }
        }

        #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
        impl crate::CharsetDecoding for $ty {
            #[inline]
            fn decode(&self, bytes: &[u8]) -> crate::DecodeResult {
                self.decode_const(bytes)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn decode_into(
                &self,
                bytes: &[u8],
                chars: &mut bytedata::SharedStrBuilder,
            ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
                self.decode_into_out(bytes, chars)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn decode_into_string(
                &self,
                bytes: &[u8],
                chars: &mut alloc::string::String,
            ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
                self.decode_into_out(bytes, chars)
            }
        }

        #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
        impl crate::CharsetEncoding for $ty {
            #[inline]
            fn encode(&self, chars: &str) -> crate::EncodeResult {
                self.encode_const(chars)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn encode_into(
                &self,
                chars: &str,
                bytes: &mut bytedata::SharedBytesBuilder,
            ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
                self.encode_into_out(chars, bytes)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn encode_into_vec(
                &self,
                chars: &str,
                bytes: &mut alloc::vec::Vec<u8>,
            ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
                self.encode_into_out(chars, bytes)
            }

            #[cfg(feature = "bytes_1")]
            #[inline]
            fn encode_into_bytes(
                &self,
                chars: &str,
                bytes: &mut bytes_1::BytesMut,
            ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
                self.encode_into_out(chars, bytes)
            }
        }
    };
}
pub(super) use impl_charset;
