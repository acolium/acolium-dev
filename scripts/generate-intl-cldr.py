#!/usr/bin/env python3
"""Generates the locale data of Intl from CLDR, under the Unicode License (see
LICENSES/UNICODE_LICENSE_V3.txt):

  crates/acro-ecma/src/intl/cldr/<language>.txt  the data of a language's locales
  crates/acro-ecma/src/intl/cldr/index.rs        the locales and where their data is
  crates/acro-ecma/src/intl/cldr/shared.rs       data that is the same for every locale

A data file has one section for each locale: a line `=<locale>` and then sorted `key<TAB>value`
lines. A locale holds only what differs from its parent. The parts of a value are separated by `|`.
A value that depends on a plural category is `<other>|one=<text>|few=<text>...`, with only the
categories whose text differs from `other`; `1=<text>` is for exactly one.

The input is a directory with the npm packages of one CLDR version:
  for p in core numbers-full units-full misc-full dates-full localenames-full; do
    npm pack cldr-$p@48.2.0; mkdir -p cldr/${p%-full}
    tar xzf cldr-$p-48.2.0.tgz -C cldr/${p%-full} --strip-components=1
  done
  npm pack cldr-bcp47@48.2.0; mkdir -p cldr/bcp47
  tar xzf cldr-bcp47-48.2.0.tgz -C cldr/bcp47 --strip-components=1
  mkdir -p cldr/calendars
  for c in buddhist chinese coptic dangi ethiopic hebrew indian islamic japanese persian roc; do
    npm pack cldr-cal-$c-full@48.2.0
    tar xzf cldr-cal-$c-full-48.2.0.tgz -C cldr/calendars --strip-components=1 package/main
  done
Run from the repository root:
  python3 -I scripts/generate-intl-cldr.py cldr && cargo fmt -p acro-ecma
"""

import datetime
import functools
import json
import re
import sys
from pathlib import Path

SOURCE = Path(sys.argv[1])
OUTPUT = Path("crates/acro-ecma/src/intl/cldr")
LANGUAGES = (
    "ar az bg bn ca cs da de el en es fa fi fr he hi hr hu id it ja ko lt ms nl no pl pt ro ru sk"
    " sl sr sv th tr uk vi zh gv"
).split()
# Scripts of locales that are left out: transliterations and minority uses.
SKIPPED_SCRIPTS = {"Dsrt", "Shaw", "Arab"}
PLURALS = ["zero", "one", "two", "few", "many"]
# The simple units of ECMA-402, with their CLDR categories, and the compound units that CLDR has
# names for.
UNITS = """
area-acre digital-bit digital-byte temperature-celsius length-centimeter duration-day angle-degree
temperature-fahrenheit volume-fluid-ounce length-foot volume-gallon digital-gigabit digital-gigabyte
mass-gram area-hectare duration-hour length-inch digital-kilobit digital-kilobyte mass-kilogram
length-kilometer volume-liter digital-megabit digital-megabyte length-meter duration-microsecond
length-mile length-mile-scandinavian volume-milliliter length-millimeter duration-millisecond
duration-minute duration-month duration-nanosecond mass-ounce concentr-percent digital-petabyte
mass-pound duration-second mass-stone digital-terabit digital-terabyte duration-week length-yard
duration-year speed-kilometer-per-hour speed-meter-per-second speed-mile-per-hour
consumption-mile-per-gallon consumption-liter-per-kilometer
""".split()

# The fields of Intl.DisplayNames with their CLDR names.
DATE_FIELDS = {
    "era": "era",
    "year": "year",
    "quarter": "quarter",
    "month": "month",
    "weekOfYear": "week",
    "weekday": "weekday",
    "day": "day",
    "dayPeriod": "dayperiod",
    "hour": "hour",
    "minute": "minute",
    "second": "second",
    "timeZoneName": "zone",
}


@functools.lru_cache(maxsize=None)
def load(path):
    return json.loads((SOURCE / path).read_text())


