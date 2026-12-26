//! Time zones: UTC, fixed offsets, and the named zones of the IANA time zone database, as the
//! ECMA-262 operations GetOffsetNanosecondsFor, GetPossibleEpochNanoseconds and the named time
//! zone transitions see them.
//!
//! A named zone's offsets come from a sorted table of transitions, and after the last one from
//! a recurring rule when the zone has one. Nothing is cached: a lookup is a binary search or
//! the arithmetic of one year.

use super::NS_PER_DAY;
use super::iso;
use super::parse;
use super::time_zone_data::{self, RULES, TRANSITIONS, ZONES};
use crate::packed::{texts, values};

const NS_PER_SECOND: i128 = 1_000_000_000;
const SECONDS_PER_DAY: i64 = 86_400;

/// A zone of the table: the index of its primary name, its offset before the first transition,
/// its range of transitions, and its recurring rule (255 for none).
pub(super) struct ZoneData(
    pub(super) u16,
    pub(super) i32,
    pub(super) u16,
    pub(super) u16,
    pub(super) u8,
);

/// A yearly change of offset: the `week`-th `weekday` (0 is Sunday, week 5 is the last one) of
/// `month`, `clock` seconds after midnight in the offset before the change.
pub(super) struct Change {
    pub(super) month: u8,
    pub(super) week: u8,
    pub(super) weekday: u8,
    pub(super) clock: i32,
}

/// Daylight saving time that recurs every year, with offsets in seconds.
pub(super) struct Rule {
    pub(super) standard: i32,
    pub(super) daylight: i32,
    pub(super) start: Change,
    pub(super) end: Change,
}

impl Change {
    /// The epoch second of the change in `year`, from the offset `offset`.
    fn time(&self, year: i64, offset: i32) -> i64 {
        let first = iso::epoch_days(year, self.month, 1);
        // 1970-01-01 was a Thursday.
        let weekday = (first + 4).rem_euclid(7);
        let mut day = (i64::from(self.weekday) - weekday).rem_euclid(7);
        day += 7 * (i64::from(self.week) - 1);
        if day >= i64::from(iso::days_in_month(year, self.month)) {
            day -= 7;
        }
        (first + day) * SECONDS_PER_DAY + i64::from(self.clock) - i64::from(offset)
    }
}

impl Rule {
    /// The two changes of `year` in order, each with the offset after it.
    fn changes(&self, year: i64) -> [(i64, i32); 2] {
        let start = (self.start.time(year, self.standard), self.daylight);
        let end = (self.end.time(year, self.daylight), self.standard);
        if start.0 < end.0 {
            [start, end]
        } else {
            [end, start]
        }
    }

    /// The first change after `second`, or the last one at or before it.
    fn change(&self, second: i64, next: bool) -> Option<(i64, i32)> {
        let year = iso::date_from_epoch_days(second.div_euclid(SECONDS_PER_DAY)).year;
        let mut changes = (year - 1..=year + 1).flat_map(|year| self.changes(year));
        if next {
            changes.find(|change| change.0 > second)
        } else {
            changes.take_while(|change| change.0 <= second).last()
        }
    }
}

/// The epoch second of a packed transition and the offset after it, in seconds.
fn unpack(transition: i64) -> (i64, i32) {
    let offset = (transition & 0x7_FFFF) as i32 - (1 << 18);
    (transition >> 20, offset)
}

