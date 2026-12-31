#!/usr/bin/env node
// Generates crates/acro-ecma/src/tables/unicode_property_data.rs: the code points of every General_Category
// value, Script and Script_Extensions value, and binary property that a `\p{...}` escape names.
//
// The membership comes from this Node.js build's Unicode data, which must be the Unicode version of
// QuickJS-NG's tables (vendor/rquickjs/sys/quickjs/unicode_download.sh). The names and aliases come
// from unicode_gen_def.h, which QuickJS-NG derives from PropertyValueAliases.txt. Every name is
// checked against Node's `\p{...}`, so a name that ECMAScript does not allow is dropped or fails.
//
// Run from the repository root, then format the output:
//   node scripts/generate-unicode-properties.js && cargo fmt -p acro-ecma

'use strict';

const fs = require('fs');
const path = require('path');

const root = path.resolve(__dirname, '..');
const definitionsPath = path.join(root, 'vendor/rquickjs/sys/quickjs/unicode_gen_def.h');
const outputPath = path.join(root, 'crates/acro-ecma/src/tables/unicode_property_data.rs');
const SECTIONS = ['UNICODE_GENERAL_CATEGORY', 'UNICODE_SCRIPT', 'UNICODE_PROP_LIST'];
const MAX_CODE_POINT = 0x10ffff;
const EXCLUDED_VALUES = ['Katakana_Or_Hiragana'];

function fail(message) {
  console.error(message);
  process.exit(1);
}

// Reads `DEF(id, "alias,alias")` entries from the sections above. Each entry becomes its names:
// the identifier, which is the long name, followed by the aliases.
function readDefinitions() {
  const sections = Object.fromEntries(SECTIONS.map((name) => [name, []]));
  const entry = /^DEF\((\w+),\s*"([^"]*)"\)/;
  let section = null;
  for (const line of fs.readFileSync(definitionsPath, 'utf8').split('\n')) {
    const start = /^#ifdef (\w+)/.exec(line);
    if (start) {
      section = SECTIONS.includes(start[1]) ? start[1] : null;
      continue;
    }
    if (line.startsWith('#endif')) {
      section = null;
      continue;
    }
    const match = entry.exec(line);
    if (section !== null && match) {
      const aliases = match[2].split(',').filter((alias) => alias !== '');
      sections[section].push([match[1], ...aliases]);
    }
  }
  return sections;
}

function accepts(source) {
  try {
    new RegExp(source, 'u');
    return true;
  } catch {
    return false;
  }
}

// One entry per property value, with the regular expression that tests for its membership.
function properties(sections) {
  const groups = [
    ['GENERAL_CATEGORY', sections.UNICODE_GENERAL_CATEGORY, (name) => `General_Category=${name}`],
    ['SCRIPT', sections.UNICODE_SCRIPT, (name) => `Script=${name}`],
    ['SCRIPT_EXTENSIONS', sections.UNICODE_SCRIPT, (name) => `Script_Extensions=${name}`],
  ];
  const result = [];
  for (const [table, names, source] of groups) {
    for (const [id, ...aliases] of names) {
      // ECMA-262 leaves out Katakana_Or_Hiragana, which no code point has. Node agrees, so a
      // change in either would be noticed here.
      if (EXCLUDED_VALUES.includes(id)) {
        if (accepts(`\\p{${source(id)}}`)) {
          fail(`Node accepts \\p{${source(id)}}, so ECMA-262 may include it now`);
        }
        continue;
      }
      for (const name of [id, ...aliases]) {
        if (!accepts(`\\p{${source(name)}}`)) {
          fail(`Node rejects \\p{${source(name)}} for ${table}`);
        }
      }
      result.push({ table, names: [id, ...aliases], regex: new RegExp(`\\p{${source(id)}}`, 'u') });
    }
  }
  // Binary properties are kept only when Node accepts them as `\p{name}`, which excludes the
  // names QuickJS-NG keeps for its own use.
  for (const [id, ...aliases] of sections.UNICODE_PROP_LIST) {
    if (!accepts(`\\p{${id}}`)) {
      continue;
    }
    for (const alias of aliases) {
      if (!accepts(`\\p{${alias}}`)) {
        fail(`Node rejects the alias \\p{${alias}} of ${id}`);
      }
    }
    result.push({ table: 'BINARY_PROPERTY', names: [id, ...aliases], regex: new RegExp(`\\p{${id}}`, 'u') });
  }
  return result;
}

// The ranges of each property, found in one pass over the code points.
function membership(list) {
  const open = list.map(() => -1);
  const ranges = list.map(() => []);
  for (let code = 0; code <= MAX_CODE_POINT; code++) {
    const character = String.fromCodePoint(code);
    for (let index = 0; index < list.length; index++) {
      if (list[index].regex.test(character)) {
        if (open[index] < 0) {
          open[index] = code;
        }
      } else if (open[index] >= 0) {
        ranges[index].push([open[index], code - 1]);
        open[index] = -1;
      }
    }
  }
  for (let index = 0; index < list.length; index++) {
    if (open[index] >= 0) {
      ranges[index].push([open[index], MAX_CODE_POINT]);
    }
  }
  return ranges;
}

function hex(code) {
  return `0x${code.toString(16).toUpperCase().padStart(4, '0')}`;
}

function render(list, ranges) {
  const out = [];
  const tables = ['GENERAL_CATEGORY', 'SCRIPT', 'SCRIPT_EXTENSIONS', 'BINARY_PROPERTY'];
  for (const table of tables) {
    const entries = list.map((item, index) => ({ item, ranges: ranges[index] })).filter((entry) => entry.item.table === table);
    out.push('');
    out.push(`pub(crate) const ${table}: &[Property] = &[`);
    for (const { item, ranges: pairs } of entries) {
      const names = item.names.map((name) => `"${name}"`).join(', ');
      out.push('    Property {');
      out.push(`        names: &[${names}],`);
      const bounds = pairs.flatMap(([low, high]) => [hex(low), hex(high)]);
      out.push('        ranges: &[');
      for (let index = 0; index < bounds.length; index += 8) {
        out.push(`            ${bounds.slice(index, index + 8).join(', ')},`);
      }
      out.push('        ],');
      out.push('    },');
    }
    out.push('];');
  }
  return out;
}

function main() {
  const list = properties(readDefinitions());
  const ranges = membership(list);
  const header = [
    '//! Unicode property tables for `\\p{...}` escapes. Generated by scripts/generate-unicode-properties.js',
    `//! from Unicode ${process.versions.unicode} data and the property names in QuickJS-NG's unicode_gen_def.h.`,
    '//! Do not edit by hand.',
    '',
    '/// A property value: the names it is known by, and the code points it contains. The ranges',
    '/// are pairs of inclusive low and high code points, in ascending order.',
    'pub(crate) struct Property {',
    '    pub(crate) names: &\'static [&\'static str],',
    '    pub(crate) ranges: &\'static [u32],',
    '}',
  ];
  const body = render(list, ranges);
  fs.writeFileSync(outputPath, [...header, ...body, ''].join('\n'));
  const counts = {};
  list.forEach((item) => {
    counts[item.table] = (counts[item.table] || 0) + 1;
  });
  console.log(`Unicode ${process.versions.unicode}; values per table: ${JSON.stringify(counts)}`);
}

main();
