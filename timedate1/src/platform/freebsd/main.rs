// SPDX-License-Identifier: BSD-2-Clause

use rustix::fd::OwnedFd;
use systemi_platform::error::Error;

use crate::helper::{Privileged, Unprivileged};

pub fn main_privileged(helper: Privileged) -> Result<(), Error> {
    todo!()
}

pub fn main_unprivileged(helper: Unprivileged) -> Result<(), Error> {
    todo!()
}