impl ZoneData {
    fn transitions(&self) -> &'static [i64] {
        TRANSITIONS
            .get(usize::from(self.2)..usize::from(self.3))
            .unwrap_or_default()
    }

    /// The last transition at or before `second`.
    fn transition_before(&self, second: i64) -> Option<(i64, i32)> {
        let transitions = self.transitions();
        let count = transitions.partition_point(|&transition| unpack(transition).0 <= second);
        let last = transitions[..count].last().map(|&last| unpack(last));
        if count < transitions.len() {
            return last;
        }
        let recurring = RULES
            .get(usize::from(self.4))
            .and_then(|rule| rule.change(second, false));
        match (last, recurring) {
            (Some(last), Some(recurring)) if recurring.0 <= last.0 => Some(last),
            (last, recurring) => recurring.or(last),
        }
    }

    /// Whether daylight saving time is in effect: the later offset in the year of a recurring
    /// rule, or what the table says.
    fn is_daylight(&self, second: i64) -> bool {
        let transitions = self.transitions();
        let count = transitions.partition_point(|&transition| unpack(transition).0 <= second);
        let rule = RULES.get(usize::from(self.4));
        match rule.filter(|_| count == transitions.len()) {
            Some(rule) => self.offset_at(second) == rule.standard.max(rule.daylight),
            None => transitions[..count]
                .last()
                .is_some_and(|last| last & 1 << 19 != 0),
        }
    }

    /// The first transition after `second`.
    fn transition_after(&self, second: i64) -> Option<(i64, i32)> {
        let transitions = self.transitions();
        let count = transitions.partition_point(|&transition| unpack(transition).0 <= second);
        if let Some(&next) = transitions.get(count) {
            return Some(unpack(next));
        }
        RULES
            .get(usize::from(self.4))
            .and_then(|rule| rule.change(second, true))
    }

    fn offset_at(&self, second: i64) -> i32 {
        self.transition_before(second)
            .map_or(self.1, |(_, offset)| offset)
    }
}

texts!(static NAMES = time_zone_data::NAMES, 0);
values!(static ZONE_OF_NAME: u16 = time_zone_data::NAMES, 1);
texts!(static REGIONS = time_zone_data::ZONES_OF_REGION, 0);
values!(
    static NAME_IN_REGION: u16 = time_zone_data::ZONES_OF_REGION,
    1
);

fn name_at(index: u16) -> Option<&'static str> {
    NAMES.text(usize::from(index), 0)
}

/// A time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Zone {
    /// A UTC offset in whole minutes.
    Offset(i16),
    /// A named zone: its index in [`NAMES`]. Links keep their own name.
    Named(u16),
}

/// The slot value of the first named zone; an offset slot holds its minutes, below a day.
const NAMED_SLOT: f64 = 10_000.0;

/// The instants a wall-clock time can name: none in a gap, two when it repeats.
pub(crate) type PossibleInstants = ([i128; 2], usize);

impl Zone {
    pub(crate) fn utc() -> Zone {
        Zone::named("UTC").unwrap_or(Zone::Offset(0))
    }

