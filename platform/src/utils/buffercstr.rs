// SPDX-License-Identifier: BSD-2-Clause

use core::{ffi::CStr, mem::MaybeUninit, slice};

use memchr::memchr;

use crate::debug_buf_pos;

/// Buffer of [`CStr`] slices.
pub struct BufferCStr<'slice> {
    buf: &'slice mut [MaybeUninit<u8>],
    pos: usize,
}

impl<'slice> BufferCStr<'slice> {
    pub fn slice(&'slice self) -> &'slice [u8] {
        debug_buf_pos!(self.pos, self.buf.len());
        unsafe { slice::from_raw_parts(self.buf.as_ptr().cast(), self.pos) }
    }
}

/// Iterator over [`CStr`]s present in a [`BufferCStr`].
pub struct BufferCStrIter<'buf> {
    inr: &'buf BufferCStr<'buf>,
    pos: usize,
}

impl<'buf> Iterator for BufferCStrIter<'buf> {
    type Item = &'buf CStr;

    fn next(&mut self) -> Option<Self::Item> {
        let buf = self.inr.slice();
        // Already searched up to pos.
        debug_buf_pos!(self.pos, buf.len());
        let (_, buf) = unsafe { buf.split_at_unchecked(self.pos) };

        if let Some(nul) = memchr(0, buf) {
            self.pos += nul;

            #[cfg(debug_assertions)]
            let s = CStr::from_bytes_with_nul(&buf[..=nul]).expect("Expected only a trailing NUL");
            #[cfg(not(debug_assertions))]
            let s = unsafe { CStr::from_bytes_with_nul_unchecked(&buf[..=nul]) };

            Some(s)
        } else {
            None
        }
    }
}
