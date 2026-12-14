// SPDX-License-Identifier: BSD-2-Clause

use core::{
    error,
    fmt::{self, Display, Formatter},
};

use rustix::io::Errno;

#[derive(Clone, Copy, Debug)]
pub struct Error {
    pub act: Action,
    pub err: Errno,
    pub msg: &'static str,
}

impl Error {
    #[cold]
    #[inline(never)]
    pub const fn procctl(err: Errno, msg: &'static str) -> Self {
        Self {
            act: Action::Procctl,
            err,
            msg,
        }
    }

    #[cold]
    #[inline(never)]
    pub const fn uid_gid_range() -> Self {
        Error {
            act: Action::Sanity,
            err: Errno::RANGE,
            msg: "UID/GID out of range for uid_t/gid_t",
        }
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.err)
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}]: {}", self.act, self.err, self.msg)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    #[cfg(target_os = "freebsd")]
    CapEnter,
    #[cfg(target_os = "linux")]
    CapGet,
    #[cfg(target_os = "linux")]
    CapSet,
    Close,
    Dup,
    Fcntl,
    Fork,
    Mmap,
    Munmap,
    Open,
    Pipe,
    Procctl,
    Read,
    Sanity,
    SetGid,
    SetGroups,
    SetUid,
    Socket,
    Stat,
    Write,
}

impl Display for Action {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            #[cfg(target_os = "freebsd")]
            Action::CapEnter => write!(f, "cap_enter"),
            #[cfg(target_os = "linux")]
            Action::CapGet => write!(f, "capget"),
            #[cfg(target_os = "linux")]
            Action::CapSet => write!(f, "capset"),
            Action::Close => write!(f, "close"),
            Action::Dup => write!(f, "dup"),
            Action::Fcntl => write!(f, "fcntl"),
            Action::Fork => write!(f, "fork"),
            Action::Mmap => write!(f, "mmap"),
            Action::Munmap => write!(f, "munmap"),
            Action::Open => write!(f, "open[at]"),
            Action::Pipe => write!(f, "pipe"),
            #[cfg(not(target_os = "linux"))]
            Action::Procctl => write!(f, "procctl"),
            #[cfg(target_os = "linux")]
            Action::Procctl => write!(f, "prctl"),
            Action::Read => write!(f, "read"),
            Action::Sanity => write!(f, "sanity"),
            Action::SetGid => write!(f, "setgid"),
            Action::SetGroups => write!(f, "setgroups"),
            Action::SetUid => write!(f, "setuid"),
            Action::Socket => write!(f, "socket"),
            Action::Stat => write!(f, "stat"),
            Action::Write => write!(f, "write"),
        }
    }
}