def supplemental(name):
    return load(f"core/supplemental/{name}.json")["supplemental"]


def main_data(package, locale, file):
    return load(f"{package}/main/{locale}/{file}.json")["main"][locale]


def fields(*parts):
    parts = ["" if part is None else part for part in parts]
    for part in parts:
        assert not any(mark in part for mark in "|\t\n"), parts
    return "|".join(parts)


def plural(entry, prefix):
    """The texts of an entry's plural categories, whose keys are `prefix` and a category."""
    other = entry[prefix + "other"]
    cases = [
        f"{category}={entry[prefix + category]}"
        for category in PLURALS
        if entry.get(prefix + category, other) != other
    ]
    return fields(other, *cases)


def unquote(pattern):
    """A number pattern without its quotes, which only ever quote dots and letters here."""
    return pattern.replace("''", "\0").replace("'", "").replace("\0", "'")


# ------------------------------------------------------------------------------- numbers


def number_systems(numbers):
    """The numbering systems a locale has symbols for: `latn` last."""
    found = [key.removeprefix("symbols-numberSystem-") for key in numbers if key.startswith("symbols-")]
    return sorted(found, key=lambda name: (name == "latn", name))


def number_data(locale):
    numbers = main_data("numbers", locale, "numbers")["numbers"]
    out = {"nu": fields(numbers["defaultNumberingSystem"], numbers["otherNumberingSystems"]["native"])}
    out["grouping"] = numbers["minimumGroupingDigits"]
    for system in number_systems(numbers):
        symbols = numbers[f"symbols-numberSystem-{system}"]
        out[f"symbols.{system}"] = fields(
            *(
                symbols.get(name)
                for name in (
                    "decimal group percentSign plusSign minusSign approximatelySign exponential infinity nan"
                    " timeSeparator currencyDecimal currencyGroup"
                ).split()
            )
        )
        currency = numbers[f"currencyFormats-numberSystem-{system}"]
        out[f"patterns.{system}"] = fields(
            unquote(numbers[f"decimalFormats-numberSystem-{system}"]["standard"]),
            unquote(numbers[f"percentFormats-numberSystem-{system}"]["standard"]),
            *(
                unquote(currency.get(f"{name}{suffix}", currency[name]))
                for name in ("standard", "accounting")
                for suffix in ("", "-alphaNextToNumber")
            ),
            numbers[f"miscPatterns-numberSystem-{system}"]["range"],
        )
        out[f"currency-name.{system}"] = plural(currency, "unitPattern-count-")
        decimal = numbers[f"decimalFormats-numberSystem-{system}"]
        for length, compact in (
            ("short", decimal["short"]["decimalFormat"]),
            ("long", decimal["long"]["decimalFormat"]),
            ("currency", currency.get("short", {}).get("standard", {})),
        ):
            for power in sorted({key.split("-")[0] for key in compact}):
                entry = {
                    key: unquote(value).split(";")[0]
                    for key, value in compact.items()
                    if key.startswith(power + "-count-")
                }
                value = plural(entry, f"{power}-count-")
                # French has a name for exactly 1000: `mille`.
                exact = entry.get(f"{power}-count-1")
                out[f"compact.{length}.{system}.{len(power) - 1:02}"] = (
                    value if exact is None else fields(value.split("|")[0], f"1={exact}", *value.split("|")[1:])
                )
    return out


def current_currencies():
    """The currencies that are legal tender somewhere now."""
    regions = supplemental("currencyData")["currencyData"]["region"]
    return {
        code
        for entries in regions.values()
        for entry in entries
        for code, use in entry.items()
        if "_to" not in use and use.get("_tender") != "false"
    }


