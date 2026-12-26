//! Dates and times as text: the values of the fields of a pattern.

use super::cldr::{DAY_PERIODS, Locale};
use super::date_patterns::{
    DAY_PERIOD, DateData, FRACTION, Field, HOUR, Item, MINUTE, Pattern, SECOND, ZONE,
};
use super::numbers::{Part, localize_digits};
use super::zone_names::{ZoneForm, zone_name};
use crate::temporal::calendar::Calendar;
use crate::temporal::calendar_math::{CalendarDate, MonthCode, era_of, from_iso};
use crate::temporal::iso::{self, IsoDate, Time};
use crate::temporal::time_zone::Zone;

/// A point in time with its date and time in a zone.
#[derive(Clone, Copy, Debug)]
pub(super) struct Moment {
    pub(super) date: IsoDate,
    pub(super) time: Time,
    /// The zone and the nanoseconds since the epoch, which name the zone.
    pub(super) zone: Zone,
    pub(super) instant: i128,
}

impl Moment {
    pub(super) fn new(instant: i128, zone: Zone) -> Moment {
        const DAY: i128 = crate::temporal::NS_PER_DAY;
        let local = instant + zone.offset_at(instant);
        Moment {
            date: iso::date_from_epoch_days(local.div_euclid(DAY) as i64),
            time: Time::from_nanoseconds(local.rem_euclid(DAY)),
            zone,
            instant,
        }
    }
}

/// A date in a calendar.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fields {
    pub(super) date: CalendarDate,
    pub(super) month_code: MonthCode,
    /// The calendar whose eras the date has, and the index of the era in the data.
    era_calendar: &'static str,
    pub(super) era: usize,
    pub(super) era_year: i64,
    is_leap: bool,
}

/// The name of a calendar in the locale data.
pub(super) fn data_calendar(calendar: Calendar) -> &'static str {
    match calendar {
        Calendar::Iso8601 | Calendar::Gregory => "gregorian",
        Calendar::Ethioaa | Calendar::Ethiopic => "ethiopic",
        Calendar::IslamicCivil | Calendar::IslamicTbla | Calendar::IslamicUmalqura => "islamic",
        calendar => calendar.id(),
    }
}

impl Fields {
    pub(super) fn new(calendar: Calendar, date: IsoDate) -> Fields {
        // The ISO calendar has the dates of the Gregorian one, and its eras for those who ask.
        let calendar = match calendar {
            Calendar::Iso8601 => Calendar::Gregory,
            calendar => calendar,
        };
        let (in_calendar, record) = from_iso(calendar, date);
        let (era, era_year) = match calendar {
            Calendar::Chinese | Calendar::Dangi => ("", in_calendar.year),
            _ => era_of(calendar, date, in_calendar.year),
        };
        let (era_calendar, index) = match era {
            "ce" => ("gregorian", 1),
            "bce" => ("gregorian", 0),
            "roc" | "bh" | "taisho" => (data_calendar(calendar), 1),
            "am" if data_calendar(calendar) == "ethiopic" => ("ethiopic", 1),
            "showa" => ("japanese", 2),
            "heisei" => ("japanese", 3),
            "reiwa" => ("japanese", 4),
            _ => (data_calendar(calendar), 0),
        };
        Fields {
            date: in_calendar,
            month_code: record.month_code(in_calendar.month),
            era_calendar,
            era: index,
            era_year,
            is_leap: record.is_leap,
        }
    }

    /// The year in the cycle of sixty years.
    fn cyclic_year(&self) -> i64 {
        (self.date.year - 4).rem_euclid(60) + 1
    }
}

/// What a formatter needs besides the pattern and the moment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Formatter {
    pub(super) data: DateData,
    pub(super) calendar: Calendar,
    pub(super) numbering: usize,
}

/// The letter of a width in the keys of the data.
fn width(length: u8) -> char {
    match length {
        4 => 'w',
        5 => 'n',
        _ => 'a',
    }
}

impl Formatter {
    /// The parts of a moment in a pattern. `digits` are the special numbers of a style.
    pub(super) fn format(&self, pattern: &Pattern, digits: &str, moment: &Moment) -> Vec<Part> {
        let fields = Fields::new(self.calendar, moment.date);
        let has = |kind: usize| pattern.fields().any(|field| field.kind() == Some(kind));
        let shown = Time {
            hour: moment.time.hour,
            minute: if has(MINUTE) { moment.time.minute } else { 0 },
            second: if has(SECOND) { moment.time.second } else { 0 },
            ..Time::default()
        };
        let has_year_sign = pattern
            .0
            .iter()
            .any(|item| matches!(item, Item::Text(text) if text.contains('年')));
        let is_japanese =
            self.calendar == Calendar::Japanese && self.data.locale.language() == "ja";
        let digits = match digits {
            "" if is_japanese && has_year_sign => "y=jpanyear",
            digits => digits,
        };
        let mut parts = Vec::with_capacity(pattern.0.len());
        for item in &pattern.0 {
            let (kind, mut value) = match item {
                Item::Text(text) => ("literal", text.clone()),
                Item::Field(field) => {
                    let value = self.field(*field, digits, moment, &fields, &shown);
                    (part_kind(*field), value)
                }
            };
            if value.contains('\u{202f}') {
                // Programs expect plain spaces, not narrow ones that do not break.
                value = value.replace('\u{202f}', " ");
            }
            if !value.is_empty() {
                parts.push(Part { kind, value });
            }
        }
        parts
    }

