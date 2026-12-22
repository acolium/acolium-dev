#!/usr/bin/env python3
"""Generates crates/acro-ecma/src/temporal/time_zone_data.rs from the IANA time zone database.

The database is in the public domain. Input is a compiled zoneinfo directory that holds
tzdata.zi, by default /usr/share/zoneinfo. It should be built with the links that ECMA-402 asks
for (PACKRATDATA=backzone PACKRATLIST=zone.tab, as Debian and Ubuntu do), so that a link never
joins zones of two countries.

Only transitions that change the UTC offset or start or end daylight saving time are kept, and those
that a zone's recurring rule reproduces are dropped. The result is checked against the input at every original transition.

Run from the repository root:
  python3 scripts/generate-time-zones.py [ZONEINFO_DIR] && cargo fmt -p acro-ecma
"""

import re
import struct
import sys
from datetime import date
from pathlib import Path

# Names that the database made links in 2024b, which builds with backzone data undo.
LEGACY_LINKS = {
    "CET": "Europe/Brussels",
    "CST6CDT": "America/Chicago",
    "EET": "Europe/Athens",
    "EST": "America/Panama",
    "EST5EDT": "America/New_York",
    "HST": "Pacific/Honolulu",
    "MET": "Europe/Brussels",
    "MST": "America/Phoenix",
    "MST7MDT": "America/Denver",
    "PST8PDT": "America/Los_Angeles",
    "WET": "Europe/Lisbon",
}
OUTPUT = Path("crates/acro-ecma/src/temporal/time_zone_data.rs")
SOURCE = Path(sys.argv[1] if len(sys.argv) > 1 else "/usr/share/zoneinfo")
EPOCH = date(1970, 1, 1).toordinal()
# The compiled files spell recurring rules out up to here.
LAST_YEAR = 2037


def read_zone(name):
    """The first offset, the (time, offset, is daylight) transitions and the rule string of a TZif
    file. Where the database has a standard time in summer and a negative daylight saving time in
    winter, as in Ireland, the one in summer counts as daylight saving time here, as in CLDR."""
    data = (SOURCE / name).read_bytes()

    def header(at):
        magic, *counts = struct.unpack(">4s16x6l", data[at : at + 44])
        assert magic == b"TZif"
        return counts

    isut, isstd, leap, times, types, chars = header(0)
    at = 44 + times * 5 + types * 6 + chars + leap * 8 + isstd + isut
    isut, isstd, leap, times, types, chars = header(at)
    at += 44
    moments = struct.unpack(f">{times}q", data[at : at + 8 * times])
    at += 8 * times
    indexes = data[at : at + times]
    at += times
    records = [struct.unpack(">lBB", data[at + 6 * i : at + 6 * i + 6]) for i in range(types)]
    offsets = [record[0] for record in records]
    at += 6 * types + chars + leap * 12 + isstd + isut
    rule = data[at:].decode().strip("\n")
    transitions, current, was_negative, was_daylight = [], (offsets[0], False), False, False
    for number, (moment, index) in enumerate(zip(moments, indexes)):
        offset, is_daylight = offsets[index], bool(records[index][1])
        is_negative = is_daylight and offset < current[0] and not was_daylight
        was_daylight = is_daylight
        if was_negative and not is_daylight:
            # Summer, unless standard time stays from now on.
            following = [*moments, float("inf")][number + 1]
            is_daylight = following - moment < 366 * 86_400 or "," in rule
        elif is_negative:
            is_daylight = False
        was_negative = is_negative
        if (offset, is_daylight) != current:
            current = offset, is_daylight
            transitions.append((moment, *current))
    return offsets[0], transitions, rule


NAME = r"(?:<[^>]+>|[A-Za-z]+)"
CLOCK = r"[+-]?\d+(?::\d+){0,2}"
RULE = re.compile(rf"{NAME}({CLOCK})(?:{NAME}({CLOCK})?,(.+),(.+))?$")


def seconds(text):
    sign = -1 if text[0] == "-" else 1
    parts = [int(part) for part in text.lstrip("+-").split(":")]
    return sign * sum(part * unit for part, unit in zip(parts, (3600, 60, 1)))


def parse_change(text):
    day, _, clock = text.partition("/")
    month, week, weekday = map(int, day[1:].split("."))
    return month, week, weekday, seconds(clock or "2")


def parse_rule(text):
    """(standard, daylight, start, end), or the one offset of a zone without a rule."""
    standard, daylight, start, end = RULE.match(text).groups()
    standard = -seconds(standard)
    if start is None:
        return standard
    daylight = -seconds(daylight) if daylight else standard + 3600
    return standard, daylight, parse_change(start), parse_change(end)