def currency_data(locale):
    current = current_currencies()
    out = {}
    for code, entry in main_data("numbers", locale, "currencies")["numbers"]["currencies"].items():
        if locale.split("-")[0] != "en" and code not in current and code != "XXX":
            continue
        symbol = entry.get("symbol", code)
        narrow = entry.get("symbol-alt-narrow", symbol)
        name = entry.get("displayName", code)
        counts = {"other": entry.get("displayName-count-other", name)}
        for category in PLURALS:
            counts[category] = entry.get(f"displayName-count-{category}", counts["other"])
        value = [name, "" if symbol == code else symbol, "" if narrow == symbol else narrow]
        plurals = plural(counts, "")
        out[f"currency.{code}"] = fields(*value) if plurals == name else fields(*value) + "|" + plurals
    return out


def unit_data(locale):
    units = main_data("units", locale, "units")["units"]
    out = {}
    for width in ("short", "long", "narrow"):
        entries = units[width]
        out[f"unit.{width}.per"] = entries["per"]["compoundUnitPattern"]
        for unit in UNITS:
            entry = entries[unit]
            name = unit.split("-", 1)[1]
            value = fields(entry.get("displayName"), entry.get("perUnitPattern"))
            out[f"unit.{width}.{name}"] = value + "|" + plural(entry, "unitPattern-count-")
    return out


RELATIVE_UNITS = "second minute hour day week month quarter year".split()


def list_data(locale):
    out = {}
    patterns = main_data("misc", locale, "listPatterns")["listPatterns"]
    for name, source in (("conjunction", "standard"), ("disjunction", "or"), ("unit", "unit")):
        for style, suffix in (("long", ""), ("short", "-short"), ("narrow", "-narrow")):
            pattern = patterns[f"listPattern-type-{source}{suffix}"]
            out[f"list.{name}.{style}"] = fields(*(pattern[key] for key in ("2", "start", "middle", "end")))
    return out


def relative_data(locale):
    """`relative.<style>.<unit>.<direction>`, and `.auto` with `<number>=<text>` for names."""
    out = {}
    entries = main_data("dates", locale, "dateFields")["dates"]["fields"]
    for unit in RELATIVE_UNITS:
        for style, suffix in (("long", ""), ("short", "-short"), ("narrow", "-narrow")):
            entry = entries[unit + suffix]
            for direction in ("future", "past"):
                texts = entry[f"relativeTime-type-{direction}"]
                out[f"relative.{style}.{unit}.{direction}"] = plural(texts, "relativeTimePattern-count-")
            names = [
                f"{key.removeprefix('relative-type-')}={value}"
                for key, value in entry.items()
                if key.startswith("relative-type-")
            ]
            if names:
                out[f"relative.{style}.{unit}.auto"] = fields(*names)
    return out


def name_data(locale):
    """`name.<type>.<code>`, `name.short.<type>.<code>` where the short name differs,
    `name.pattern` and `name.<style>.field.<field>`."""
    out = {}
    sources = (("language", "languages"), ("script", "scripts"), ("region", "territories"), ("variant", "variants"))
    for kind, file in sources:
        if not (SOURCE / f"localenames/main/{locale}/{file}.json").exists():
            continue  # The locale names none of its variants.
        names = main_data("localenames", locale, file)["localeDisplayNames"][file]
        for code, name in names.items():
            code, _, form = code.partition("-alt-")
            if form in ("", "short") and "-menu-" not in code and code != "alt" and (form or name != code):
                out[f"name.{'short.' if form else ''}{kind}.{code}"] = name
    names = main_data("localenames", locale, "localeDisplayNames")["localeDisplayNames"]
    pattern = names["localeDisplayPattern"]
    out["name.pattern"] = fields(pattern["localePattern"], pattern["localeSeparator"])
    for code, name in names.get("types", {}).get("calendar", {}).items():
        code = {"gregorian": "gregory", "ethiopic-amete-alem": "ethioaa"}.get(code, code)
        if code != "core" and "-alt-" not in code:
            out[f"name.calendar.{code}"] = name
    entries = main_data("dates", locale, "dateFields")["dates"]["fields"]
    for field, source in DATE_FIELDS.items():
        for style, suffix in (("long", ""), ("short", "-short"), ("narrow", "-narrow")):
            out[f"name.{style}.field.{field}"] = entries[source + suffix]["displayName"]
    # These are read whole, so unlike `fields` they can contain `|`.
    assert not any(mark in name for name in out.values() for mark in "\t\n")
    return out


