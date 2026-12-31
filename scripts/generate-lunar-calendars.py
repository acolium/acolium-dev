#!/usr/bin/env python3
"""Generates crates/acro-ecma/src/temporal/lunar_calendar_data.rs: the years of the calendars
whose months follow the observed moon.

Chinese and Korean (dangi) years are computed here from the astronomical rule (GB/T 33661-2017):

- a month starts on the day of a new moon, in the calendar's own time zone;
- the winter solstice falls in month 11;
- when 13 months separate two months 11, the first one without a major solar term is a leap month.

New moons and solar longitudes come from the PyEphem package (`pip install ephem`), which is used
only by this script. Its times are good to a few seconds; the generator reports every new moon
within half a minute of midnight, where that could matter.

Umm al-Qura years are a published table, not a rule, for most of the range. They are read from
this Node.js build's Unicode (ICU) data, which is subject to Unicode License V3.0; see
LICENSES/UNICODE_LICENSE_V3.txt.

Run from the repository root:
  python3 scripts/generate-lunar-calendars.py && cargo fmt -p acro-ecma
"""

import math
import subprocess
import sys
from bisect import bisect_right
from datetime import date
from pathlib import Path

import ephem

OUTPUT = Path("crates/acro-ecma/src/temporal/lunar_calendar_data.rs")
FIRST, LAST = 1900, 2100
UMALQURA_FIRST, UMALQURA_LAST = 1300, 1500
UNIX_EPOCH = date(1970, 1, 1).toordinal()
EPHEM_EPOCH = float(ephem.Date("1970/1/1"))


def day(year, month, day_of_month):
    return date(year, month, day_of_month).toordinal() - UNIX_EPOCH


# Offsets from UTC in days, with the day each one ends.
BEIJING_MEAN_TIME = (7 + 45 / 60 + 40 / 3600) / 24
ZONES = {
    "CHINESE": [(day(1929, 1, 1), BEIJING_MEAN_TIME), (math.inf, 8 / 24)],
    "DANGI": [
        (day(1908, 4, 1), BEIJING_MEAN_TIME),
        (day(1912, 1, 1), 8.5 / 24),
        (day(1954, 3, 21), 9 / 24),
        (day(1961, 8, 10), 8.5 / 24),
        (math.inf, 9 / 24),
    ],
}


def new_moons(start, end):
    times, moment = [], ephem.Date(start)
    while moment < ephem.Date(end):
        moment = ephem.next_new_moon(moment)
        times.append(float(moment) - EPHEM_EPOCH)
        moment = ephem.Date(moment + 20)
    return times


def solar_longitude(time):
    moment = ephem.Date(time + EPHEM_EPOCH)
    sun = ephem.Sun(moment, epoch=moment)
    apparent = ephem.Equatorial(sun.g_ra, sun.g_dec, epoch=moment)
    return math.degrees(ephem.Ecliptic(apparent).lon)


def major_terms(start, end):
    """The times the sun's longitude is a multiple of 30 degrees, with that multiple."""
    time = float(ephem.Date(start)) - EPHEM_EPOCH
    last = float(ephem.Date(end)) - EPHEM_EPOCH
    index = math.ceil(solar_longitude(time) / 30) % 12
    terms = []
    while time < last:
        for _ in range(60):
            error = (solar_longitude(time) - 30 * index + 180) % 360 - 180
            if abs(error) < 1e-7:
                break
            time -= error * 365.2422 / 360
        terms.append((time, index))
        time += 28
        index = (index + 1) % 12
    return terms


def lunisolar_years(name, moons, terms):
    """Per year: the epoch day of its first day, its month lengths and its leap month."""

    def local_day(time):
        offset = next(offset for end, offset in ZONES[name] if time < end)
        return time + offset

    for moon in moons:
        local = local_day(moon)
        seconds = (local - round(local)) * 86_400
        if day(FIRST, 1, 1) <= local < day(LAST + 1, 2, 1) and abs(seconds) < 30:
            when = date.fromordinal(math.floor(local) + UNIX_EPOCH)
            print(f"{name}: the new moon of {when} is {seconds:.0f} s from midnight", file=sys.stderr)
    starts = [math.floor(local_day(moon)) for moon in moons]
    term_days = [(math.floor(local_day(time)), index) for time, index in terms]
    days = sorted(day_number for day_number, _ in term_days)
    solstices = [day_number for day_number, index in term_days if index == 9]
    elevenths = [bisect_right(starts, solstice) - 1 for solstice in solstices]
    months = {}
    for solstice, first, last in zip(solstices, elevenths, elevenths[1:]):
        year = date.fromordinal(solstice + UNIX_EPOCH).year
        number, leap_pending = 11, last - first == 13
        for index in range(first, last):
            begin, end = starts[index], starts[index + 1]
            is_leap = False
            if index > first:
                has_term = bisect_right(days, end - 1) > bisect_right(days, begin - 1)
                if leap_pending and not has_term:
                    is_leap, leap_pending = True, False
                else:
                    number = number % 12 + 1
            months.setdefault(year + (number < 11), []).append((begin, end - begin, is_leap))
    return months


