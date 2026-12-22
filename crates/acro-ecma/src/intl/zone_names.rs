//! The names of time zones and offsets (Unicode Technical Standard 35, part 4, section 7).
//!
//! Most names are those of a metazone, which is a group of zones with the same time; which one a
//! zone belongs to depends on the date.

use super::cldr::{Locale, METAZONE_ZONES, METAZONES, PRIMARY_ZONES};
use super::numbers::{default_numbering, localize_digits};
use crate::temporal::time_zone::{Zone, region_of};

/// The forms of a zone name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ZoneForm {
    /// The name for standard or daylight saving time, as in `PST`.
    Specific,
    /// The offset, as in `GMT-8`.
    Offset,
    /// The name whatever the season, as in `PT`.
    Generic,
}

// Positions in the values of `zone.meta.<metazone>` for long names; short ones follow.
const GENERIC: usize = 0;
const STANDARD: usize = 1;
const DAYLIGHT: usize = 2;
const SHORT: usize = 3;

/// The identifier that the names of a zone are under. The data tells more zones apart than those
/// with a history of their own.
fn data_name(zone: Zone) -> Option<&'static str> {
    if zone == Zone::Offset(0) {
        return Some("Etc/GMT");
    }
    let id = zone.id();
    let own = METAZONES.iter().find(|(name, _)| *name == id);
    match own.filter(|(name, _)| !name.starts_with("Etc/")) {
        Some((name, _)) => Some(name),
        None => zone.primary(),
    }
}

fn lookup(table: &'static [(&str, &str)], name: &str) -> Option<&'static str> {
    let found = table
        .binary_search_by(|(known, _)| (*known).cmp(name))
        .ok()?;
    table.get(found).map(|entry| entry.1)
}

/// The metazone of a zone at an instant in nanoseconds.
fn metazone(name: &str, instant: i128) -> Option<&'static str> {
    let minutes = instant.div_euclid(60_000_000_000);
    for span in lookup(&METAZONES, name)?.split('|') {
        let Some((end, metazone)) = span.split_once('=') else {
            return Some(span);
        };
        if end.parse().is_ok_and(|end: i128| minutes < end) {
            return (!metazone.is_empty()).then_some(metazone);
        }
    }
    None
}

/// The zone that a metazone stands for in a region.
fn reference_zone(metazone: &str, region: &str) -> Option<&'static str> {
    let zones = lookup(&METAZONE_ZONES, metazone)?;
    let of = |region: &str| {
        let mut zones = zones.split('|');
        zones.find_map(|zone| zone.strip_prefix(region)?.strip_prefix('='))
    };
    of(region).or_else(|| of("001"))
}

/// The name of a zone or offset at an instant in nanoseconds.
pub(super) fn zone_name(
    locale: Locale,
    zone: Zone,
    instant: i128,
    form: ZoneForm,
    is_long: bool,
) -> String {
    let named = data_name(zone).and_then(|name| {
        let names = Names {
            locale,
            zone,
            name,
            instant,
            first: if is_long { 0 } else { SHORT },
        };
        match form {
            ZoneForm::Offset => None,
            ZoneForm::Specific => names.specific().map(str::to_owned),
            ZoneForm::Generic => names.generic().or_else(|| names.location()),
        }
    });
    // An offset with seconds is a local mean time, before zones had names.
    let has_name = zone.offset_at(instant) % 60_000_000_000 == 0;
    named
        .filter(|_| has_name)
        .unwrap_or_else(|| offset_name(locale, zone.offset_at(instant), is_long))
}

/// An offset in nanoseconds, as in `GMT+5:30`, or `GMT+05:30` for a long one.
fn offset_name(locale: Locale, offset: i128, is_long: bool) -> String {
    let parts = locale.parts("zone");
    let part = |index: usize| parts.get(index).copied().unwrap_or_default();
    let seconds = (offset / 1_000_000_000).unsigned_abs();
    let (ahead, behind) = part(1).split_once(';').unwrap_or((part(1), part(1)));
    let format = if offset < 0 { behind } else { ahead };
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    let (sign, rest) = format.split_once('H').unwrap_or((format, ""));
    let separator = rest.trim_start_matches('H').split('m').next();
    let separator = separator.unwrap_or(":");
    let mut text = if is_long {
        format!("{hours:02}{separator}{minutes:02}")
    } else if minutes == 0 && seconds.is_multiple_of(60) {
        hours.to_string()
    } else {
        format!("{hours}{separator}{minutes:02}")
    };
    if !seconds.is_multiple_of(60) {
        text.push_str(&format!("{separator}{:02}", seconds % 60));
    }
    // Hours alone go without what follows the minutes.
    let end = match format.rsplit_once('m') {
        Some((_, end)) if text.contains(separator) => end,
        _ => "",
    };
    part(0).replace(
        "{0}",
        &format!(
            "{sign}{}{end}",
            localize_digits(&text, default_numbering(locale))
        ),
    )
}

