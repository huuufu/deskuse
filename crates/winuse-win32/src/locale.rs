//! The languages of Windows: the one that it is shown in, and the words for dates and times.

#[cfg(windows)]
use std::collections::{HashMap, HashSet};
#[cfg(windows)]
use std::sync::OnceLock;

#[cfg(windows)]
use windows::core::{w, HSTRING, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, LPARAM, SYSTEMTIME};
#[cfg(windows)]
use windows::Win32::Globalization::{
    EnumSystemLocalesEx, GetDateFormatEx, GetLocaleInfoEx, ENUM_DATE_FORMATS_FLAGS, LOCALE_ALL,
    LOCALE_ICALENDARTYPE, LOCALE_IDATE, LOCALE_S1159, LOCALE_S2359,
};

/// Preferred Windows display (UI) languages of the current user, most preferred first, as
/// BCP 47 tags such as `["ja-JP", "en-US"]`. Returns an empty list if the query fails.
#[cfg(windows)]
pub fn system_ui_languages() -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

    unsafe {
        let mut count: u32 = 0;
        let mut len: u32 = 0;
        // First call reports the required buffer size in UTF-16 units (double-NUL terminated).
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, PWSTR::null(), &mut len)
            .is_err()
            || len == 0
        {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_err()
        {
            return Vec::new();
        }
        buf.split(|unit| *unit == 0)
            .filter(|part| !part.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

/// The words that stand in a date or a time, and what they mean. A word is looked up as [`folded`]
/// writes it.
#[cfg(windows)]
#[derive(Debug, Clone, Default)]
pub struct DayWords {
    /// AM and PM: whether it is the half before noon.
    pub halves: HashMap<String, bool>,
    /// The names of the months, short and long, with their numbers.
    pub months: HashMap<String, u32>,
    pub weekdays: HashSet<String>,
    /// The day is usually written before the month.
    pub day_first: bool,
    /// The years are those of the calendar that most countries have. In Thailand 2026 is 2569.
    pub has_common_years: bool,
}

/// A word without what can be written in more than one way: "p. m." in Mexico, "p.m." in Peru.
#[cfg(windows)]
pub fn folded(word: &str) -> String {
    let counts = word.chars().filter(|sign| !is_loose(*sign));
    counts.flat_map(char::to_lowercase).collect()
}

/// A sign that is left out of a [`folded`] word: spaces, dots, and those that no one sees and that
/// say which way the text runs.
#[cfg(windows)]
pub fn is_loose(sign: char) -> bool {
    sign.is_whitespace() || matches!(sign, '.' | '\u{200e}' | '\u{200f}')
}

#[cfg(windows)]
impl DayWords {
    /// In the language that the person has chosen for dates, and in English.
    pub fn of_this_pc() -> Self {
        Self::of(None)
    }

    /// As if the language `locale` was chosen, for example "es-MX".
    pub fn of(locale: Option<&str>) -> Self {
        let locale = locale.map(HSTRING::from);
        let locale = locale
            .as_ref()
            .map_or(PCWSTR::null(), |it| PCWSTR(it.as_ptr()));
        let calendar = setting(locale, LOCALE_ICALENDARTYPE);
        // Several countries have their own names for its days and months.
        let has_common_years = matches!(&*calendar, "1" | "2" | "9" | "10" | "11" | "12");
        let mut words = Self {
            day_first: setting(locale, LOCALE_IDATE) == "1",
            has_common_years,
            ..Self::default()
        };
        // What was put in first counts, so the own language goes before English.
        words.add_halves(locale);
        if has_common_years {
            words.add_days_and_months(locale);
        }
        words.add_halves(w!("en-US"));
        words.add_days_and_months(w!("en-US"));
        for (half, is_before_noon) in halves_of_all_languages() {
            words.halves.entry(half.clone()).or_insert(*is_before_noon);
        }
        words
    }

    /// Some fields show only the first letter.
    fn add_halves(&mut self, locale: PCWSTR) {
        let [before, after] = halves_of_the_day(locale);
        let first = |word: &str| word.chars().take(1).collect::<String>();
        let first = [first(&before), first(&after)];
        for [before, after] in [[before, after], first] {
            if before != after {
                for (half, is_before_noon) in [(before, true), (after, false)] {
                    self.halves.entry(half).or_insert(is_before_noon);
                }
            }
        }
        self.halves.remove("");
    }

    fn add_days_and_months(&mut self, locale: PCWSTR) {
        let day = |month, day| SYSTEMTIME {
            wYear: 2026,
            wMonth: month,
            wDay: day,
            ..SYSTEMTIME::default()
        };
        for number in 1..=12u16 {
            // Some languages write the name in another way when it stands beside a day.
            for picture in [w!("MMMM"), w!("MMM"), w!("dMMMM"), w!("dMMM")] {
                let name = folded(&written(locale, &day(number, 5), picture));
                let name = name.trim_start_matches('5');
                // The number itself says as much.
                if !name.is_empty() && !name.contains(char::is_numeric) {
                    let number = u32::from(number);
                    self.months.entry(name.into()).or_insert(number);
                }
            }
        }
        for number in 1..=7 {
            let names = [w!("dddd"), w!("ddd")];
            let names = names.map(|picture| folded(&written(locale, &day(3, number), picture)));
            self.weekdays.extend(names);
        }
        self.weekdays.remove("");
    }
}

/// Programs can write in another language than Windows. No two languages that are left here mean
/// different halves of the day with the same word.
#[cfg(windows)]
fn halves_of_all_languages() -> &'static HashMap<String, bool> {
    static HALVES: OnceLock<HashMap<String, bool>> = OnceLock::new();
    unsafe extern "system" fn add(name: PCWSTR, _: u32, all: LPARAM) -> BOOL {
        let all = &mut *(all.0 as *mut [HashSet<String>; 2]);
        for (all, half) in all.iter_mut().zip(halves_of_the_day(name)) {
            // A single letter can be anything in another language: h, m.
            if half.len() > 1 {
                all.insert(half);
            }
        }
        true.into()
    }
    HALVES.get_or_init(|| {
        let mut all: [HashSet<String>; 2] = Default::default();
        // SAFETY: the callback gets the sets back that are passed here, and runs only during the
        // call.
        let _ = unsafe {
            EnumSystemLocalesEx(Some(add), LOCALE_ALL, LPARAM(&raw mut all as isize), None)
        };
        let [before, after] = &all;
        let only_before = before.difference(after).map(|half| (half.clone(), true));
        let only_after = after.difference(before).map(|half| (half.clone(), false));
        only_before.chain(only_after).collect()
    })
}

/// What a language calls the two halves of the day.
#[cfg(windows)]
fn halves_of_the_day(locale: PCWSTR) -> [String; 2] {
    [LOCALE_S1159, LOCALE_S2359].map(|which| folded(&setting(locale, which)))
}

#[cfg(windows)]
fn setting(locale: PCWSTR, which: u32) -> String {
    let mut text = [0u16; 100];
    // SAFETY: fills in the buffer, with a zero at the end that it counts.
    let length = unsafe { GetLocaleInfoEx(locale, which, Some(&mut text)) };
    String::from_utf16_lossy(&text[..usize::try_from(length - 1).unwrap_or(0)])
}

/// A day as a language writes it with this picture.
#[cfg(windows)]
fn written(locale: PCWSTR, day: &SYSTEMTIME, picture: PCWSTR) -> String {
    let (mut text, flags) = ([0u16; 200], ENUM_DATE_FORMATS_FLAGS(0));
    // SAFETY: as above.
    let length = unsafe {
        let none = PCWSTR::null();
        GetDateFormatEx(locale, flags, Some(day), picture, Some(&mut text), none)
    };
    String::from_utf16_lossy(&text[..usize::try_from(length - 1).unwrap_or(0)])
}

/// Non-Windows hosts (development only): derive the language from the POSIX locale variables.
#[cfg(not(windows))]
pub fn system_ui_languages() -> Vec<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .filter(|value| !value.trim().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_ui_languages_are_well_formed_tags() {
        // Read-only query; the result depends on the machine but must always be usable input
        // for `Locale::negotiate` (never panics, no empty entries).
        for tag in system_ui_languages() {
            assert!(!tag.trim().is_empty());
            let _ = winuse_common::Locale::negotiate(&tag);
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_words_for_dates_are_those_of_a_language_and_of_english() {
        let words = DayWords::of(Some("es-MX"));
        assert_eq!(folded("p. m."), "pm");
        assert_eq!(folded("A.\u{202f}M."), "am");
        assert_eq!((words.halves["am"], words.halves["pm"]), (true, false));
        // Its only letter can stand for each of them, and so can the words of other languages.
        assert_eq!((words.halves["a"], words.halves["p"]), (true, false));
        assert_eq!((words.halves["오전"], words.halves["오후"]), (true, false));
        assert_eq!((words.months["marzo"], words.months["march"]), (3, 3));
        assert!(words.weekdays.contains("jueves") && words.weekdays.contains("thursday"));
        assert!(words.day_first && words.has_common_years);
        // Both halves begin with the same letter in Japanese.
        let words = DayWords::of(Some("ja-JP"));
        assert!(words.halves["午前"] && !words.halves.contains_key("午"));
        // The name of a month beside a day can be another one than alone.
        let words = DayWords::of(Some("pl-PL"));
        assert_eq!((words.months["marzec"], words.months["marca"]), (3, 3));
        assert!(!DayWords::of(Some("en-US")).day_first);
        assert!(!DayWords::of(Some("th-TH")).has_common_years);
        // The settings of this PC can be anything, but English is always among them.
        assert!(DayWords::of_this_pc().months.contains_key("december"));
    }
}