def pack_lunisolar(year, months):
    start = months[0][0] - day(year, 1, 1)
    leap = next((index + 1 for index, month in enumerate(months) if month[2]), 0)
    long_months = sum(1 << index for index, month in enumerate(months) if month[1] == 30)
    assert len(months) == (13 if leap else 12) and 0 < start < 64
    assert all(length in (29, 30) for _, length, _ in months)
    return long_months | leap << 13 | start << 17


UMALQURA_SCRIPT = """
const format = new Intl.DateTimeFormat('en-u-ca-islamic-umalqura',
  { timeZone: 'UTC', year: 'numeric', month: 'numeric', day: 'numeric' });
for (let day = -33000; day < 40000; day++) {
  const parts = {};
  for (const { type, value } of format.formatToParts(day * 864e5)) parts[type] = value;
  if (parts.day === '1') console.log(parts.year, parts.month, day);
}
"""


def umalqura_years():
    result = subprocess.run(["node", "-e", UMALQURA_SCRIPT], capture_output=True, text=True, check=True)
    starts = {}
    for line in result.stdout.splitlines():
        year, month, first = map(int, line.split())
        starts[year * 12 + month - 1] = first
    packed = []
    for year in range(UMALQURA_FIRST, UMALQURA_LAST + 1):
        firsts = [starts[year * 12 + month] for month in range(13)]
        lengths = [after - first for first, after in zip(firsts, firsts[1:])]
        assert all(length in (29, 30) for length in lengths)
        civil = 227_015 - 719_163 + 354 * (year - 1) + (11 * year + 3) // 30
        shift = firsts[0] - civil + 8
        assert 0 <= shift < 16
        packed.append(sum(1 << index for index, length in enumerate(lengths) if length == 30) | shift << 12)
    after = UMALQURA_LAST + 1
    assert starts[after * 12] == 227_015 - 719_163 + 354 * (after - 1) + (11 * after + 3) // 30
    return packed


def table(name, doc, kind, values, digits):
    lines = [f"/// {line}" for line in doc]
    lines.append(f"pub(super) static {name}: [{kind}; {len(values)}] = [")
    lines += [f"    0x{value:0{digits}X}," for value in values]
    return "\n".join([*lines, "];", ""])


def main():
    moons = new_moons(f"{FIRST - 2}/1/1", f"{LAST + 3}/1/1")
    terms = major_terms(f"{FIRST - 2}/1/5", f"{LAST + 3}/1/1")
    parts = [
        "//! The years of the calendars whose months follow the observed moon. Generated by\n"
        "//! scripts/generate-lunar-calendars.py; do not edit by hand.\n"
        "//!\n"
        "//! The Umm al-Qura table is Unicode data, subject to Unicode License V3.0; see\n"
        "//! LICENSES/UNICODE_LICENSE_V3.txt.\n",
        "/// The first year of [`CHINESE`] and [`DANGI`].\n"
        f"pub(super) const LUNISOLAR_FIRST: i64 = {FIRST};\n",
    ]
    for name, title in (("CHINESE", "Chinese"), ("DANGI", "Korean")):
        months = lunisolar_years(name, moons, terms)
        values = [pack_lunisolar(year, months[year]) for year in range(FIRST, LAST + 1)]
        doc = [
            f"{title} years. Bits 0 to 12 are set for the months of 30 days, bits 13 to 16 are the",
            "ordinal of the leap month or 0, and the bits above are the days from January 1 to the",
            "first day of the year.",
        ]
        parts.append(table(name, doc, "u32", values, 6))
    doc = [
        "Umm al-Qura years. Bits 0 to 11 are set for the months of 30 days, and the bits above are",
        "8 more than the days from the first day of the same islamic-civil year.",
    ]
    parts.append(
        "/// The first year of [`UMALQURA`].\n"
        f"pub(super) const UMALQURA_FIRST: i64 = {UMALQURA_FIRST};\n"
    )
    parts.append(table("UMALQURA", doc, "u16", umalqura_years(), 4))
    OUTPUT.write_text("\n".join(parts))


main()