def change_time(year, change, offset):
    month, week, weekday, clock = change
    first = date(year, month, 1).toordinal()
    day = first + (weekday - first % 7) % 7 + 7 * (week - 1)
    after = date(year + month // 12, month % 12 + 1, 1).toordinal()
    if day >= after:
        day -= 7
    return (day - EPOCH) * 86_400 + clock - offset


def rule_transitions(rule, first_year, last_year):
    standard, daylight, start, end = rule
    changes = []
    for year in range(first_year, last_year + 1):
        changes.append((change_time(year, start, standard), daylight, daylight > standard))
        changes.append((change_time(year, end, daylight), standard, daylight < standard))
    return sorted(changes)


def prune(first, transitions, rule):
    """Drops the transitions that the rule reproduces."""
    if isinstance(rule, int):
        assert (transitions[-1][1] if transitions else first) == rule
        return transitions
    recurring = rule_transitions(rule, 1900, LAST_YEAR)
    kept = len(transitions)
    while kept and recurring and transitions[kept - 1] == recurring[-1]:
        recurring.pop()
        kept -= 1
    # The transition that enters the rule's pattern stays, so the rule takes over after it.
    return transitions[: kept + 1]


def offset_at(moment, first, transitions, rule):
    if transitions and moment >= transitions[-1][0] and not isinstance(rule, int):
        year = date.fromordinal(moment // 86_400 + EPOCH).year
        return [offset for time, offset, _ in rule_transitions(rule, year - 1, year + 1) if time <= moment][-1]
    return next((offset for time, offset, _ in reversed(transitions) if time <= moment), first)


def main():
    lines = (SOURCE / "tzdata.zi").read_text().splitlines()
    version = lines[0].split()[-1]
    zones = sorted(line.split()[1] for line in lines if line.startswith("Z "))
    links = {line.split()[2]: line.split()[1] for line in lines if line.startswith("L ")}
    zones.remove("Factory")
    links |= LEGACY_LINKS
    zones = [zone for zone in zones if zone not in LEGACY_LINKS]
    for zone in ("Etc/GMT", "Etc/UTC"):
        zones.remove(zone)
        links[zone] = "UTC"
    del links["UTC"]
    zones = sorted([*zones, "UTC"], key=str.lower)

    def target(name):
        while name in links:
            name = links[name]
        return name

    names = sorted([*zones, *links], key=str.lower)
    index_of = {name: index for index, name in enumerate(names)}
    zone_index = {name: index for index, name in enumerate(zones)}
    rules, transitions_out, zones_out = [], [], []
    for zone in zones:
        first, original, rule_text = read_zone(zone)
        rule = parse_rule(rule_text)
        transitions = prune(first, original, rule)
        for moment, _, _ in original:
            for at in (moment - 1, moment):
                expected = next((o for t, o, _ in reversed(original) if t <= at), first)
                assert offset_at(at, first, transitions, rule) == expected, (zone, at)
        rule_index = 255
        if not isinstance(rule, int):
            if rule not in rules:
                rules.append(rule)
            rule_index = rules.index(rule)
        begin = len(transitions_out)
        transitions_out += transitions
        zones_out.append((index_of[zone], first, begin, len(transitions_out), rule_index))
    regions = []
    for line in (SOURCE / "zone.tab").read_text().splitlines():
        if not line.startswith("#"):
            region, _, name = line.split("\t")[:3]
            regions.append((region, index_of[name]))
    out = [
        "//! The time zones of the IANA time zone database, which is in the public domain. Generated\n"
        f"//! by scripts/generate-time-zones.py from version {version}; do not edit by hand.\n",
        "use super::time_zone::{Change, Rule, ZoneData};\n",
        "/// The version of the database.\n#[cfg(test)]\n"
        f'pub(super) const VERSION: &str = "{version}";\n',
        "/// Every time zone name in ASCII case-insensitive order, with the index in [`ZONES`] of the\n"
        "/// zone it names.",
        f"pub(super) static NAMES: [(&str, u16); {len(names)}] = [",
        *(f'    ("{name}", {zone_index[target(name)]}),' for name in names),
        "];\n",
        "/// The zones: the index in [`NAMES`] of the primary name, the offset before the first\n"
        "/// transition, the range in [`TRANSITIONS`], and the index in [`RULES`] or 255.",
        f"pub(super) static ZONES: [ZoneData; {len(zones_out)}] = [",
        *(f"    ZoneData({name}, {first}, {begin}, {end}, {rule})," for name, first, begin, end, rule in zones_out),
        "];\n",
        "/// The zones of each region: an ISO 3166 code and an index in [`NAMES`], sorted.",
        f"pub(super) static ZONES_OF_REGION: [(&str, u16); {len(regions)}] = [",
        *(f'    ("{region}", {index}),' for region, index in sorted(regions)),
        "];\n",
        "/// The recurring rules that zones follow after their last transition.",
        f"pub(super) static RULES: [Rule; {len(rules)}] = [",
    ]
    for standard, daylight, start, end in rules:
        change = "Change {{ month: {}, week: {}, weekday: {}, clock: {} }}"
        out.append(
            f"    Rule {{ standard: {standard}, daylight: {daylight}, "
            f"start: {change.format(*start)}, end: {change.format(*end)} }},"
        )
    out += [
        "];\n",
        "/// Transitions: the epoch second above 20 bits, of which the first is whether it starts\n"
        "/// daylight saving time and the others hold the new offset plus 2^18 seconds.",
        f"pub(super) static TRANSITIONS: [i64; {len(transitions_out)}] = [",
        *(f"    {moment << 20 | daylight << 19 | offset + (1 << 18)}," for moment, offset, daylight in transitions_out),
        "];\n",
    ]
    OUTPUT.write_text("\n".join(out))
    print(f"{version}: {len(names)} names, {len(zones)} zones, {len(transitions_out)} transitions")


main()