    /// A number with at least `length` digits.
    fn number(&self, value: i64, field: Field, digits: &str) -> String {
        let system = match digits.split_once('=') {
            _ if field.kind().is_some_and(|kind| kind >= DAY_PERIOD) => "",
            Some((letter, system)) if letter.as_bytes() == [field.letter] => system,
            Some(_) => "",
            None => digits,
        };
        match system {
            "hebr" => return hebrew_number(value),
            "hanidays" => return chinese_day(value),
            "jpanyear" if value == 1 => return "元".to_owned(),
            _ => {}
        }
        let numbering = super::numbers::numbering_index(system).unwrap_or(self.numbering);
        let width = usize::from(field.length);
        let sign = if value < 0 { "-" } else { "" };
        let text = format!("{sign}{:0width$}", value.unsigned_abs());
        localize_digits(&text, numbering)
    }

    fn field(
        &self,
        field: Field,
        digits: &str,
        moment: &Moment,
        fields: &Fields,
        shown: &Time,
    ) -> String {
        let hour = i64::from(moment.time.hour);
        let context = |alone: bool| if alone { 's' } else { 'f' };
        let width = width(field.length);
        let number = |value: i64| self.number(value, field, digits);
        match field.letter {
            b'G' => {
                let data = DateData {
                    calendar: fields.era_calendar,
                    ..self.data
                };
                data.part(&format!("era.{width}"), fields.era).to_owned()
            }
            b'y' | b'Y' | b'u' => {
                let year = match self.calendar {
                    Calendar::Chinese | Calendar::Dangi => fields.cyclic_year(),
                    Calendar::Hebrew if digits == "hebr" => fields.era_year % 1000,
                    _ => fields.era_year,
                };
                number(if field.length == 2 { year % 100 } else { year })
            }
            b'r' => number(fields.date.year),
            b'U' => {
                let index = fields.cyclic_year() as usize - 1;
                let name = self.data.part(&format!("cycle.{width}"), index);
                if name.is_empty() {
                    number(fields.cyclic_year())
                } else {
                    name.to_owned()
                }
            }
            b'M' | b'L' => self.month(field, digits, fields),
            b'E' | b'c' | b'e' => {
                let day = usize::from(moment.date.day_of_week()) % 7;
                let key = format!("day.{}{width}", context(field.letter == b'c'));
                self.data.part(&key, day).to_owned()
            }
            b'd' => number(i64::from(fields.date.day)),
            b'a' | b'b' => self.half_day(field, moment.time.hour),
            b'B' => self.day_period(field, shown),
            b'H' => number(hour),
            b'k' => number((hour + 23) % 24 + 1),
            b'K' => number(hour % 12),
            b'h' => number((hour + 11) % 12 + 1),
            b'm' => number(i64::from(moment.time.minute)),
            b's' => number(i64::from(moment.time.second)),
            b'S' => {
                let text = format!("{:03}", moment.time.millisecond);
                let text = text.get(..usize::from(field.length)).unwrap_or(&text);
                localize_digits(text, self.numbering)
            }
            b'z' | b'O' | b'v' => {
                let form = match field.letter {
                    b'z' => ZoneForm::Specific,
                    b'O' => ZoneForm::Offset,
                    _ => ZoneForm::Generic,
                };
                let is_long = field.length >= 4;
                zone_name(self.data.locale, moment.zone, moment.instant, form, is_long)
            }
            _ => String::new(),
        }
    }

    fn month(&self, field: Field, digits: &str, fields: &Fields) -> String {
        let (number, is_leap) = fields.month_code;
        let has_leap_months = matches!(self.calendar, Calendar::Chinese | Calendar::Dangi);
        let context = if field.letter == b'L' { 's' } else { 'f' };
        let width = width(field.length);
        let (text, pattern) = if field.length < 3 {
            let month = if has_leap_months {
                number
            } else {
                fields.date.month
            };
            let text = self.number(i64::from(month), field, digits);
            (text, "leap.number".to_owned())
        } else {
            let index = match (self.calendar, number, is_leap) {
                // Adar I comes between Shevat and Adar, whose name is another one in leap years.
                (Calendar::Hebrew, 5, true) => 5,
                (Calendar::Hebrew, 6, _) => 6 + usize::from(fields.is_leap),
                (Calendar::Hebrew, 7.., _) => usize::from(number) + 1,
                _ => usize::from(number) - 1,
            };
            let name = self.data.part(&format!("month.{context}{width}"), index);
            (name.to_owned(), format!("leap.{context}{width}"))
        };
        if is_leap && has_leap_months {
            let pattern = self.data.get(&pattern).unwrap_or("{0}");
            return pattern.replace("{0}", &text);
        }
        text
    }

