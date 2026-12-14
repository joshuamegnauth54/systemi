// SPDX-License-Identifier: BSD-2-Clause

use core::{
    ffi::CStr, hint::cold_path, iter::FusedIterator, mem::MaybeUninit, range::Range, slice,
};

use memchr::memchr;
use rustix::io::Errno;

use crate::error::{Action, Error};

/// Buffer of [`CStr`] slices.
pub struct BufferCStr<'slice> {
    buf: &'slice mut [MaybeUninit<u8>],
    pos: usize,
}

impl<'slice> BufferCStr<'slice> {
    #[inline]
    pub const fn new(buf: &'slice mut [MaybeUninit<u8>]) -> BufferCStr<'slice> {
        Self { buf, pos: 0 }
    }

    #[inline]
    pub const fn slice(&self) -> &[u8] {
        debug_assert!(self.pos <= self.buf.len());
        // SAFETY: The buffer is owned and controlled by this type. Users can't safely modify the
        // buf while it's borrowed by us to muck around with its bytes.
        unsafe { slice::from_raw_parts(self.buf.as_ptr().cast(), self.pos) }
    }

    /// Copy `src` into internal buffer.
    ///
    /// # Safety:
    /// Caller needs to confirm lengths. This is strictly an unsafe convenience function. NUL bytes
    /// are not appended.
    #[allow(unsafe_op_in_unsafe_fn)]
    const unsafe fn write(&mut self, src: &[u8]) {
        debug_assert!(src.len() <= self.buf.len() - self.pos);
        // SAFETY: The buffer is owned and controlled by this type. Users can't safely modify the
        // buf while it's borrowed by us to muck around with its bytes.
        self.buf
            .as_mut_ptr()
            .add(self.pos)
            .cast::<u8>()
            .copy_from_nonoverlapping(src.as_ptr(), src.len());
        self.pos += src.len();
    }

    /// Push a string into the buffer and return the range of valid bytes.
    ///
    /// The string must not have embedded NULs.
    pub fn push_str_range(&mut self, s: &str) -> Result<Range<usize>, Error> {
        let start = self.pos;
        let len = s.len() + 1;
        if self.pos + len > self.buf.len() {
            cold_path();
            return Err(Error {
                act: Action::Sanity,
                err: Errno::NOSPC,
                msg: "String too large for buffer",
            });
        }
        if memchr(0, s.as_bytes()).is_some() {
            cold_path();
            return Err(Error {
                act: Action::Sanity,
                err: Errno::INVAL,
                msg: "String contains embedded NULs",
            });
        }

        // SAFETY: pos < len < s.len()
        unsafe {
            self.write(s.as_bytes());
            self.write(&[0]);
        };

        Ok(Range {
            start,
            end: start + len,
        })
    }

    pub fn push_str(&mut self, s: &str) -> Result<&CStr, Error> {
        let Range { start, .. } = self.push_str_range(s)?;
        let (_, buf) = self.slice().split_at(start);
        Ok(unsafe { CStr::from_bytes_with_nul_unchecked(buf) })
    }

    /// Push a [`CStr`] into the buffer and return the range of valid bytes.
    ///
    /// The string must not have embedded NULs.
    pub fn push_cstr_range(&mut self, s: &CStr) -> Result<Range<usize>, Error> {
        let start = self.pos;
        let len = s.count_bytes() + 1;
        if self.pos + len > self.buf.len() {
            cold_path();
            return Err(Error {
                act: Action::Sanity,
                err: Errno::NOSPC,
                msg: "CString too large for buffer",
            });
        }

        // SAFETY: pos < len < s.len()
        unsafe {
            self.write(s.to_bytes_with_nul());
        }

        Ok(Range {
            start,
            end: start + len,
        })
    }

    pub fn push_cstr(&mut self, s: &CStr) -> Result<&CStr, Error> {
        let Range { start, .. } = self.push_cstr_range(s)?;
        let (_, buf) = self.slice().split_at(start);
        Ok(unsafe { CStr::from_bytes_with_nul_unchecked(buf) })
    }

    #[inline]
    pub const fn iter(&self) -> BufferCStrIter<'_> {
        BufferCStrIter { inr: self, pos: 0 }
    }
}

