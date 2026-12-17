// SPDX-License-Identifier: BSD-2-Clause

use core::{
    ffi::CStr,
    hint::cold_path,
    iter::{ExactSizeIterator, FusedIterator},
    mem::MaybeUninit,
    num::NonZeroUsize,
    range::Range,
    slice,
};

use rustix::{
    fd::{AsFd, BorrowedFd},
    fs::{Mode, OFlags, fstat},
    io::Errno,
};
use systemi_platform::{
    error::{Action, Error},
    resolve_beneath,
    utils::buffer::{BufferCStr, BufferFd},
};

/// Default zoneinfo location.
pub const ZONEINFO: &CStr = c"/usr/share/zoneinfo/";

const TZ_STR: usize = 40;
const TZ_AMT: usize = 450;

#[derive(Clone, Copy)]
pub struct TimeZone {
    bytes: [u8; TZ_STR],
    len: NonZeroUsize,
}

impl TimeZone {
    pub const fn as_str(&self) -> &str {
        // SAFETY: TimeZone is always a valid string.
        unsafe {
            let (bytes, _) = self.bytes.split_at_unchecked(self.len.get());
            str::from_utf8_unchecked(bytes)
        }
    }

    pub const fn as_cstr(&self) -> &CStr {
        // SAFETY: TimeZone is always a valid CStr.
        unsafe {
            let (bytes, _) = self.bytes.split_at_unchecked(self.len.get());
            CStr::from_bytes_with_nul_unchecked(bytes)
        }
    }
}

/// Sorted time zones from zone1970.tab as NUL terminated [`CStr`]s.
pub struct TimeZoneEntries<'tzs> {
    entries: [&'tzs CStr; TZ_AMT],
    valid: usize,
}

impl Default for TimeZoneEntries<'_> {
    fn default() -> Self {
        Self {
            entries: [c""; TZ_AMT],
            valid: 0,
        }
    }
}

impl<'tzs> TimeZoneEntries<'tzs> {
    /// Push a new [`CStr`]. Panics on full.
    fn push(&mut self, tz: &'tzs CStr) {
        self.entries[self.valid] = tz;
        self.valid += 1;
    }

    const fn slice(&self) -> &[&'tzs CStr] {
        unsafe { self.entries.split_at_unchecked(self.valid).0 }
    }

    /// Search for time zone.
    pub fn search(&self, tz: &CStr) -> bool {
        let (entries, _) = unsafe { self.entries.split_at_unchecked(self.valid) };
        entries.binary_search(&tz).is_ok()
    }

    pub const fn iter(&self) -> TimeZoneEntriesIter<'_, '_> {
        TimeZoneEntriesIter { tzs: self, pos: 0 }
    }
}

/// Flat buffer of time zone names as NUL terminated strings.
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
    /// Parse zone1970.tab with respect to zoneinfo, a directory.
    pub fn parse_zone1790(
        &mut self,
        zoneinfo: BorrowedFd<'_>,
    ) -> Result<TimeZoneEntries<'_>, Error> {
        let zonetab = resolve_beneath(
            zoneinfo,
            c"zone1970.tab",
            OFlags::RDONLY,
            Mode::empty(),
            "Opening zone1970.tab to read time zones",
        )?;

        self.parse_time_zones_with(zonetab.as_fd())
    }

    /// Parse `zonetabfd` as zone1970.tab or something compatible.
    ///
    /// `zonetabfd` should be a readable file descriptor to a plain text file with a zone1970
    /// compatible layout.
    pub fn parse_time_zones_with(
        &mut self,
        zonetabfd: BorrowedFd<'_>,
    ) -> Result<TimeZoneEntries<'_>, Error> {
        // zone1970.tab is only like, 18K so this buffer has ample room.
        let mut raw_buf = [MaybeUninit::uninit(); 32 * 1024];
        let mut raw_buf = BufferFd::new(&mut raw_buf);
        raw_buf.read_eof(zonetabfd, "Reading /usr/share/zoneinfo/zone1970.tab")?;

        let stat = fstat(zonetabfd).map_err(|err| Error {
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
        let mut ranges = [Range { start: 0, end: 0 }; TZ_AMT];
        let mut tz_buf = BufferCStr::new(&mut self.bytes);
        ranges[0] = tz_buf.push_cstr_range(c"UTC")?;
        self.valid = 1;

        let zonetab = str::from_utf8(raw_buf.as_slice()).map_err(|_| Error {
            act: Action::Sanity,
            err: Errno::INVAL,
            msg: "zone1970.tab should ALWAYS be UTF8",
        })?;
        // Example:
        // CH,DE,LI	+4723+00832	Europe/Zurich	Büsingen
        for line in zonetab.lines().filter_map(|l| {
            (!l.starts_with('#'))
                .then(|| l.split_whitespace().nth(2))
                .flatten()
        }) {
            ranges[self.valid] = tz_buf.push_str_range(line.trim())?;
            self.valid += 1;
        }

        let mut entries = TimeZoneEntries::default();
        for range in &ranges[..self.valid] {
            let slice = unsafe {
                slice::from_raw_parts(
                    self.bytes.as_ptr().cast::<u8>().add(range.start),
                    range.end - range.start,
                )
            };
            entries.push(unsafe { CStr::from_bytes_with_nul_unchecked(slice) });
        }
        entries.entries[..self.valid].sort_unstable();

        Ok(entries)
    }
}

