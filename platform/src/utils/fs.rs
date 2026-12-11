// SPDX-License-Identifier: BSD-2-Clause

use core::{hint::cold_path, mem::MaybeUninit};

use rustix::{
    fd::BorrowedFd,
    io::{Errno, read},
};

use crate::error::{Action, Error};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadRes {
    EOF(usize),
    Full,
}

/// Read until EOF or buf is full.
pub fn read_buf(
    fd: BorrowedFd<'_>,
    buf: &mut [MaybeUninit<u8>],
    msg: &'static str,
) -> Result<ReadRes, Error> {
    let mut nread = 0;

    loop {
        match read(fd, &mut buf[nread..]) {
            Ok((val, _)) => {
                nread += val.len();
                if val.is_empty() {
                    return Ok(ReadRes::EOF(nread));
                } else if nread == buf.len() {
                    return Ok(ReadRes::Full);
                }
            }
            Err(Errno::INTR) => (),
            Err(err) => {
                cold_path();
                return Err(Error {
                    act: Action::Read,
                    err,
                    msg,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rustix::fd::AsFd;

    use crate::{
        error::Error,
        utils::{
            fs::{ReadRes, read_buf},
            test_helpers::{MappedBuffer, input_fd},
        },
    };

    const TEXT: &[u8] = b"Hank Hill";
    const LONG_TEXT: &[u8] = b"That boy ain't right";
    const READ_BUF_ERR: &str = "Testing read_buf";

    #[test]
    fn read_buf_eof() -> Result<(), Error> {
        let fd = input_fd(TEXT)?;
        let mut storage = MappedBuffer::new(LONG_TEXT.len())?;

        let result = read_buf(fd.as_fd(), storage.as_mut_slice(), READ_BUF_ERR)?;
        assert_eq!(result, ReadRes::EOF(TEXT.len()));
        assert_eq!(&storage.as_slice()[..TEXT.len()], TEXT);
        Ok(())
    }

    #[test]
    fn read_buf_full() -> Result<(), Error> {
        let fd = input_fd(LONG_TEXT)?;
        let mut storage = MappedBuffer::new(TEXT.len())?;

        let result = read_buf(fd.as_fd(), storage.as_mut_slice(), READ_BUF_ERR)?;
        assert_eq!(result, ReadRes::Full);
        assert_eq!(storage.as_slice(), &LONG_TEXT[..TEXT.len()]);
        Ok(())
    }
}