# --------------------------------------------------------------------------------- dates

# The calendars of Intl.DateTimeFormat with the one whose data a lookup tries next. Those not here
# (islamic-*, ethioaa, iso8601) use the data of others.
CALENDARS = {
    "gregorian": None,
    "generic": "gregorian",
    "buddhist": "generic",
    "chinese": "generic",
    "coptic": "generic",
    "dangi": "chinese",
    "ethiopic": "generic",
    "hebrew": "generic",
    "indian": "generic",
    "islamic": "generic",
    "japanese": "generic",
    "persian": "generic",
    "roc": "generic",
}
LENGTHS = ["full", "long", "medium", "short"]
WIDTHS = {"w": "wide", "a": "abbreviated", "n": "narrow"}
APPENDED = "Era Year Quarter Month Week Day-Of-Week Day Hour Minute Second Timezone".split()
# The first era of Japan with a date in this engine is Meiji; earlier dates have Gregorian eras.
FIRST_JAPANESE_ERA = 232


def styled(patterns):
    """The patterns of the four lengths; one with other digits is `<which digits>~<pattern>`."""
    texts = []
    for length in LENGTHS:
        value = patterns[length]
        assert "~" not in str(value), value
        texts.append(value if isinstance(value, str) else f"{value['_numbers']}~{value['_value']}")
    return fields(*texts)


def is_used(skeleton):
    """Whether the options of Intl.DateTimeFormat can lead to a skeleton."""
    return "-" not in skeleton and not set(skeleton) & set("QWwY") and skeleton != "intervalFormatFallback"


def calendar_data(locale, calendar):
    folder = "dates" if calendar in ("gregorian", "generic") else "calendars"
    data = main_data(folder, locale, f"ca-{calendar}")["dates"]["calendars"][calendar]
    formats = data["dateTimeFormats"]
    out = {
        "styles": styled(data["dateFormats"]),
        "times": styled(data["timeFormats"]),
        "join": fields(*(formats[length] for length in LENGTHS)),
        "join-at": fields(*(data["dateTimeFormats-atTime"]["standard"][length] for length in LENGTHS)),
        "append": fields(*(formats["appendItems"][item] for item in APPENDED)),
        "between": formats["intervalFormats"]["intervalFormatFallback"],
    }
    for skeleton, pattern in formats["availableFormats"].items():
        if is_used(skeleton):
            out[f"format.{skeleton}"] = fields(pattern)
    for skeleton, patterns in formats["intervalFormats"].items():
        if is_used(skeleton):
            texts = (f"{field}={pattern}" for field, pattern in patterns.items() if "-" not in field)
            out[f"range.{skeleton}"] = fields(*texts)
    for name, contexts in (("month", data["months"]), ("day", data["days"])):
        for context in ("format", "stand-alone"):
            for width, source in WIDTHS.items():
                out[f"{name}.{context[0]}{width}"] = fields(*contexts[context][source].values())
    for context in ("format", "stand-alone"):
        for width, source in WIDTHS.items():
            periods = data["dayPeriods"][context][source]
            texts = (f"{name}={text}" for name, text in periods.items() if "-alt-" not in name)
            out[f"period.{context[0]}{width}"] = fields(*texts)
    for width, source in (("w", "eraNames"), ("a", "eraAbbr"), ("n", "eraNarrow")):
        eras = {key: text for key, text in data.get("eras", {}).get(source, {}).items() if "-alt-" not in key}
        if calendar == "japanese":
            eras = {key: text for key, text in eras.items() if int(key) >= FIRST_JAPANESE_ERA}
        if eras:
            out[f"era.{width}"] = fields(*eras.values())
    if "cyclicNameSets" in data:
        years = data["cyclicNameSets"]["years"]["format"]
        for width, source in WIDTHS.items():
            out[f"cycle.{width}"] = fields(*years[source].values())
    if "monthPatterns" in data:
        out["leap.number"] = data["monthPatterns"]["numeric"]["all"]["leap"]
        for context in ("format", "stand-alone"):
            for width, source in WIDTHS.items():
                out[f"leap.{context[0]}{width}"] = data["monthPatterns"][context][source]["leap"]
    return out