/// Iterator over [`CStr`]s present in a [`BufferCStr`].
///
/// [`CStr`]s are yielded based on NUL capped byte slices. Consecutive NULs yield a string and then
/// an empty string.
pub struct BufferCStrIter<'buf> {
    inr: &'buf BufferCStr<'buf>,
    pos: usize,
}

impl<'buf> Iterator for BufferCStrIter<'buf> {
    type Item = &'buf CStr;

    fn next(&mut self) -> Option<Self::Item> {
        let buf = self.inr.slice();
        let (_, buf) = buf.split_at_checked(self.pos)?;

        let nul = memchr(0, buf)?;
        self.pos += nul + 1;

        Some(unsafe { CStr::from_bytes_with_nul_unchecked(&buf[..=nul]) })
    }
}

impl FusedIterator for BufferCStrIter<'_> {}

#[cfg(test)]
mod tests {
    use core::{ffi::CStr, mem::MaybeUninit};

    use rustix::io::Errno;

    use super::BufferCStr;

    const ESP: &str = "Espeon";
    const UMB: &str = "Umbreon";

    const UMBC: &CStr = c"Umbreon";

    #[test]
    fn basic_push_str() {
        let mut buf = [MaybeUninit::uninit(); ESP.len() + 1];
        let mut buf = BufferCStr::new(&mut buf);
        buf.push_str(ESP).unwrap();

        let val = buf.iter().next().unwrap();
        assert_eq!(ESP, val.to_str().unwrap());

        buf.push_str(UMB).expect_err("Buffer should be full");
    }

    #[test]
    fn basic_push_cstr() {
        let mut buf = [MaybeUninit::uninit(); UMB.len() + 1];
        let mut buf = BufferCStr::new(&mut buf);
        buf.push_cstr(UMBC).unwrap();

        let val = buf.iter().next().unwrap();
        assert_eq!(UMB, val.to_str().unwrap());

        buf.push_str(UMB).expect_err("Buffer should be full");
    }

    #[test]
    fn push_str_then_cstr() {
        let mut buf = [MaybeUninit::uninit(); ESP.len() + UMB.len() + 2];
        let mut buf = BufferCStr::new(&mut buf);
        buf.push_str(ESP).unwrap();
        buf.push_cstr(UMBC).unwrap();

        let mut iter = buf.iter();
        let val = iter.next().unwrap();
        assert_eq!(ESP, val.to_str().unwrap());
        let val = iter.next().unwrap();
        assert_eq!(UMB, val.to_str().unwrap());

        buf.push_str(UMB).expect_err("Buffer should be full");
    }

    #[test]
    fn push_cstr_then_str() {
        let mut buf = [MaybeUninit::uninit(); ESP.len() + UMB.len() + 2];
        let mut buf = BufferCStr::new(&mut buf);
        buf.push_cstr(UMBC).unwrap();
        buf.push_str(ESP).unwrap();

        let mut iter = buf.iter();
        let val = iter.next().unwrap();
        assert_eq!(UMB, val.to_str().unwrap());
        let val = iter.next().unwrap();
        assert_eq!(ESP, val.to_str().unwrap());

        buf.push_str(UMB).expect_err("Buffer should be full");
    }

    #[test]
    fn zero_sized_push_str() {
        let mut buf = [MaybeUninit::uninit(); 0];
        let mut buf = BufferCStr::new(&mut buf);
        let err = buf.push_str(ESP).expect_err("Buffer should be full");
        assert_eq!(Errno::NOSPC, err.err);

        assert!(buf.iter().next().is_none());
    }

    #[test]
    fn zero_sized_push_cstr() {
        let mut buf = [MaybeUninit::uninit(); 0];
        let mut buf = BufferCStr::new(&mut buf);
        let err = buf.push_cstr(UMBC).expect_err("Buffer should be full");
        assert_eq!(Errno::NOSPC, err.err);

        assert!(buf.iter().next().is_none());
    }
}