    /// GetAvailableNamedTimeZoneIdentifier: the zone `name` names, ignoring ASCII case.
    pub(crate) fn named(name: &str) -> Option<Zone> {
        fn key(text: &str) -> impl Iterator<Item = u8> + '_ {
            text.bytes().map(|byte| byte.to_ascii_lowercase())
        }
        let found = NAMES.find_by(|known| key(known).cmp(key(name)));
        found.map(|index| Zone::Named(index as u16))
    }

    /// The time zone of an identifier: an offset in minutes or an available name.
    pub(crate) fn from_identifier(identifier: &str) -> Option<Zone> {
        match parse::parse_minute_offset(identifier) {
            Some(offset) => Some(Zone::Offset((offset / 60_000_000_000) as i16)),
            None => Zone::named(identifier),
        }
    }

    fn data(self) -> Option<&'static ZoneData> {
        let Zone::Named(name) = self else {
            return None;
        };
        let zone = ZONE_OF_NAME.get(usize::from(name))?;
        ZONES.get(usize::from(*zone))
    }

    pub(crate) fn id(self) -> String {
        match self {
            Zone::Offset(minutes) => {
                super::format_offset_minutes(i64::from(minutes) * 60_000_000_000)
            }
            Zone::Named(name) => name_at(name).unwrap_or("UTC").to_owned(),
        }
    }

    /// TimeZoneEquals: the same offset, or names of one zone.
    pub(crate) fn is_same(self, other: Zone) -> bool {
        match (self.data(), other.data()) {
            (Some(one), Some(two)) => one.0 == two.0,
            _ => self == other,
        }
    }

    pub(crate) fn slot(self) -> f64 {
        match self {
            Zone::Offset(minutes) => f64::from(minutes),
            Zone::Named(name) => NAMED_SLOT + f64::from(name),
        }
    }

    pub(crate) fn from_slot(slot: f64) -> Zone {
        if slot >= NAMED_SLOT {
            Zone::Named((slot - NAMED_SLOT) as u16)
        } else {
            Zone::Offset(slot as i16)
        }
    }

    /// GetOffsetNanosecondsFor: the offset from UTC at an instant.
    pub(crate) fn offset_at(self, nanoseconds: i128) -> i128 {
        match (self, self.data()) {
            (Zone::Offset(minutes), _) => i128::from(minutes) * 60 * NS_PER_SECOND,
            (_, Some(data)) => {
                let second = nanoseconds.div_euclid(NS_PER_SECOND) as i64;
                i128::from(data.offset_at(second)) * NS_PER_SECOND
            }
            _ => 0,
        }
    }

    /// Whether daylight saving time is in effect at an instant.
    pub(crate) fn is_daylight(self, nanoseconds: i128) -> bool {
        let second = nanoseconds.div_euclid(NS_PER_SECOND) as i64;
        self.data().is_some_and(|data| data.is_daylight(second))
    }

    /// The primary identifier of a named zone.
    pub(crate) fn primary(self) -> Option<&'static str> {
        name_at(self.data()?.0)
    }

    /// GetPossibleEpochNanoseconds without its range check: the instants whose wall-clock time
    /// is `local` nanoseconds, in order.
    pub(crate) fn possible_instants(self, local: i128) -> PossibleInstants {
        let mut instants = ([0; 2], 0);
        // No zone changes its offset twice within two days, or by more than a day.
        for near in [local - NS_PER_DAY, local + NS_PER_DAY] {
            let candidate = local - self.offset_at(near);
            let fits = candidate + self.offset_at(candidate) == local;
            let (found, count) = &mut instants;
            if fits && !found[..*count].contains(&candidate) {
                found[*count] = candidate;
                *count += 1;
            }
        }
        let (found, count) = &mut instants;
        found[..*count].sort_unstable();
        instants
    }

    /// GetNamedTimeZoneNextTransition or GetNamedTimeZonePreviousTransition.
    pub(crate) fn transition(self, nanoseconds: i128, next: bool) -> Option<i128> {
        let data = self.data()?;
        let start = if next { nanoseconds } else { nanoseconds - 1 };
        let mut from = start.div_euclid(NS_PER_SECOND) as i64;
        loop {
            let (second, offset) = if next {
                data.transition_after(from)?
            } else {
                data.transition_before(from)?
            };
            // The table also has changes to daylight saving time that keep the offset.
            if data.offset_at(second - 1) != offset {
                return Some(i128::from(second) * NS_PER_SECOND);
            }
            from = if next { second } else { second - 1 };
        }
    }
}

/// The primary identifier of every zone, sorted.
pub(crate) fn primary_names() -> Vec<&'static str> {
    let names = ZONES.iter().filter_map(|zone| name_at(zone.0));
    let mut names: Vec<&str> = names.collect();
    names.sort_unstable();
    names
}

/// The region that uses a zone, and whether it uses no other one.
pub(crate) fn region_of(name: &str) -> Option<(&'static str, bool)> {
    let row = NAME_IN_REGION
        .iter()
        .position(|&index| name_at(index) == Some(name))?;
    let region = REGIONS.text(row, 0)?;
    let count = REGIONS.names().filter(|other| *other == region).count();
    Some((region, count == 1))
}