def fallback_of(calendar, key):
    """Where a lookup goes on when a calendar has no value for `key`; date_text in dates.rs does
    the same."""
    kind, _, detail = key.partition(".")
    if kind in ("month", "day", "period") and detail[0] == "s":
        return calendar, f"{kind}.f{detail[1]}"
    if kind == "leap" and detail != "number":
        return calendar, "leap.number"
    if kind in ("era", "cycle") and detail != "a":
        return calendar, f"{kind}.a"
    return CALENDARS[calendar], key


def date_data(locale):
    """`date.<calendar>.<key>` with the keys of `calendar_data`, without what a lookup finds in the
    next calendar. `-` is for what only the next one has."""
    data = {}
    for calendar in CALENDARS:
        data[calendar] = calendar_data(locale, calendar)
        following = CALENDARS[calendar]
        while following:
            for key in data[following]:
                if key.startswith(("format.", "range.")):
                    data[calendar].setdefault(key, "-")
            following = CALENDARS[following]
    # A format for a date at a time is one of the Gregorian calendar and goes for all others, as do
    # those for times. The JSON data has other values for them where the locale says nothing.
    gregorian = data["gregorian"]
    for values in data.values():
        values["times"] = gregorian["times"]
        own = values if gregorian["join-at"] == gregorian["join"] else None
        values["join-at"] = own["join"] if own else gregorian["join-at"]
    out = {}
    for calendar, values in data.items():
        for key, value in values.items():
            following, other = fallback_of(calendar, key)
            while following and other not in data[following]:
                following, other = fallback_of(following, other)
            if not following or data[following][other] != value:
                out[f"date.{calendar}.{key}"] = value
    return out


# -------------------------------------------------------------------------------- time zones


@functools.lru_cache(maxsize=None)
def zone_names():
    """The IANA name of each zone that CLDR has by its own."""
    out = {}
    for zone in load("bcp47/bcp47/timezone.json")["keyword"]["u"]["tz"].values():
        if isinstance(zone, dict) and "_alias" in zone:
            name = zone["_alias"].split(" ")[0]
            out[name] = zone.get("_iana", name)
    out["Etc/UTC"] = "UTC"
    return out


def zones_in(table, path=()):
    """The leaves of nested tables by zone name."""
    for key, value in table.items():
        if isinstance(value, dict) and "_type" not in value and "exemplarCity" not in value and "long" not in value:
            yield from zones_in(value, (*path, key))
        elif isinstance(value, (dict, list)):
            yield "/".join((*path, key)), value


def zone_texts(entry):
    """The generic, standard and daylight names, long and then short."""
    texts = [
        entry.get(length, {}).get(kind) for length in ("long", "short") for kind in ("generic", "standard", "daylight")
    ]
    return ["" if text in (None, "\u2205\u2205\u2205") else text for text in texts]


def zone_data(locale):
    """`zone`, `zone.meta.<metazone>` and `zone.name.<zone>`; the last has the name of the city first
    if it is not in the name of the zone."""
    names = main_data("dates", locale, "timeZoneNames")["dates"]["timeZoneNames"]
    out = {
        "zone": fields(
            *(names[key] for key in ("gmtFormat", "hourFormat", "regionFormat", "fallbackFormat"))
        )
    }
    for metazone, entry in names.get("metazone", {}).items():
        texts = zone_texts(entry)
        if any(texts):
            out[f"zone.meta.{metazone}"] = fields(*texts)
    for zone, entry in zones_in(names["zone"]):
        name = zone_names().get(zone)
        if not name or zone == "Etc/Unknown":
            continue
        city = entry.get("exemplarCity", "")
        if city == name.rsplit("/", 1)[-1].replace("_", " "):
            city = ""
        texts = [city, *zone_texts(entry)]
        if any(texts):
            out[f"zone.name.{name}"] = fields(*texts)
    return out


