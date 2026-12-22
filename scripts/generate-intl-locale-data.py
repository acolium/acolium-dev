#!/usr/bin/env python3
"""Generates crates/acro-ecma/src/intl/locale_data.rs: the CLDR data that locale identifiers need.

It holds the aliases of UTS 35 canonicalization, the likely subtags, and the calendar, hour cycle,
week and text direction preferences behind Intl.Locale. The data is under the Unicode License
(LICENSES/UNICODE_LICENSE_V3.txt).

The input is a directory with three npm packages of one CLDR version:
  for p in core bcp47 numbers-full; do
    npm pack cldr-$p@48.2.0; mkdir -p cldr/${p%-full}
    tar xzf cldr-$p-48.2.0.tgz -C cldr/${p%-full} --strip-components=1
  done
Run from the repository root:
  python3 scripts/generate-intl-locale-data.py cldr && cargo fmt -p acro-ecma
"""

import json
import re
import sys
from pathlib import Path

OUTPUT = Path("crates/acro-ecma/src/intl/locale_data.rs")
SOURCE = Path(sys.argv[1])
WEEKDAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
HOUR_CYCLES = {"h": "h12", "H": "h23", "K": "h11", "k": "h24"}
UVALUE = re.compile(r"[a-z0-9]{3,8}(-[a-z0-9]{3,8})*$")
REGION = re.compile(r"[A-Z]{2}$|[0-9]{3}$")


def load(path):
    return json.loads((SOURCE / path).read_text())


def supplemental(name):
    return load(f"core/supplemental/{name}.json")["supplemental"]


def split(tag):
    """(language, script, region) of a language identifier without variants."""
    language, script, region = tag.split("-")[0], "", ""
    for part in tag.split("-")[1:]:
        if len(part) == 4:
            script = part
        else:
            region = part
    return language, script, region


