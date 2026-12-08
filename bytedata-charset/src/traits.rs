/// A reference to a charset.
pub trait CharsetRef {
    /// The name of the charset.
    ///
    /// This method can be overridden to provide a different name than the internal name dependant on the specifics of `self`.
    fn charset_name(&self) -> &'static str;

    /// The minimum and maximum number of bytes that represent a character in the charset.
    fn size_hint(&self) -> (u16, u16);

    /// The names the charset is known by, in lower case, starting with its name.
    ///
    /// Selectors match labels against these, see [`CharsetSelector::select_label`](crate::CharsetSelector::select_label).
    /// The default implementation has no aliases.
    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        &[]
    }
}

impl<'a> CharsetRef for &'a (dyn CharsetRef + 'a) {
    #[inline]
    fn charset_name(&self) -> &'static str {
        (**self).charset_name()
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        (**self).charset_alias()
    }

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        (**self).size_hint()
    }
}

/// A charset implementation.
pub trait Charset {
    /// The internal name of the charset.
    /// If this is the actual charset name then the [`charset_name`] method can fall back on the default implementation.
    ///
    /// [`charset_name`]: Charset::charset_name
    const CHARSET_NAME: &'static str;

    /// The name of the charset.
    ///
    /// This method can be overridden to provide a different name than the internal name dependant on the specifics of `self`.
    #[inline]
    #[must_use]
    fn charset_name(&self) -> &'static str {
        Self::CHARSET_NAME
    }

    /// The names the charset is known by, in lower case, starting with its name.
    ///
    /// This method can be overridden to list the aliases (labels) of the charset.
    #[inline]
    #[must_use]
    fn charset_alias(&self) -> &[&'static str] {
        &[Self::CHARSET_NAME]
    }

    /// The minimum and maximum number of bytes that represent a character in the charset.
    fn size_hint(&self) -> (u16, u16);
}

impl<T: Charset> CharsetRef for T {
    #[inline]
    fn charset_name(&self) -> &'static str {
        <T as Charset>::charset_name(self)
    }

    #[inline]
    fn charset_alias(&self) -> &[&'static str] {
        <T as Charset>::charset_alias(self)
    }

    #[inline]
    fn size_hint(&self) -> (u16, u16) {
        <T as Charset>::size_hint(self)
    }
}

/// A charset that can decode bytes to characters.
pub trait CharsetDecoding: CharsetRef {
    /// Decode characters from the given bytes.
    fn decode(&self, bytes: &[u8]) -> crate::DecodeResult;

    /// Decode as much as possible of the given bytes, appending the characters to `chars`.
    ///
    /// Decoding stops at the end of the input, at an invalid character or at an incomplete character at the end.
    /// When anything was decoded, the result is `Decoded((consumed bytes, appended UTF-8 bytes))`
    /// and the reason for stopping can be found by decoding the remaining bytes again.
    /// Otherwise the result describes the first character.
    ///
    /// The default implementation calls [`CharsetDecoding::decode`] repeatedly;
    /// charsets override it with faster implementations where possible.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[inline]
    fn decode_into(
        &self,
        bytes: &[u8],
        chars: &mut bytedata::SharedStrBuilder,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        default_decode_into(self, bytes, chars)
    }

    /// Decode as much as possible of the given bytes, appending the characters to `chars`.
    ///
    /// This is [`CharsetDecoding::decode_into`] for a [`String`](alloc::string::String), with the same results.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[inline]
    fn decode_into_string(
        &self,
        bytes: &[u8],
        chars: &mut alloc::string::String,
    ) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
        default_decode_into(self, bytes, chars)
    }
}

/// A charset that can encode characters to bytes.
pub trait CharsetEncoding: CharsetRef {
    /// Encode characters to bytes.
    fn encode(&self, chars: &str) -> crate::EncodeResult;

    /// Encode as much as possible of the given characters, appending the bytes to `bytes`.
    ///
    /// Encoding stops at the end of the input or at a character that can not be encoded.
    /// When anything was encoded, the result is `Encoded((consumed UTF-8 bytes, appended bytes))`
    /// and the reason for stopping can be found by encoding the remaining characters again.
    /// Otherwise the result describes the first character.
    ///
    /// The default implementation calls [`CharsetEncoding::encode`] repeatedly;
    /// charsets override it with faster implementations where possible.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[inline]
    fn encode_into(
        &self,
        chars: &str,
        bytes: &mut bytedata::SharedBytesBuilder,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        default_encode_into(self, chars, bytes)
    }

