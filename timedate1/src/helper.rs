// SPDX-License-Identifier: BSD-2-Clause

//! Privileged-unprivileged communication helpers.

use rustix::fd::OwnedFd;
use systemi_platform::error::Error;

use crate::time_zone::TimeZone;

pub struct Privileged {
    socket: OwnedFd,
}

impl Privileged {
    pub const fn new(socket: OwnedFd) -> Self {
        Self { socket }
    }
}

pub struct Unprivileged {
    socket: OwnedFd,
}

impl Unprivileged {
    pub const fn new(socket: OwnedFd) -> Self {
        Self { socket }
    }
}

#[derive(Clone, Copy)]
pub enum MsgToPriv {
    SetTimeZone(TimeZone),
}

#[derive(Clone, Copy)]
pub enum MsgToUnpriv {
    InvalidTimeZone,
    SetTimeZoneSuccess,
    SetTimeZoneFailure(Error),
}