CATEGORIES = [number_data, currency_data, unit_data, list_data, relative_data, name_data, date_data, zone_data]

# ------------------------------------------------------------------------------- locales


def available():
    found = set()
    for path in (SOURCE / "numbers/main").iterdir():
        parts = path.name.split("-")
        if parts[0] in (*LANGUAGES, "nb") and not SKIPPED_SCRIPTS & set(parts) and path.name != "hi-Latn":
            if not (parts[0] == "zh" and "Latn" in parts):
                found.add(path.name)
    return found


def parent_of(locale, parents, locales):
    if locale in parents:
        parent = parents[locale]
        return None if parent in ("und", "root") else parent
    while "-" in locale:
        locale = locale.rsplit("-", 1)[0]
        if locale in locales:
            return locale
    return None


def aliases(locales):
    """Locales without data of their own: the default content of others, and the regions of a
    language with a script, such as zh-TW."""
    out = {}
    for name in load("core/defaultContent.json")["defaultContent"]:
        parent = name.rsplit("-", 1)[0]
        if parent in locales and name not in locales:
            out[name] = parent
    for name in [*locales, *out]:
        parts = name.split("-")
        if len(parts) == 3:
            short = f"{parts[0]}-{parts[2]}"
            likely = supplemental("likelySubtags")["likelySubtags"].get(short)
            if short not in locales and (likely == name or (parts[0] == "zh" and parts[1] == "Hans" and not likely)):
                out[short] = name
    return out


