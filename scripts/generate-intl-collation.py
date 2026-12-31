#!/usr/bin/env python3
"""Generates the collation data of Intl from ICU, which has the root order and the tailorings of
CLDR, under the Unicode License (see LICENSES/UNICODE_LICENSE_V3.txt):

  crates/acro-ecma/src/intl/collation/root.bin   what each character sorts as in the root order
  crates/acro-ecma/src/intl/collation/han.txt    the unified ideographs by radical and stroke
  crates/acro-ecma/src/intl/collation/rules.txt  the tailorings, in the syntax of UTS 35 part 5
  crates/acro-ecma/src/intl/collation/root.rs    named weights and the first primary of scripts

The input is the source package of ICU 78.3, which has CLDR 48:
  curl -O http://archive.ubuntu.com/ubuntu/pool/main/i/icu/icu_78.3.orig.tar.gz
  mkdir icu && tar xzf icu_78.3.orig.tar.gz -C icu
Run from the repository root:
  python3 -I scripts/generate-intl-collation.py icu/icu && cargo fmt -p acro-ecma

Weights are ranks: 1 is below every weight in use at its level and 2 is the lowest in use. The
integers of root.bin are little-endian base 128. It has the runs of single characters: the distance
from the end of the last run, the length, and the number of collation elements for each character, or
0 for a run whose primaries go up by one with common other weights, which has only the first
primary; 63 is for no elements. Then it has the number of contractions, and for each the lengths of
its prefix and suffix, the code points of prefix, first character and suffix, and the elements after
their number. In an element the primary is the zigzag difference from the last one, and the tertiary
has the case in bits 6 and 7.
"""

import re
import struct
import sys
from pathlib import Path

SOURCE = Path(sys.argv[1]) / "source/data"
OUTPUT = Path("crates/acro-ecma/src/intl/collation")
LOCALES = re.findall(r'Entry\(\s*"([^"]+)"', Path("crates/acro-ecma/src/intl/cldr/index.rs").read_text())
TYPES = {"phonebook": "phonebk", "traditional": "trad", "dictionary": "dict"}
SCRIPTS = {
    "LATIN": "Latn", "GREEK": "Grek", "CYRILLIC": "Cyrl", "HEBREW": "Hebr", "ARABIC": "Arab",
    "DEVANAGARI": "Deva", "BENGALI": "Beng", "GURMUKHI": "Guru", "GUJARATI": "Gujr",
    "ORIYA": "Orya", "TAMIL": "Taml", "TELUGU": "Telu", "KANNADA": "Knda", "MALAYALAM": "Mlym",
    "SINHALA": "Sinh", "THAI": "Thai", "HANGUL": "Hang", "HIRAGANA": "Kana", "KATAKANA": "Kana",
    "BOPOMOFO": "Bopo", "HAN": "Hani",
}  # fmt: skip
# The number of elements in a run of characters that have none.
IGNORABLE = 63


# ---------------------------------------------------------------------------- the root order


def code_points(text):
    return tuple(int(point, 16) for point in text.split())


def read_root(text):
    """The elements of each (prefix, characters), and the comment of each script's first primary."""
    mappings, firsts = {}, {}
    for line in text.splitlines():
        match = re.match(r"(?:([0-9A-F ]+)\|)?([0-9A-F ]+);\s*((?:\[[^\]]*\])+)(?:\s*#\s*(.*))?", line)
        if not match:
            continue
        prefix, characters = code_points(match[1] or ""), code_points(match[2])
        if characters[0] == 0xFDD0 or characters == (0xFDD1, 0xFDD0):
            continue
        elements = [
            [part.strip() for part in element.split(",")]
            for element in re.findall(r"\[([^\]]*)\]", match[3])
        ]
        mappings[prefix, characters] = elements
        if characters[0] == 0xFDD1 and "first primary" in (match[4] or ""):
            firsts[match[4].split()[0]] = elements[0][0]
    return mappings, firsts