/// The names of a zone at an instant.
struct Names {
    locale: Locale,
    zone: Zone,
    name: &'static str,
    instant: i128,
    /// The position of the first name of the length that is asked for.
    first: usize,
}

impl Names {
    /// The name of one kind that the zone has by itself.
    fn own(&self, kind: usize) -> Option<&'static str> {
        let parts = self.locale.parts(&format!("zone.name.{}", self.name));
        // The name of the city comes first.
        let name = parts.get(1 + self.first + kind).copied();
        name.filter(|name| !name.is_empty())
    }

    fn of_metazone(&self, metazone: &str, kind: usize) -> Option<&'static str> {
        let parts = self.locale.parts(&format!("zone.meta.{metazone}"));
        let name = parts.get(self.first + kind).copied();
        name.filter(|name| !name.is_empty())
    }

    fn metazone(&self) -> Option<&'static str> {
        metazone(self.name, self.instant)
    }

    fn specific(&self) -> Option<&'static str> {
        let is_daylight = self.zone.is_daylight(self.instant);
        let kind = if is_daylight { DAYLIGHT } else { STANDARD };
        self.own(kind)
            .or_else(|| self.of_metazone(self.metazone()?, kind))
    }

    /// Whether the zone has daylight saving time within about half a year.
    fn has_daylight_nearby(&self) -> bool {
        const HALF_YEAR: i128 = 184 * crate::temporal::NS_PER_DAY;
        if self.zone.is_daylight(self.instant) {
            return true;
        }
        let before = self.zone.transition(self.instant + 1, false);
        let was_daylight = before.is_some_and(|before| {
            self.instant - before < HALF_YEAR && self.zone.is_daylight(before - 1)
        });
        let after = self.zone.transition(self.instant, true);
        was_daylight
            || after.is_some_and(|after| {
                after - self.instant < HALF_YEAR && self.zone.is_daylight(after)
            })
    }

    /// The name that does not say whether it is daylight saving time.
    fn generic(&self) -> Option<String> {
        if let Some(name) = self.own(GENERIC) {
            return Some(name.to_owned());
        }
        let metazone = self.metazone()?;
        let generic = self.of_metazone(metazone, GENERIC);
        if !self.has_daylight_nearby() {
            let standard = self.own(STANDARD);
            let standard = standard.or_else(|| self.of_metazone(metazone, STANDARD));
            let differs = |name: &&str| {
                generic.is_none_or(|generic| generic.to_lowercase() != name.to_lowercase())
            };
            if let Some(name) = standard.filter(differs) {
                return Some(name.to_owned());
            }
        }
        let generic = generic?;
        let reference = reference_zone(metazone, &self.region());
        let agrees = reference.and_then(Zone::named).is_none_or(|reference| {
            reference.offset_at(self.instant) == self.zone.offset_at(self.instant)
                && reference.is_daylight(self.instant) == self.zone.is_daylight(self.instant)
        });
        if agrees || reference == Some(self.name) {
            return Some(generic.to_owned());
        }
        // The rest of the metazone has another time now.
        let place = match region_of(self.name) {
            Some((region, _)) if reference_zone(metazone, region) == Some(self.name) => {
                self.region_name(region)
            }
            _ => self.city(),
        };
        let format = self.locale.parts("zone").get(3).copied();
        let format = format.unwrap_or("{1} ({0})");
        Some(format.replace("{0}", &place).replace("{1}", generic))
    }

    /// The region of the locale.
    fn region(&self) -> String {
        let tag = super::locale_tag::canonical(self.locale.name());
        tag.map_or_else(
            || "001".to_owned(),
            |tag| super::locale::preferred_region(&tag),
        )
    }

    fn region_name(&self, region: &str) -> String {
        let name = self.locale.get(&format!("name.region.{region}"));
        name.unwrap_or(region).to_owned()
    }

    fn city(&self) -> String {
        let parts = self.locale.parts(&format!("zone.name.{}", self.name));
        match parts.first() {
            Some(city) if !city.is_empty() => (*city).to_owned(),
            _ => {
                let last = self.name.rsplit('/').next().unwrap_or(self.name);
                last.replace('_', " ")
            }
        }
    }

    /// The name of the place, as in `Tokyo Time`, for a zone that belongs to a region.
    fn location(&self) -> Option<String> {
        let (region, is_only) = region_of(self.name)?;
        let place = if is_only || PRIMARY_ZONES.contains(&self.name) {
            self.region_name(region)
        } else {
            self.city()
        };
        let format = self.locale.parts("zone").get(2).copied();
        Some(format.unwrap_or("{0}").replace("{0}", &place))
    }
}