    /// Encode as much as possible of the given characters, appending the bytes to `bytes`.
    ///
    /// This is [`CharsetEncoding::encode_into`] for a [`Vec`](alloc::vec::Vec), with the same results.
    #[cfg(feature = "alloc")]
    #[cfg_attr(docsrs, doc(cfg(feature = "alloc")))]
    #[inline]
    fn encode_into_vec(
        &self,
        chars: &str,
        bytes: &mut alloc::vec::Vec<u8>,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        default_encode_into(self, chars, bytes)
    }

    /// Encode as much as possible of the given characters, appending the bytes to `bytes`.
    ///
    /// This is [`CharsetEncoding::encode_into`] for a [`BytesMut`](bytes_1::BytesMut), with the same results.
    #[cfg(feature = "bytes_1")]
    #[cfg_attr(docsrs, doc(cfg(feature = "bytes_1")))]
    #[inline]
    fn encode_into_bytes(
        &self,
        chars: &str,
        bytes: &mut bytes_1::BytesMut,
    ) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
        default_encode_into(self, chars, bytes)
    }
}

/// The default implementation of [`CharsetDecoding::decode_into`].
#[cfg(feature = "alloc")]
#[expect(clippy::redundant_pub_crate, reason = "used by the tests")]
#[expect(clippy::cast_possible_truncation)]
pub(crate) fn default_decode_into<
    C: CharsetDecoding + ?Sized,
    O: crate::out_buf::StrOut + ?Sized,
>(
    charset: &C,
    bytes: &[u8],
    chars: &mut O,
) -> crate::ExhaustiveDecodeResult<(u32, u32)> {
    let prefix = chars.len();
    let mut consumed = 0;
    while consumed < bytes.len() {
        // SAFETY: `consumed < bytes.len()`.
        let rest = unsafe { bytes.get_unchecked(consumed..) };
        match charset.decode(rest) {
            crate::DecodeResult::Char(ch, len) => {
                chars.push(ch);
                consumed += len as usize;
            }
            crate::DecodeResult::MultiChar(ch1, ch2, len) => {
                chars.push(ch1);
                chars.push(ch2);
                consumed += len as usize;
            }
            crate::DecodeResult::Utf8(len) => {
                let len = len as usize;
                // SAFETY: the charset guarantees that the first `len` bytes are in `rest`.
                let text = unsafe { rest.get_unchecked(..len) };
                // SAFETY: the charset guarantees that the first `len` bytes are valid UTF-8.
                chars.push_str(unsafe { core::str::from_utf8_unchecked(text) });
                consumed += len;
            }
            _ if consumed != 0 => break,
            crate::DecodeResult::InvalidChar(ch, len) => {
                return crate::ExhaustiveDecodeResult::InvalidChar(ch, len);
            }
            crate::DecodeResult::Incomplete => return crate::ExhaustiveDecodeResult::Incomplete,
            crate::DecodeResult::Empty => return crate::ExhaustiveDecodeResult::Empty,
        }
    }
    if consumed == 0 {
        return crate::ExhaustiveDecodeResult::Empty;
    }
    crate::ExhaustiveDecodeResult::Decoded((consumed as u32, (chars.len() - prefix) as u32))
}

/// The default implementation of [`CharsetEncoding::encode_into`].
#[cfg(feature = "alloc")]
#[expect(clippy::redundant_pub_crate, reason = "used by the tests")]
#[expect(clippy::cast_possible_truncation)]
pub(crate) fn default_encode_into<
    C: CharsetEncoding + ?Sized,
    O: crate::out_buf::BytesOut + ?Sized,
>(
    charset: &C,
    chars: &str,
    bytes: &mut O,
) -> crate::ExhaustiveEncodeResult<(u32, u32)> {
    let prefix = bytes.len();
    let mut consumed = 0;
    while consumed < chars.len() {
        // SAFETY: `consumed` is always on a character boundary within `chars`.
        let rest = unsafe { chars.get_unchecked(consumed..) };
        match charset.encode(rest) {
            crate::EncodeResult::Chunk(chunk, len) => {
                bytes.extend_from_slice(chunk.as_slice());
                consumed += len as usize;
            }
            crate::EncodeResult::Utf8(len) => {
                let len = len as usize;
                bytes.extend_from_slice(&rest.as_bytes()[..len]);
                consumed += len;
            }
            _ if consumed != 0 => break,
            crate::EncodeResult::InvalidChar(ch, len) => {
                return crate::ExhaustiveEncodeResult::InvalidChar(ch, len);
            }
            crate::EncodeResult::Incomplete => return crate::ExhaustiveEncodeResult::Incomplete,
            crate::EncodeResult::Empty => return crate::ExhaustiveEncodeResult::Empty,
        }
    }
    if consumed == 0 {
        return crate::ExhaustiveEncodeResult::Empty;
    }
    crate::ExhaustiveEncodeResult::Encoded((consumed as u32, (bytes.len() - prefix) as u32))
}