def han_order(text):
    """The unified ideographs of the radical lines, and those lines without the radicals."""
    lines = [line.split(":", 1)[1].rstrip("]") for line in re.findall(r"^\[radical \d[^\n]*", text, re.M)]
    order = []
    joined = "".join(lines)
    for match in re.finditer(r"(.)(?:-(.))?", joined):
        order.extend(range(ord(match[1]), ord(match[2] or match[1]) + 1))
    return order, joined


def varint(out, value):
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)


# --------------------------------------------------------------------- the compiled resources


def read_collations():
    """The `collations` table of each resource bundle in `coll/` of ICU's data archive."""
    archive = (SOURCE / "in/icudt78l.dat").read_bytes()
    base = struct.unpack_from("<H", archive)[0]
    count = struct.unpack_from("<I", archive, base)[0]
    items = [struct.unpack_from("<II", archive, base + 4 + 8 * index) for index in range(count)]
    out = {}
    for index, (name, start) in enumerate(items):
        name = archive[base + name : archive.index(b"\0", base + name)].decode()
        if "/coll/" in name and name.endswith(".res"):
            end = items[index + 1][1] + base if index + 1 < count else len(archive)
            bundle = read_bundle(archive[base + start : end])
            out[name.split("/")[-1].removesuffix(".res").replace("_", "-")] = bundle
    return out


def read_bundle(data):
    """A resource bundle of format version 3: tables as dictionaries, strings as strings."""
    root = data[struct.unpack_from("<H", data)[0] :]
    word = lambda offset: struct.unpack_from("<I", root, offset)[0]
    half = lambda offset: struct.unpack_from("<H", root, offset)[0]
    pool_limit = word(4) >> 8
    keys_end = 4 * word(8)

    def key(offset):
        return root[offset : root.index(b"\0", offset)].decode() if offset < keys_end else f"?{offset}"

    def string(offset):
        start = keys_end + 2 * (offset - pool_limit)
        if offset < pool_limit:
            return None
        first = half(start)
        if not 0xDC00 <= first <= 0xDFFF:
            length = 0
            while half(start + 2 * length):
                length += 1
        elif first < 0xDFEF:
            start, length = start + 2, first & 0x3FF
        elif first < 0xDFFF:
            start, length = start + 4, (first - 0xDFEF) << 16 | half(start + 2)
        else:
            start, length = start + 6, half(start + 2) << 16 | half(start + 4)
        return root[start : start + 2 * length].decode("utf-16-le")

    def resource(item):
        kind, offset = item >> 28, item & 0xFFFFFFF
        if kind == 6:
            return string(offset)
        if kind in (0, 3):  # A string or an alias.
            return root[4 * offset + 4 : 4 * offset + 4 + 2 * word(4 * offset)].decode("utf-16-le") if offset else ""
        if kind == 2 and offset:
            start = 4 * offset
            count = half(start)
            values = start + 2 + 2 * count + (2 if count % 2 == 0 else 0)
            return {key(half(start + 2 + 2 * i)): resource(word(values + 4 * i)) for i in range(count)}
        if kind == 5:
            start = keys_end + 2 * offset
            count = half(start)
            return {key(half(start + 2 + 2 * i)): string(half(start + 2 + 2 * count + 2 * i)) for i in range(count)}
        return {} if kind == 2 else None

    return resource(word(0))