pub struct TimeZoneEntriesIter<'entries, 'tz> {
    tzs: &'entries TimeZoneEntries<'tz>,
    pos: usize,
}

impl<'entries, 'tz> Iterator for TimeZoneEntriesIter<'entries, 'tz> {
    type Item = &'tz CStr;

    fn next(&mut self) -> Option<Self::Item> {
        let timezone = self.tzs.slice().get(self.pos)?;
        self.pos += 1;
        Some(timezone)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.tzs.valid - self.pos;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for TimeZoneEntriesIter<'_, '_> {}
impl FusedIterator for TimeZoneEntriesIter<'_, '_> {}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rustix::{
        fd::AsFd,
        fs::{Mode, OFlags, open},
    };
    use systemi_platform::error::{Action, Error};

    use crate::time_zone::{TimeZones, ZONEINFO};

    #[test]
    fn time_zone_entries_parse() -> Result<(), Error> {
        let zoneinfo = open(
            ZONEINFO,
            OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|err| Error {
            act: Action::Open,
            err,
            msg: "Opening zone1970.tab from its default location",
        })?;

        let mut timezones = TimeZones::default();
        let entries = timezones.parse_zone1790(zoneinfo.as_fd())?;

        assert!(entries.search(c"UTC"), "Dude, where's UTC?");
        assert!(entries.search(c"Europe/Zurich"));
        assert!(!entries.search(c"Hyrule"));
        assert!(
            entries.iter().all(|tz| !tz.to_bytes().is_empty()),
            "Empty time zone"
        );

        let mut iter = entries.iter();
        for tz in &mut iter {
            tz.to_str().unwrap();
        }
        assert!(iter.next().is_none());

        Ok(())
    }

    /// Test a file of fake time zones.
    ///
    /// This is useful to ensure all of the time zones parse despite any assumptions made in the
    /// parser itself.
    #[test]
    fn time_zone_entries_fake() -> Result<(), Error> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("zone666.tab");
        let zoneinfo = open(
            path,
            OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::RDONLY,
            Mode::empty(),
        )
        .map_err(|err| Error {
            act: Action::Open,
            err,
            msg: "Opening zone666.tab from assets/zone666.tab",
        })?;

        let mut timezones = TimeZones::default();
        let entries = timezones.parse_time_zones_with(zoneinfo.as_fd())?;

        let mut iter = entries.iter();
        assert_eq!(c"Hoenn/Rustboro_City", iter.next().unwrap());
        assert_eq!(c"Hyrule", iter.next().unwrap());
        assert_eq!(c"Johto/New_Bark_Town", iter.next().unwrap());
        assert_eq!(c"Kanto/Saffron_City", iter.next().unwrap());
        assert_eq!(c"Mars/UAC", iter.next().unwrap());
        assert_eq!(c"Sinnoh/Floaroma_Town", iter.next().unwrap());
        assert_eq!(c"UTC", iter.next().unwrap());
        assert!(iter.next().is_none());

        Ok(())
    }
}