def literal(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def table(doc, name, rows):
    """A sorted static table of string tuples."""
    rows = sorted(rows)
    width = len(rows[0])
    row_type = "(" + ", ".join(["&str"] * width) + ")"
    lines = "".join("    (" + ", ".join(map(literal, row)) + "),\n" for row in rows)
    return f"/// {doc}\npub(super) static {name}: [{row_type}; {len(rows)}] = [\n{lines}];\n"


def language_aliases(aliases):
    simple, complex_rules = [], []
    for source, entry in aliases.items():
        target = entry["_replacement"]
        parts = source.split("-")
        if len(parts) == 1:
            simple.append((source, target))
        elif len(parts[0]) == 1 or len(parts) > 2 and parts[0] == "sgn":
            continue  # `i-ami` and `sgn-BE-FR` are not Unicode locale identifiers.
        elif REGION.match(parts[1]) and len(parts) == 2:
            complex_rules.append((parts[0], parts[1], "", target))
        elif all(len(part) >= 5 for part in parts[1:]):
            complex_rules.append((parts[0], "", "-".join(parts[1:]), target))
    # A rule with more subtags applies first, and one with a language before one without.
    complex_rules.sort(key=lambda rule: (-rule[2].count("-"), rule[0] == "und", rule))
    return simple, complex_rules


def key_aliases():
    """(key, alias, canonical) for the values of -u- keywords and -t- fields."""
    rows = set()
    for path in sorted((SOURCE / "bcp47/bcp47").glob("*.json")):
        for keys in json.loads(path.read_text())["keyword"].values():
            for key, values in keys.items():
                for value, entry in values.items():
                    if not isinstance(entry, dict):
                        continue
                    preferred = entry.get("_preferred")
                    if preferred:
                        rows.add((key, value, preferred))
                    for alias in (entry.get("_alias") or "").lower().split():
                        if UVALUE.match(alias) and alias != (preferred or value):
                            rows.add((key, alias, preferred or value))
    return rows


def main():
    aliases = supplemental("aliases")["metadata"]["alias"]
    simple, complex_rules = language_aliases(aliases["languageAlias"])
    territories = [
        (source, entry["_replacement"])
        for source, entry in aliases["territoryAlias"].items()
        if REGION.match(source)
    ]
    subdivisions = []
    for source, entry in aliases["subdivisionAlias"].items():
        target = entry["_replacement"].split()[0].lower()
        subdivisions.append((source, target + "zzzz" if len(target) == 2 else target))
    variants = [(source, entry["_replacement"]) for source, entry in aliases["variantAlias"].items()]
    scripts = [(source, entry["_replacement"]) for source, entry in aliases["scriptAlias"].items()]

    by_language, other = [], []
    for source, target in supplemental("likelySubtags")["likelySubtags"].items():
        source, target = split(source), split(target)
        assert len(source[0]) <= 3 and len(target[0]) <= 3 and all(target), source
        if source[1:] == ("", "") and source[0] != "und":
            assert source[0] == target[0]
            by_language.append(f"{source[0]:3}{target[1]}{target[2]:3}")
        else:
            other.append(f"{source[0]:3}{source[1]:4}{source[2]:3}{target[0]:3}{target[1]}{target[2]:3}")

    directions = {"YES": [], "NO": []}
    for script, entry in load("core/scriptMetadata.json")["scriptMetadata"].items():
        if entry["rtl"] in directions and script not in ("Zyyy", "Zinh", "Zzzz", "Brai"):
            directions[entry["rtl"]].append(script)

    calendars = load("bcp47/bcp47/calendar.json")["keyword"]["u"]["ca"]
    names = {
        entry["_alias"]: name
        for name, entry in calendars.items()
        if isinstance(entry, dict) and entry.get("_alias") and not entry.get("_preferred")
    }
    calendar_rows = [
        (region, " ".join(names.get(name, name) for name in preferred))
        for region, preferred in supplemental("calendarPreferenceData")["calendarPreferenceData"].items()
    ]
    hour_rows = []
    for place, entry in supplemental("timeData")["timeData"].items():
        cycles = [HOUR_CYCLES[entry["_preferred"][0]]]
        for symbol in entry["_allowed"].split():
            cycle = HOUR_CYCLES[symbol[0]]
            if cycle not in cycles:
                cycles.append(cycle)
        hour_rows.append((place.replace("_", "-"), " ".join(cycles)))

    week = supplemental("weekData")["weekData"]
    regions = {
        region
        for key in ("firstDay", "minDays", "weekendStart", "weekendEnd")
        for region in week[key]
        if REGION.match(region)
    }

    def week_value(key, region):
        return week[key].get(region, week[key]["001"])

    week_rows = []
    for region in sorted(regions):
        values = [
            1 + WEEKDAYS.index(week_value("firstDay", region)),
            1 + WEEKDAYS.index(week_value("weekendStart", region)),
            1 + WEEKDAYS.index(week_value("weekendEnd", region)),
            int(week_value("minDays", region)),
        ]
        week_rows.append((region, values))
    default = dict(week_rows)["001"]
    week_rows = [row for row in week_rows if row[0] == "001" or row[1] != default]

    systems = supplemental("numberingSystems")["numberingSystems"]
    digits = [(name, entry["_digits"]) for name, entry in systems.items() if entry["_type"] == "numeric"]
    named = load("numbers/main/en/currencies.json")["main"]["en"]["numbers"]["currencies"]
    codes = [code.upper() for code in load("bcp47/bcp47/currency.json")["keyword"]["u"]["cu"]]
    currencies = sorted(code for code in codes if code in named)

    version = load("core/package.json")["version"]
    out = [
        "//! CLDR data for locale identifiers, under the Unicode License (see\n"
        "//! LICENSES/UNICODE_LICENSE_V3.txt). Generated by scripts/generate-intl-locale-data.py from\n"
        f"//! CLDR {version}; do not edit by hand.\n",
        table("Language subtags and what replaces them.", "LANGUAGE_ALIASES", simple),
        "/// Aliases of a language with a region or with variants, in the order they apply:\n"
        "/// (language, region, variants, replacement).",
        f"pub(super) static LANGUAGE_RULES: [(&str, &str, &str, &str); {len(complex_rules)}] = [",
        *("    (" + ", ".join(map(literal, rule)) + ")," for rule in complex_rules),
        "];\n",
        table("Script subtags and what replaces them.", "SCRIPT_ALIASES", scripts),
        table("Region subtags and what replaces them, the default region first.", "REGION_ALIASES", territories),
        table("Variant subtags and what replaces them.", "VARIANT_ALIASES", variants),
        table("Subdivisions and what replaces them.", "SUBDIVISION_ALIASES", subdivisions),
        table("Values of extension keys and what replaces them: (key, value, replacement).", "VALUE_ALIASES", key_aliases()),
        "/// Likely subtags of a language alone, sorted: records of a language padded to three\n"
        "/// letters, its script, and its region padded to three.",
        f"pub(super) static LIKELY_BY_LANGUAGE: &str = {literal(''.join(sorted(by_language)))};\n",
        "/// The other likely subtags, sorted: records of a language, script and region to look up\n"
        "/// (each may be blank), and the language, script and region they maximize to.",
        f"pub(super) static LIKELY_OTHER: &str = {literal(''.join(sorted(other)))};\n",
        "/// The scripts written from right to left, sorted.",
        f"pub(super) static RTL_SCRIPTS: &str = {literal(' '.join(sorted(directions['YES'])))};\n",
        "/// The scripts known to be written from left to right, sorted.",
        f"pub(super) static LTR_SCRIPTS: &str = {literal(' '.join(sorted(directions['NO'])))};\n",
        table("The numbering systems with ten digits, and their digits.", "DIGITS", digits),
        "/// The currencies, sorted.",
        f"pub(super) static CURRENCIES: &str = {literal(' '.join(currencies))};\n",
        table("The calendars in common use in a region, in order of preference.", "CALENDARS_OF_REGION", calendar_rows),
        table("The hour cycles in common use in a region, or in a language in a region.", "HOUR_CYCLES_OF_REGION", hour_rows),
        "/// The first day of the week, the first and last days of the weekend (1 is Monday), and the\n"
        "/// fewest days of a year's first week. Regions like `001` are left out.",
        f"pub(super) static WEEK_OF_REGION: [(&str, [u8; 4]); {len(week_rows)}] = [",
        *(f"    ({literal(region)}, {values})," for region, values in week_rows),
        "];\n",
    ]
    OUTPUT.write_text("\n".join(out))
    print(f"CLDR {version}: {OUTPUT.stat().st_size} bytes")


main()