def write_rules():
    """The tailorings of the available locales and those they import: `=<locale> <type>` before each,
    and `=<locale> default <type>` where the default is not `standard`."""
    bundles = {name: bundle for name, bundle in read_collations().items() if isinstance(bundle, dict)}
    found = {}

    def add(locale, kind):
        if (locale, kind) in found:
            return
        table = (bundles.get(locale) or {}).get("collations", {})
        source = {short: long for long, short in TYPES.items()}.get(kind, kind)
        rules = table[source]["Sequence"]
        assert "\n" not in rules
        found[locale, kind] = re.sub("[\u200e\u200f]", "", rules)
        for language, _, imported in re.findall(r"\[import ([\w-]+?)(-u-co-([\w-]+))?\]", rules):
            add({"und": "root"}.get(language, language), imported or "standard")

    defaults = {}
    # Norwegian Bokmål and Nynorsk have the rules of their parent.
    for locale in ["root", *LOCALES]:
        table = (bundles.get(locale) or {}).get("collations", {})
        for kind, entry in table.items():
            if kind == "default":
                defaults[locale] = TYPES.get(entry, entry)
            elif "Sequence" in entry and not kind.startswith("private-"):
                add(locale, TYPES.get(kind, kind))
    out = [f"={locale} default {kind}\n" for locale, kind in sorted(defaults.items()) if kind != "standard"]
    out += [f"={locale} {kind}\n{rules}\n" for (locale, kind), rules in sorted(found.items())]
    (OUTPUT / "rules.txt").write_text("".join(out))
    return len(found)


# ------------------------------------------------------------------------------------ output


