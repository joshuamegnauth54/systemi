// SPDX-License-Identifier: BSD-2-Clause

use core::{mem::MaybeUninit, slice};

use rustix::{fd::BorrowedFd, io::Errno};

use crate::{
    error::{Action, Error},
    utils::fs::{ReadRes, read_buf},
};

// TODO: const_format_args
#[macro_export]
macro_rules! debug_buf_pos {
    ($pos:expr, $len:expr) => {{
        #[cfg(any(debug_assertions, test))]
        let pos: usize = $pos;
        #[cfg(any(debug_assertions, test))]
        let len: usize = $len;
        #[cfg(any(debug_assertions, test))]
        debug_assert!(
            pos <= len,
            "Buffer position is past the end of the slice: position = {}, length = {}",
            pos,
            len
        );
    }};
}

pub struct BufferFd<'slice> {
    buf: &'slice mut [MaybeUninit<u8>],
    pos: usize,
}

impl<'slice> BufferFd<'slice> {
    #[inline]
    pub const fn new(buf: &'slice mut [MaybeUninit<u8>]) -> BufferFd<'slice> {
        Self { buf, pos: 0 }
    }

    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        // TODO: const_format_args
        debug_buf_pos!(self.pos, self.buf.len());
        unsafe { slice::from_raw_parts(self.buf.as_ptr().cast(), self.pos) }
    }

    #[inline]
    pub fn spare_capacity(&mut self) -> &mut [MaybeUninit<u8>] {
        // TODO: const_format_args
        debug_buf_pos!(self.pos, self.buf.len());
        unsafe { self.buf.split_at_mut_unchecked(self.pos).1 }
    }

    /// Read from a file descriptor until EOF or buffer is full.
    pub fn read(&mut self, fd: BorrowedFd<'_>, msg: &'static str) -> Result<(), Error> {
        match read_buf(fd, &mut self.buf[self.pos..], msg)? {
            ReadRes::EOF(n) => {
                self.pos += n;
                debug_buf_pos!(self.pos, self.buf.len());
                Ok(())
            }
            ReadRes::Full => {
                self.pos = self.buf.len();
                Ok(())
            }
        }
    }

    /// Read until EOF but fail on full buffer.
    pub fn read_eof(&mut self, fd: BorrowedFd<'_>, msg: &'static str) -> Result<(), Error> {
        match read_buf(fd, &mut self.buf[self.pos..], msg)? {
            ReadRes::EOF(n) => {
                self.pos += n;
                debug_buf_pos!(self.pos, self.buf.len());
                Ok(())
            }
            ReadRes::Full => {
                self.pos = self.buf.len();
                Err(Error {
                    act: Action::Read,
                    err: Errno::NOSPC,
                    msg,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rustix::{fd::AsFd, io::Errno};

    use crate::{
        error::{Action, Error},
        utils::{
            buffer::BufferFd,
            test_helpers::{MappedBuffer, input_fd},
        },
    };

    const TEXT: &[u8] = b"Hank Hill";
    const LONG_TEXT: &[u8] = b"That boy ain't right";
    const READ_ERR: &str = "Testing read";
    const READ_EOF_ERR: &str = "Testing read_eof";

    fn assert_buffer(buffer: &mut BufferFd<'_>, expected: &[u8]) {
        assert_eq!(buffer.as_slice(), expected);
        assert_eq!(
            buffer.spare_capacity().len(),
            buffer.buf.len() - expected.len()
        );
    }

    #[test]
    fn read_eof() -> Result<(), Error> {
        let fd = input_fd(TEXT)?;
        let mut storage = MappedBuffer::new(LONG_TEXT.len())?;
        let mut buffer = BufferFd::new(storage.as_mut_slice());

        buffer.read(fd.as_fd(), READ_ERR)?;
        assert_buffer(&mut buffer, TEXT);
        Ok(())
    }

    #[test]
    fn read_full() -> Result<(), Error> {
        let fd = input_fd(LONG_TEXT)?;
        let mut storage = MappedBuffer::new(TEXT.len())?;
        let mut buffer = BufferFd::new(storage.as_mut_slice());

        buffer.read(fd.as_fd(), READ_ERR)?;
        assert_buffer(&mut buffer, TEXT);
        Ok(())
    }

    #[test]
    fn read_eof_requires_eof() -> Result<(), Error> {
        let fd = input_fd(TEXT)?;
        let mut storage = MappedBuffer::new(LONG_TEXT.len())?;
        let mut buffer = BufferFd::new(storage.as_mut_slice());

        buffer.read_eof(fd.as_fd(), READ_EOF_ERR)?;
        assert_buffer(&mut buffer, TEXT);
        Ok(())
    }

    #[test]
    fn read_eof_rejects_full() -> Result<(), Error> {
        let fd = input_fd(LONG_TEXT)?;
        let mut storage = MappedBuffer::new(TEXT.len())?;
        let mut buffer = BufferFd::new(storage.as_mut_slice());

        let error = match buffer.read_eof(fd.as_fd(), READ_EOF_ERR) {
            Err(error) => error,
            Ok(()) => {
                return Err(Error {
                    act: Action::Sanity,
                    err: Errno::INVAL,
                    msg: "read_eof unexpectedly accepted a full buffer",
                });
            }
        };
        assert_eq!(error.err, Errno::NOSPC);
        assert_buffer(&mut buffer, TEXT);
        Ok(())
    }
}
