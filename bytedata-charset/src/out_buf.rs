//! Output buffers of the bulk decoders and encoders.
//!
//! The bulk implementations are generic over these traits, so that the same code serves
//! [`CharsetDecoding::decode_into`](crate::CharsetDecoding::decode_into) and
//! [`CharsetDecoding::decode_into_string`](crate::CharsetDecoding::decode_into_string),
//! as well as [`CharsetEncoding::encode_into`](crate::CharsetEncoding::encode_into),
//! [`CharsetEncoding::encode_into_vec`](crate::CharsetEncoding::encode_into_vec) and
//! `CharsetEncoding::encode_into_bytes`.

#![expect(
    clippy::redundant_pub_crate,
    reason = "the traits are crate internal, also if the module would become public"
)]

use core::mem::MaybeUninit;

/// A growable UTF-8 buffer.
pub(crate) trait StrOut {
    /// The length of the text in bytes.
    fn len(&self) -> usize;

    /// Reserve room for at least `additional` more bytes.
    fn reserve(&mut self, additional: usize);

    /// Append a character.
    fn push(&mut self, ch: char);

    /// Append text.
    fn push_str(&mut self, text: &str);

    /// Pass the spare capacity to `fun`, which returns a value and the number of bytes it initialized.
    ///
    /// # Safety
    ///
    /// `fun` must initialize every byte up to the returned length with valid UTF-8,
    /// must not return a length larger than the slice, and must not read uninitialized memory.
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize);
}

/// A growable byte buffer.
pub(crate) trait BytesOut {
    /// The number of bytes.
    fn len(&self) -> usize;

    /// Reserve room for at least `additional` more bytes.
    fn reserve(&mut self, additional: usize);

    /// Append bytes.
    fn extend_from_slice(&mut self, bytes: &[u8]);

    /// Pass the spare capacity to `fun`, which returns a value and the number of bytes it initialized.
    ///
    /// # Safety
    ///
    /// `fun` must initialize every byte up to the returned length,
    /// must not return a length larger than the slice, and must not read uninitialized memory.
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize);
}

impl StrOut for bytedata::SharedStrBuilder {
    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        Self::reserve(self, additional);
    }

    #[inline]
    fn push(&mut self, ch: char) {
        Self::push(self, ch);
    }

    #[inline]
    fn push_str(&mut self, text: &str) {
        Self::push_str(self, text);
    }

    #[inline]
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize),
    {
        // SAFETY: the requirements are forwarded to the caller.
        unsafe { Self::apply_unfilled_uninit(self, fun) }
    }
}

impl StrOut for alloc::string::String {
    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        Self::reserve(self, additional);
    }

    #[inline]
    fn push(&mut self, ch: char) {
        Self::push(self, ch);
    }

    #[inline]
    fn push_str(&mut self, text: &str) {
        Self::push_str(self, text);
    }

    #[inline]
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize),
    {
        // SAFETY: the caller guarantees that only valid UTF-8 is appended.
        let vec = unsafe { self.as_mut_vec() };
        // SAFETY: the requirements are forwarded to the caller.
        unsafe { BytesOut::apply_unfilled_uninit(vec, fun) }
    }
}

/// UTF-8 appended to a byte vector, which may hold anything before it.
impl StrOut for alloc::vec::Vec<u8> {
    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        Self::reserve(self, additional);
    }

    #[inline]
    fn push(&mut self, ch: char) {
        Self::extend_from_slice(self, ch.encode_utf8(&mut [0; 4]).as_bytes());
    }

    #[inline]
    fn push_str(&mut self, text: &str) {
        Self::extend_from_slice(self, text.as_bytes());
    }

    #[inline]
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize),
    {
        // SAFETY: the requirements are forwarded to the caller.
        unsafe { BytesOut::apply_unfilled_uninit(self, fun) }
    }
}

impl BytesOut for bytedata::SharedBytesBuilder {
    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        Self::reserve(self, additional);
    }

    #[inline]
    fn extend_from_slice(&mut self, bytes: &[u8]) {
        Self::extend_from_slice(self, bytes);
    }

    #[inline]
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize),
    {
        // SAFETY: the requirements are forwarded to the caller.
        unsafe { Self::apply_unfilled_uninit(self, fun) }
    }
}

impl BytesOut for alloc::vec::Vec<u8> {
    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        Self::reserve(self, additional);
    }

    #[inline]
    fn extend_from_slice(&mut self, bytes: &[u8]) {
        Self::extend_from_slice(self, bytes);
    }

    #[inline]
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize),
    {
        let (result, written) = fun(self.spare_capacity_mut());
        assert!(
            written <= self.capacity() - self.len(),
            "wrote past the capacity"
        );
        // SAFETY: the caller guarantees that `written` bytes of the spare capacity were initialized.
        unsafe { self.set_len(self.len() + written) };
        result
    }
}

#[cfg(feature = "bytes_1")]
impl BytesOut for bytes_1::BytesMut {
    #[inline]
    fn len(&self) -> usize {
        Self::len(self)
    }

    #[inline]
    fn reserve(&mut self, additional: usize) {
        Self::reserve(self, additional);
    }

    #[inline]
    fn extend_from_slice(&mut self, bytes: &[u8]) {
        Self::extend_from_slice(self, bytes);
    }

    #[inline]
    unsafe fn apply_unfilled_uninit<R, F>(&mut self, fun: F) -> R
    where
        F: FnOnce(&mut [MaybeUninit<u8>]) -> (R, usize),
    {
        let (result, written) = fun(self.spare_capacity_mut());
        assert!(
            written <= self.capacity() - self.len(),
            "wrote past the capacity"
        );
        // SAFETY: the caller guarantees that `written` bytes of the spare capacity were initialized.
        unsafe { self.set_len(self.len() + written) };
        result
    }
}