def main():
    text = (SOURCE / "unidata/FractionalUCA.txt").read_text()
    mappings, firsts = read_root(text)
    han, han_text = han_order(text)
    elements = [element for value in mappings.values() for element in value]

    regular = {tuple(code_points(e[0])) for e in elements if e[0] and not e[0].startswith("U+")}
    # The primaries after the ideographs, of U+FFFD and U+FFFF, get fixed numbers.
    regular = sorted(primary for primary in regular if primary[0] < 0xE0)
    primaries = {primary: rank for rank, primary in enumerate(regular, 2)}
    hani_first = primaries[code_points(firsts["HAN"])]
    assert hani_first == len(regular) + 1
    ideographs = {point: hani_first + 1 + index for index, point in enumerate(han)}
    unassigned = 0x100000
    trailing = {(0xEF, 0xFD): 0x300000, (0xEF, 0xFF): 0x300001}
    assert hani_first + len(han) < unassigned

    ranks = lambda weights: {weight: rank for rank, weight in enumerate(sorted(weights), 2)}
    # The element of an ideograph names only its tertiary weight, and only if that is not common.
    split = lambda e: tuple(e) if len(e) == 3 else (e[0], "05", (*e[1:], "05")[0])
    masked = lambda weight: (code_points(weight)[0] & 0x3F, *code_points(weight)[1:])
    triples = [split(e) for e in elements if e != [""] and any(e)]
    secondaries = ranks({code_points(e[1]) for e in triples if e[1]})
    # The last one is of the position after the characters with only a tertiary weight.
    tertiaries = ranks({masked(e[2]) for e in triples if e[2]} | {(0x3D, 0x02)})
    assert len(tertiaries) < 62

    def weights(element):
        if not any(element):
            return 0, 0, 0
        first, second, third = split(element)
        if first.startswith("U+"):
            primary = ideographs[int(first[2:], 16)]
        else:
            primary = (primaries | trailing)[code_points(first)] if first else 0
        case = code_points(third)[0] & 0xC0
        return primary, secondaries[code_points(second)] if second else 0, tertiaries[masked(third)] | case

    common = secondaries[(5,)], tertiaries[(5,)]
    out = bytearray()
    last = 0

    def write_elements(values):
        nonlocal last
        for primary, secondary, tertiary in values:
            difference = primary - last
            varint(out, difference * 2 if difference >= 0 else -difference * 2 - 1)
            varint(out, secondary)
            varint(out, tertiary)
            last = primary

    singles = {key[1][0]: value for key, value in mappings.items() if not key[0] and len(key[1]) == 1}
    singles = {point: [w for w in map(weights, value) if any(w)] for point, value in singles.items()}
    runs = []
    for point in sorted(singles):
        value = singles[point]
        steps = len(value) == 1 and value[0][1:] == common
        kind = 0 if steps else len(value) or IGNORABLE
        previous = runs[-1] if runs else None
        if (
            previous
            and previous[0] + len(previous[2]) == point
            and previous[1] == kind
            and (not steps or value[0][0] == previous[2][-1][0][0] + 1)
        ):
            previous[2].append(value)
        else:
            runs.append((point, kind, [value]))
    varint(out, len(runs))
    end = 0
    for start, kind, values in runs:
        varint(out, start - end)
        varint(out, len(values))
        varint(out, kind)
        end = start + len(values)
        if kind == 0:
            difference = values[0][0][0] - last
            varint(out, difference * 2 if difference >= 0 else -difference * 2 - 1)
            last = values[-1][0][0]
        else:
            for value in values:
                write_elements(value)
    contractions = {key: value for key, value in mappings.items() if key[0] or len(key[1]) > 1}
    varint(out, len(contractions))
    for (prefix, characters), value in sorted(contractions.items()):
        varint(out, len(prefix))
        varint(out, len(characters) - 1)
        for point in prefix + characters:
            varint(out, point)
        varint(out, len(value))
        write_elements(map(weights, value))
    (OUTPUT / "root.bin").write_bytes(out)
    (OUTPUT / "han.txt").write_text(han_text)

    def named(name):
        """The weights of a position in the first lines of the file."""
        element = re.search(rf"^\[{name} \[([^\]]*)\]\]", text, re.M)[1]
        return weights([part.strip() for part in element.split(",")])

    starts = [(SCRIPTS.get(name, "Zzzz"), primaries[code_points(first)]) for name, first in firsts.items()]
    starts = sorted(starts, key=lambda start: start[1])
    starts = starts[next(i for i, start in enumerate(starts) if start[0] == "Latn") :]
    groups = [start for i, start in enumerate(starts) if i == 0 or start[0] != starts[i - 1][0]]
    constants = {
        "VARIABLE_LAST": ("u32", "The last primary that ignorePunctuation ignores.", named("last variable")[0]),
        "NUMBER": ("u32", "The primary before every digit, for whole numbers.", primaries[(0x0F, 0x02, 0x02)]),
        "HANI_FIRST": ("u32", "The primary before every unified ideograph.", hani_first),
        "UNASSIGNED": ("u32", "The primary of an unassigned character is this and its code point.", unassigned),
        "COMMON_SECONDARY": ("u32", "The secondary weight of most characters.", common[0]),
        "COMMON_TERTIARY": ("u32", "The tertiary weight of most characters.", common[1]),
    }
    lines = [
        "//! Collation weights from CLDR, under the Unicode License (see LICENSES/UNICODE_LICENSE_V3.txt).",
        "//! Generated by scripts/generate-intl-collation.py from ICU 78.3; do not edit by hand.",
        "//!\n//! Weights are ranks among those in use at their level.\n",
    ]
    for name, (kind, comment, value) in constants.items():
        lines.append(f"/// {comment}\npub(super) const {name}: {kind} = {value};")
    lines.append("\n/// The elements of the positions that rules name, as in `root.bin`.")
    lines.append("pub(super) const POSITIONS: [(&str, [u32; 3]); 8] = [")
    for name in ("primary ignorable", "secondary ignorable", "variable", "regular"):
        for end in ("first", "last"):
            value = named(f"{end} {name}")
            if (end, name) == ("last", "regular"):
                value = (hani_first, *common)  # So that rules can put ideographs before the others.
            lines.append(f'    ("{end} {name}", {list(value)}),')
    lines.append("];\n\n/// The scripts from the first one in order, with their first primaries. `Zzzz` stands for scripts")
    lines.append("/// that no rule reorders.")
    lines.append(f"pub(super) const GROUPS: [(&str, u32); {len(groups)}] = [")
    lines += [f'    ("{script}", {first}),' for script, first in groups]
    lines.append("];")
    (OUTPUT / "root.rs").write_text("\n".join(lines) + "\n")
    count = write_rules()
    sizes = {path.name: path.stat().st_size for path in OUTPUT.iterdir() if path.suffix != ".rs"}
    print(f"{len(singles)} characters, {len(contractions)} contractions, {len(han)} ideographs, {count} rules, {sizes}")


main()
