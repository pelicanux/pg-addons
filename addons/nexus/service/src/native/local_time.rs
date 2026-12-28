//! Unix timestamps written in the computer's time zone.

fn local(timestamp: u64) -> Option<libc::tm> {
    let timestamp = libc::time_t::try_from(timestamp).ok()?;
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    // localtime_r writes the supplied struct when it returns a non-null pointer.
    unsafe {
        if libc::localtime_r(&timestamp, local.as_mut_ptr()).is_null() {
            return None;
        }
        Some(local.assume_init())
    }
}

fn write_date(local: &libc::tm, portuguese: bool) -> String {
    let (day, month, year) = (local.tm_mday, local.tm_mon + 1, local.tm_year + 1900);
    if portuguese {
        format!("{day:02}/{month:02}/{year}")
    } else {
        format!("{month:02}/{day:02}/{year}")
    }
}

pub(super) fn date(timestamp: u64, portuguese: bool) -> Option<String> {
    local(timestamp).map(|local| write_date(&local, portuguese))
}

pub(super) fn date_time(timestamp: u64, portuguese: bool) -> Option<String> {
    let local = local(timestamp)?;
    let (date, minutes, seconds) = (write_date(&local, portuguese), local.tm_min, local.tm_sec);
    Some(if portuguese {
        format!("{date}, {:02}:{minutes:02}:{seconds:02}", local.tm_hour)
    } else {
        let hour = (local.tm_hour + 11) % 12 + 1;
        let half = if local.tm_hour < 12 { "AM" } else { "PM" };
        format!("{date}, {hour}:{minutes:02}:{seconds:02} {half}")
    })
}
