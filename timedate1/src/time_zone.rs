// SPDX-License-Identifier: BSD-2-Clause

use core::{cell::OnceCell, ffi::CStr, hint::cold_path, mem::MaybeUninit};

use rustix::{
    fd::{AsFd, BorrowedFd},
    fs::{Mode, OFlags, fstat},
    io::Errno,
};
use systemi_platform::{
    error::{Action, Error},
    resolve_beneath,
    utils::{
        buffer::{BufferCStr, BufferFd},
        fs::read_buf,
    },
};

const TZ_STR: usize = 40;
const TZ_AMT: usize = 450;

/// Flat buffer of time zone names as NUL terminated strings.
static TZ_BUF: OnceCell<[u8; TIME_ZONE_LEN * TZ_AMT]> = OnceCell::new();

/// All time zones as parsed from zone1970.tab.
pub static TZ_ALL: OnceCell<[TimeZone<'static>; TZ_AMT]> = OnceCell::new();

pub struct TimeZone<'t>(pub &'t CStr);

impl TimeZone<'_> {
    pub fn generate_time_zones(dfd: BorrowedFd<'_>) -> Result<(), Error> {
        // XXX: Redo this to not use a global static
        let zfd = resolve_beneath(
            dfd,
            c"zone1970.tab",
            OFlags::RDONLY,
            Mode::empty(),
            "Opening zone1970.tab to read time zones",
        )?;

        // zone1970.tab is only like, 18K so this buffer has ample room.
        let mut raw_buf = [MaybeUninit::uninit(); 32 * 1024];
        let mut raw_buf = BufferFd::new(&mut raw_buf);
        raw_buf.read_eof(zfd.as_fd(), "Reading /usr/share/zoneinfo/zone1970.tab")?;

        let stat = fstat(zfd.as_fd()).map_err(|err| Error {
            act: Action::Stat,
            err,
            msg: "fstat zone1970.tab descriptor",
        })?;
        // This should never happen since zone1970 is stable.
        if raw_buf.as_slice().len() as i64 != stat.st_size {
            cold_path();
            return Err(Error {
                act: Action::Sanity,
                err: Errno::RANGE,
                msg: "zone1970.tab too large to read into stack buffer",
            });
        }

        // zone1970 is a TSV where the third field is time zone. Let's parse.
        // TODO: get_mut_or_init
        if TZ_BUF.set([0; TIME_ZONE_LEN * TZ_AMT]).is_err()
            && TZ_ALL.set([TimeZone(c"UTC"); TZ_AMT]).is_err()
        {
            return Ok(());
        }

        let mut tz_buf = [MaybeUninit::uninit(); TIME_ZONE_LEN * TZ_AMT];
        let mut tz_buf = BufferCStr::new(&mut tz_buf);
        tz_buf
            .push_cstr(c"UTC")
            .expect("Pushing UTC to empty buffer shouldn't fail");
        let s = unsafe { str::from_utf8_unchecked(raw_buf.as_slice()) };
        // Example:
        // CH,DE,LI	+4723+00832	Europe/Zurich	Büsingen
        for line in s.lines().filter_map(|l| {
            (!l.starts_with('#'))
                .then(|l| l.split_whitespace().nth(2))
                .flatten()
        }) {
            tz_buf.push_str(line)?;
        }

        Ok(())
    }
}