/// The zones in common use in a region, sorted.
pub(crate) fn names_in_region(region: &str) -> Vec<&'static str> {
    let found = REGIONS
        .names()
        .zip(&NAME_IN_REGION)
        .filter(|(code, _)| *code == region)
        .filter_map(|(_, &name)| name_at(name));
    let mut names: Vec<&str> = found.collect();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::super::time_zone_data::VERSION;
    use super::*;

    fn zone(name: &str) -> Zone {
        Zone::named(name).unwrap_or_else(|| panic!("{name} exists in {VERSION}"))
    }

    fn seconds(year: i64, month: u8, day: i64, hour: i64) -> i64 {
        iso::epoch_days(year, month, day) * SECONDS_PER_DAY + hour * 3600
    }

    fn nanoseconds(year: i64, month: u8, day: i64, hour: i64) -> i128 {
        i128::from(seconds(year, month, day, hour)) * NS_PER_SECOND
    }

    #[test]
    fn slots_and_names_round_trip() {
        for zone in [Zone::Offset(0), Zone::Offset(-1439), Zone::utc()] {
            assert_eq!(Zone::from_slot(zone.slot()), zone);
        }
        for name in NAMES.names() {
            assert_eq!(zone(name).id(), name);
            assert_eq!(zone(&name.to_uppercase()).id(), name);
            assert_eq!(Zone::from_slot(zone(name).slot()), zone(name));
        }
        assert_eq!(Zone::from_identifier("-01:30"), Some(Zone::Offset(-90)));
        assert_eq!(Zone::from_identifier("Mars/Olympus"), None);
    }

    #[test]
    fn links_are_the_same_zone_but_keep_their_name() {
        assert!(zone("Asia/Calcutta").is_same(zone("Asia/Kolkata")));
        assert!(zone("GMT").is_same(zone("UTC")));
        assert!(!zone("Europe/Oslo").is_same(zone("Europe/Berlin")));
        assert!(!zone("UTC").is_same(Zone::Offset(0)));
    }

    #[test]
    fn offsets_follow_the_table_and_then_the_rule() {
        let new_york = zone("America/New_York").data().expect("has data");
        assert_eq!(new_york.offset_at(seconds(1800, 1, 1, 0)), -17_762);
        assert_eq!(new_york.offset_at(seconds(2020, 3, 8, 7) - 1), -18_000);
        assert_eq!(new_york.offset_at(seconds(2020, 3, 8, 7)), -14_400);
        assert_eq!(new_york.offset_at(seconds(2200, 7, 1, 0)), -14_400);
        assert_eq!(new_york.offset_at(seconds(2200, 12, 1, 0)), -18_000);
        let sydney = zone("Australia/Sydney").data().expect("has data");
        assert_eq!(sydney.offset_at(seconds(2100, 1, 1, 0)), 39_600);
        assert_eq!(sydney.offset_at(seconds(2100, 7, 1, 0)), 36_000);
    }

    #[test]
    fn every_transition_changes_something_and_is_found_both_ways() {
        for name in NAMES.names() {
            let data = zone(name).data().expect("has data");
            let mut second = i64::MIN >> 20;
            let mut before = (data.1, false);
            while let Some((next, after)) = data.transition_after(second) {
                if next > seconds(2060, 1, 1, 0) {
                    break;
                }
                assert!(next > second, "{name}");
                let now = (after, data.is_daylight(next));
                assert_ne!(before, now, "{name} at {next}");
                assert_eq!(data.offset_at(next - 1), before.0, "{name} at {next}");
                assert_eq!(data.transition_before(next), Some((next, after)), "{name}");
                (second, before) = (next, now);
            }
        }
    }

    #[test]
    fn daylight_saving_time_is_the_one_in_summer() {
        let is_daylight = |name: &str, year: i64, month: u8| {
            zone(name).is_daylight(nanoseconds(year, month, 1, 0))
        };
        for (name, month) in [
            ("Europe/Dublin", 7),
            ("Europe/Paris", 7),
            ("Australia/Sydney", 1),
        ] {
            for year in [2005, 2024, 2100] {
                assert!(is_daylight(name, year, month), "{name} in {year}");
                assert!(!is_daylight(name, year, 8 - month), "{name} in {year}");
            }
        }
        // Namibia and the Yukon stay on what was their summer time.
        assert!(is_daylight("Africa/Windhoek", 2005, 1));
        assert!(!is_daylight("Africa/Windhoek", 2024, 1));
        assert!(is_daylight("America/Whitehorse", 2020, 7));
        assert!(!is_daylight("America/Whitehorse", 2021, 7));
        let winter = nanoseconds(2020, 6, 1, 0);
        assert_eq!(zone("America/Whitehorse").transition(winter, true), None);
    }

    #[test]
    fn gaps_and_repeated_times() {
        let vancouver = zone("America/Vancouver");
        assert_eq!(vancouver.possible_instants(nanoseconds(2020, 3, 8, 2)).1, 0);
        let (instants, count) = vancouver.possible_instants(nanoseconds(2020, 11, 1, 1));
        assert_eq!(count, 2);
        assert_eq!(instants[1] - instants[0], 3_600 * NS_PER_SECOND);
        // Samoa skipped December 30, 2011.
        assert_eq!(
            zone("Pacific/Apia")
                .possible_instants(nanoseconds(2011, 12, 30, 5))
                .1,
            0
        );
    }
}
