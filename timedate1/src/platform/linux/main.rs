// SPDX-License-Identifier: BSD-2-Clause

use rustix::fd::OwnedFd;
use systemi_platform::error::Error;

pub fn main_privileged(helper: OwnedFd) -> Result<(), Error> {
    todo!()
}

pub fn main_unprivileged(helper: OwnedFd) -> Result<(), Error> {
    todo!()
}