    /// The name of the half of the day.
    fn half_day(&self, field: Field, hour: u8) -> String {
        let name = if hour < 12 { "am" } else { "pm" };
        let key = format!("period.f{}", width(field.length));
        self.data.named(&key, name).unwrap_or_default().to_owned()
    }

    /// The name of the period of the day, as in `in the morning`.
    fn day_period(&self, field: Field, shown: &Time) -> String {
        let key = format!("period.f{}", width(field.length));
        let rules = day_period_rules(self.data.locale);
        let is_noon = (shown.hour, shown.minute, shown.second) == (12, 0, 0);
        if is_noon && rules.split('|').any(|rule| rule == "noon") {
            if let Some(name) = self.data.named(&key, "noon") {
                return name.to_owned();
            }
        }
        let mut started = rules.split('|').filter_map(|rule| {
            let (period, hour) = rule.split_once('=')?;
            let hour: u8 = hour.parse().ok()?;
            (hour <= shown.hour).then_some(period)
        });
        let name = started
            .next_back()
            .and_then(|name| self.data.named(&key, name));
        name.map_or_else(|| self.half_day(field, shown.hour), str::to_owned)
    }
}

/// The periods of the day of a locale: those of an exact time, and `<period>=<first hour>`.
fn day_period_rules(locale: Locale) -> &'static str {
    let mut name = locale.name();
    loop {
        let found = DAY_PERIODS
            .iter()
            .find(|(names, _)| names.split(' ').any(|known| known == name));
        if let Some((_, rules)) = found {
            return rules;
        }
        match name.rsplit_once('-') {
            Some((shorter, _)) => name = shorter,
            None => return "",
        }
    }
}

/// The type of the part of a field.
fn part_kind(field: Field) -> &'static str {
    match (field.letter, field.kind()) {
        (b'r', _) => "relatedYear",
        (b'U', _) => "yearName",
        (_, Some(DAY_PERIOD)) => "dayPeriod",
        (_, Some(HOUR)) => "hour",
        (_, Some(MINUTE)) => "minute",
        (_, Some(SECOND)) => "second",
        (_, Some(FRACTION)) => "fractionalSecond",
        (_, Some(ZONE)) => "timeZoneName",
        (b'G', _) => "era",
        (b'y' | b'Y' | b'u', _) => "year",
        (b'M' | b'L', _) => "month",
        (b'd', _) => "day",
        _ => "weekday",
    }
}

/// A Hebrew numeral below 10,000, with the marks that tell it from a word.
fn hebrew_number(value: i64) -> String {
    const ONES: [&str; 10] = ["", "א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט"];
    const TENS: [&str; 10] = ["", "י", "כ", "ל", "מ", "נ", "ס", "ע", "פ", "צ"];
    const HUNDREDS: [&str; 10] = ["", "ק", "ר", "ש", "ת", "תק", "תר", "תש", "תת", "תתק"];
    let digit = |unit: i64| (value.unsigned_abs() as i64 / unit % 10) as usize;
    let mut letters = HUNDREDS[digit(100)].to_owned();
    match value % 100 {
        // Other letters would spell a divine name.
        15 => letters.push_str("טו"),
        16 => letters.push_str("טז"),
        _ => {
            letters.push_str(TENS[digit(10)]);
            letters.push_str(ONES[digit(1)]);
        }
    }
    match letters.pop() {
        Some(last) if letters.is_empty() => letters = format!("{last}׳"),
        Some(last) => letters = format!("{letters}״{last}"),
        None => {}
    }
    match digit(1000) {
        0 => letters,
        thousands => format!("{}׳{letters}", ONES[thousands]),
    }
}

/// The name of a day of a month in the Chinese calendar.
fn chinese_day(day: i64) -> String {
    const DIGITS: [&str; 11] = [
        "", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十",
    ];
    let digit = |digit: i64| DIGITS.get(digit as usize).copied().unwrap_or_default();
    match day {
        1..=10 => format!("初{}", digit(day)),
        11..=19 => format!("十{}", digit(day - 10)),
        20 | 30 => format!("{}十", digit(day / 10)),
        21..=29 => format!("廿{}", digit(day - 20)),
        _ => day.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hebrew_and_chinese_numbers() {
        let hebrew = [1, 10, 15, 16, 21, 30, 784, 5784].map(hebrew_number);
        let expected = ["א׳", "י׳", "ט״ו", "ט״ז", "כ״א", "ל׳", "תשפ״ד", "ה׳תשפ״ד"];
        assert_eq!(hebrew, expected);
        let chinese = [1, 10, 15, 20, 26, 30].map(chinese_day);
        assert_eq!(chinese, ["初一", "初十", "十五", "二十", "廿六", "三十"]);
    }
}
