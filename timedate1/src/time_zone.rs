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

#[derive(Default)]
struct TimeZoneEntries<'tzs> {
    entries: [&'tzs CStr; TZ_AMT],
    valid: usize,
}

impl TimeZoneEntries<'_> {
    /// Push a new [`CStr`]. Panics on full.
    fn push(&mut self, s: &CStr) {
        self.entries[self.valid] = s;
        self.valid += 1;
    }
}

pub struct TimeZones {
    bytes: [MaybeUninit<u8>; TZ_STR * TZ_AMT],
    valid: usize,
}

impl Default for TimeZones {
    fn default() -> Self {
        Self {
            bytes: [MaybeUninit::uninit(); TZ_STR * TZ_AMT],
            valid: 0,
        }
    }
}

impl TimeZones {
    pub fn generate_time_zones(
        &mut self,
        zoneinfo: BorrowedFd<'_>,
    ) -> Result<TimeZoneEntries<'_>, Error> {
        let zfd = resolve_beneath(
            zoneinfo,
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
        self.valid = 0;
        let mut entries = TimeZoneEntries::default();
        let mut tz_buf = BufferCStr::new(&mut self.bytes);
        entries.push(
            tz_buf
                .push_cstr(c"UTC")
                .expect("Pushing UTC to empty buffer shouldn't fail"),
        );

        let s = unsafe { str::from_utf8_unchecked(raw_buf.as_slice()) };
        // Example:
        // CH,DE,LI	+4723+00832	Europe/Zurich	Büsingen
        for line in s.lines().filter_map(|l| {
            (!l.starts_with('#'))
                .then(|l| l.split_whitespace().nth(2))
                .flatten()
        }) {
            entries.push(tz_buf.push_str(line)?);
        }

        Ok(entries)
    }
}