def literal(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


# ------------------------------------------------------------------------------- shared data


def plural_rules(kind):
    """Languages with the same rules, and the rules: `one:<condition>|few:<condition>`."""
    groups = {}
    for language, rules in supplemental(kind)[f"plurals-type-{'cardinal' if kind == 'plurals' else 'ordinal'}"].items():
        if language.split("-")[0] not in (*LANGUAGES, "nb", "gv"):
            continue
        texts = []
        for key, rule in rules.items():
            condition = rule.split("@")[0].strip()
            if condition:
                texts.append(f"{key.removeprefix('pluralRule-count-')}:{condition}")
        groups.setdefault("|".join(texts), []).append(language)
    return sorted((" ".join(sorted(languages)), rules) for rules, languages in groups.items())


def plural_ranges():
    """The category of a range: per group of languages, `start end result` where the result is not the end."""
    groups = {}
    for language, ranges in supplemental("pluralRanges")["plurals"].items():
        if language not in (*LANGUAGES, "nb"):
            continue
        used = [
            key.removeprefix("pluralRule-count-")
            for key in supplemental("plurals")["plurals-type-cardinal"][language]
        ]
        texts = []
        for start in used:
            for end in used:
                result = ranges.get(f"pluralRange-start-{start}-end-{end}", "other")
                if result != end:
                    texts.append(f"{start} {end} {result}")
        groups.setdefault("|".join(texts), []).append(language)
    return sorted((" ".join(sorted(languages)), ranges) for ranges, languages in groups.items())


def shared():
    fractions = supplemental("currencyData")["currencyData"]["fractions"]
    digits = sorted(
        (code, int(entry["_digits"])) for code, entry in fractions.items() if code != "DEFAULT" and entry["_digits"] != "2"
    )
    out = []
    for doc, name, rows in (
        ("The cardinal plural rules of languages; the category `other` has none.", "CARDINALS", plural_rules("plurals")),
        ("The ordinal plural rules of languages.", "ORDINALS", plural_rules("ordinals")),
        (
            "The plural category of a range when it is not that of its end: `start end result`.",
            "PLURAL_RANGES",
            plural_ranges(),
        ),
    ):
        lines = "".join(f"    ({literal(one)}, {literal(two)}),\n" for one, two in rows)
        out.append(f"/// {doc}\npub(crate) static {name}: [(&str, &str); {len(rows)}] = [\n{lines}];\n")
    lines = "".join(f"    ({literal(code)}, {count}),\n" for code, count in digits)
    out.append(
        "/// The currencies whose minor unit is not a hundredth, and its number of digits.\n"
        f"pub(crate) static CURRENCY_DIGITS: [(&str, u8); {len(digits)}] = [\n{lines}];\n"
    )
    return out + shared_dates()


def day_periods():
    """`<period>=<first hour>` in order for the languages with the same rules."""
    names = {*LANGUAGES, *available()}
    groups = {}
    for language, rules in supplemental("dayPeriods")["dayPeriodRuleSet"].items():
        if language not in names:
            continue
        starts = []
        for period, rule in rules.items():
            if "_at" not in rule:
                starts.append((int(rule["_from"][:2]), int(rule["_before"][:2]), period))
        # The hours before the first period belong to the one that spans midnight.
        hours = {}
        for start, end, period in starts:
            for hour in range(start, end if end > start else end + 24):
                hours[hour % 24] = period
        text = [f"{hours[hour]}={hour}" for hour in range(24) if hour == 0 or hours[hour] != hours[hour - 1]]
        exact = [period for period, rule in rules.items() if "_at" in rule]
        groups.setdefault("|".join(sorted(exact) + text), []).append(language)
    return sorted((" ".join(sorted(languages)), rules) for rules, languages in groups.items())


def shared_dates():
    used = {"format": set(), "range": set()}
    for locale in available():
        for key in date_data(locale):
            _, _, kind, *skeleton = key.split(".")
            if kind in used:
                used[kind].add(skeleton[0])
    out = []
    for doc, name, kind in (
        ("The skeletons that locales have patterns for.", "SKELETONS", "format"),
        ("The skeletons that locales have patterns of ranges for.", "RANGE_SKELETONS", "range"),
    ):
        rows = "".join(f"    {literal(skeleton)},\n" for skeleton in sorted(used[kind]))
        out.append(f"/// {doc}\npub(crate) static {name}: [&str; {len(used[kind])}] = [\n{rows}];\n")
    periods = day_periods()
    rows = "".join(f"    ({literal(one)}, {literal(two)}),\n" for one, two in periods)
    out.append(
        "/// The periods of the day of languages: those of an exact time, and `<period>=<first hour>`.\n"
        f"pub(crate) static DAY_PERIODS: [(&str, &str); {len(periods)}] = [\n{rows}];\n"
    )
    zones = supplemental("metaZones")["metaZones"]
    # `<metazone>` alone is for all times; `<minutes>=<metazone>` is for those before.
    epoch = datetime.datetime(1970, 1, 1)
    rows = []
    for zone, spans in zones_in(zones["metazoneInfo"]["timezone"]):
        texts = []
        reached = None
        for span in (span["usesMetazone"] for span in spans):
            begin, end = (
                int((datetime.datetime.strptime(span[key], "%Y-%m-%d %H:%M") - epoch).total_seconds()) // 60
                if key in span
                else None
                for key in ("_from", "_to")
            )
            if begin != reached and begin is not None:
                texts.append(f"{begin}=")
            texts.append(f"{end}={span['_mzone']}" if end is not None else span["_mzone"])
            reached = end
        if zone in zone_names():
            rows.append((zone_names()[zone], "|".join(texts)))
    rows.sort()
    lines = "".join(f"    ({literal(one)}, {literal(two)}),\n" for one, two in rows)
    out.append(
        "/// The metazones of zones: `<end>=<metazone>` in order with the end in minutes since 1970,\n"
        "/// and the last one without an end.\n"
        f"pub(crate) static METAZONES: [(&str, &str); {len(rows)}] = [\n{lines}];\n"
    )
    rows = {}
    for zone in (entry["mapZone"] for entry in zones["metazones"]):
        if zone["_type"] in zone_names():
            name = zone_names()[zone["_type"]]
            rows.setdefault(zone["_other"], []).append(f"{zone['_territory']}={name}")
    lines = "".join(f"    ({literal(one)}, {literal('|'.join(sorted(rows[one])))}),\n" for one in sorted(rows))
    out.append(
        "/// The zone that a metazone stands for in each region.\n"
        f"pub(crate) static METAZONE_ZONES: [(&str, &str); {len(rows)}] = [\n{lines}];\n"
    )
    primary = supplemental("primaryZones")["primaryZones"]
    lines = "".join(f"    {literal(zone_names()[primary[region]])},\n" for region in sorted(primary))
    out.append(
        "/// The zones that stand for a region with several ones.\n"
        f"pub(crate) static PRIMARY_ZONES: [&str; {len(primary)}] = [\n{lines}];\n"
    )
    return out


def main():
    version = load("core/package.json")["version"]
    parents = supplemental("parentLocales")["parentLocales"]["parentLocale"]
    locales = available()
    alias = aliases(locales)
    OUTPUT.mkdir(exist_ok=True)
    for old in OUTPUT.glob("*.txt"):
        old.unlink()
    data = {locale: {} for locale in locales}
    for locale in locales:
        for category in CATEGORIES:
            data[locale] |= category(locale)
    parent = {locale: parent_of(locale, parents, locales) for locale in locales}
    names = sorted([*locales, *alias])
    index_of = {name: index for index, name in enumerate(names)}
    texts, place = {}, {}
    for locale in names:
        if locale in alias:
            continue
        inherited = data[parent[locale]] if parent[locale] else {}
        missing = inherited.keys() - data[locale].keys()
        own = {key: value for key, value in data[locale].items() if inherited.get(key) != value}
        own |= {key: "" for key in missing}
        language = locale.split("-")[0]
        text = texts.setdefault(language, [])
        text.append(f"={locale}\n".encode())
        begin = sum(map(len, text))
        text.append("".join(f"{key}\t{own[key]}\n" for key in sorted(own)).encode())
        place[locale] = (language, begin, begin + len(text[-1]))
    for language, text in texts.items():
        (OUTPUT / f"{language}.txt").write_bytes(b"".join(text))
    languages = sorted(texts)
    header = (
        "//! Locale data from CLDR, under the Unicode License (see LICENSES/UNICODE_LICENSE_V3.txt).\n"
        f"//! Generated by scripts/generate-intl-cldr.py from CLDR {version}; do not edit by hand.\n\n"
    )
    out = [
        header + "use super::Entry;\n",
        "/// The data files, one for each language.",
        f"pub(super) static FILES: [&str; {len(languages)}] = [",
        *(f'    include_str!("{language}.txt"),' for language in languages),
        "];\n",
        "/// The available locales, sorted: the name, the index of the parent or `u16::MAX`, the index\n"
        "/// of the data file, and the range of the data in it.",
        f"pub(super) static LOCALES: [Entry; {len(names)}] = [",
    ]
    for name in names:
        up = alias.get(name) or parent.get(name)
        file, begin, end = place.get(name, ("", 0, 0))
        out.append(
            f"    Entry({literal(name)}, {index_of[up] if up else 'u16::MAX'}, "
            f"{languages.index(file) if file else 0}, {begin}, {end}),"
        )
    out.append("];\n")
    (OUTPUT / "index.rs").write_text("\n".join(out))
    (OUTPUT / "shared.rs").write_text(header + "\n".join(shared()))
    total = sum((OUTPUT / f"{language}.txt").stat().st_size for language in languages)
    print(f"CLDR {version}: {len(names)} locales, {total} bytes of data")


main()
