// SPDX-License-Identifier: BSD-2-Clause

mod buffercstr;
mod bufferfd;

pub mod buffer {
    pub use super::buffercstr::{BufferCStr, BufferCStrIter};
    pub use super::bufferfd::BufferFd;
}

pub mod fs;
pub use fs::{ReadRes, read_buf};

#[cfg(test)]
pub mod test_helpers {
    use core::{
        mem::MaybeUninit,
        ptr::{self, NonNull},
        slice,
    };

    use rustix::{
        fd::OwnedFd,
        io::{Errno, write},
        mm::{MapFlags, ProtFlags, mmap_anonymous, munmap},
        pipe::pipe,
    };

    use crate::error::{Action, Error};

    const MAPPED_BUFFER_ERR: &str = "Memory mapping buffer";
    const INPUT_FD_ERR: &str = "Writing bytes to pipe to create input FD";

    pub struct MappedBuffer {
        map: NonNull<MaybeUninit<u8>>,
        len: usize,
    }

    impl MappedBuffer {
        pub fn new(len: usize) -> Result<Self, Error> {
            let map = unsafe {
                mmap_anonymous(
                    ptr::null_mut(),
                    len,
                    ProtFlags::READ | ProtFlags::WRITE,
                    MapFlags::PRIVATE,
                )
            }
            .map_err(|err| Error {
                act: Action::Mmap,
                err,
                msg: MAPPED_BUFFER_ERR,
            })?;
            let ptr = NonNull::new(map.cast()).ok_or(Error {
                act: Action::Mmap,
                err: Errno::INVAL,
                msg: MAPPED_BUFFER_ERR,
            })?;

            Ok(Self { map: ptr, len })
        }

        pub const fn as_slice(&self, len: usize) -> &[u8] {
            unsafe { slice::from_raw_parts(self.map.as_ptr().cast(), len) }
        }

        pub const fn as_mut_slice(&mut self) -> &mut [MaybeUninit<u8>] {
            unsafe { slice::from_raw_parts_mut(self.map.as_ptr(), self.len) }
        }
    }

    impl Drop for MappedBuffer {
        fn drop(&mut self) {
            // Panicking in Drop is ill-advised, but this is test-only cleanup.
            let result =
                unsafe { munmap(self.map.as_ptr().cast(), self.len) }.map_err(|err| Error {
                    act: Action::Munmap,
                    err,
                    msg: MAPPED_BUFFER_ERR,
                });
            assert!(result.is_ok(), "munmap failed: {:?}", result.err());
        }
    }

    pub fn input_fd(input: &[u8]) -> Result<OwnedFd, Error> {
        let (read_fd, write_fd) = pipe().map_err(|err| Error {
            act: Action::Pipe,
            err,
            msg: INPUT_FD_ERR,
        })?;
        let mut written = 0;
        // TODO: Add a helper for this in super
        while written < input.len() {
            match write(&write_fd, &input[written..]) {
                Ok(n) => {
                    assert!(n > 0);
                    written += n;
                }
                Err(Errno::INTR) => (),
                Err(err) => {
                    return Err(Error {
                        act: Action::Write,
                        err,
                        msg: INPUT_FD_ERR,
                    });
                }
            }
        }

        Ok(read_fd)
    }
}
