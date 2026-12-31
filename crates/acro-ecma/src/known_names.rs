//! The names and symbols that every runtime has: their texts, kinds and an index of them, all made
//! when the engine is compiled. A runtime keeps only the others in its heap.

use core::mem::ManuallyDrop;

use crate::heap::{Atom, DESCRIBED_SYMBOL, PRIVATE_SYMBOL, TEXT, names};
use crate::string::JsStr;

/// The names of the built-in objects and their properties, which a new realm looks up. One that is
/// missing here works as any other name does, and one that is not needed costs nothing.
const OF_BUILT_INS: [&str; 433] = [
    "Reflect",
    "JSON",
    "parse",
    "stringify",
    "rawJSON",
    "isRawJSON",
    "Symbol",
    "for",
    "keyFor",
    "asyncIterator",
    "dispose",
    "asyncDispose",
    "hasInstance",
    "isConcatSpreadable",
    "iterator",
    "match",
    "matchAll",
    "replace",
    "search",
    "species",
    "split",
    "toPrimitive",
    "toStringTag",
    "unscopables",
    "Iterator",
    "from",
    "concat",
    "zip",
    "zipKeyed",
    "map",
    "filter",
    "take",
    "drop",
    "flatMap",
    "reduce",
    "toArray",
    "forEach",
    "some",
    "every",
    "find",
    "join",
    "includes",
    "chunks",
    "windows",
    "throw",
    "Promise",
    "withResolvers",
    "try",
    "resolve",
    "reject",
    "all",
    "race",
    "allSettled",
    "allKeyed",
    "allSettledKeyed",
    "any",
    "then",
    "catch",
    "finally",
    "Date",
    "now",
    "UTC",
    "getTime",
    "getFullYear",
    "getUTCFullYear",
    "getMonth",
    "getUTCMonth",
    "getDate",
    "getUTCDate",
    "getDay",
    "getUTCDay",
    "getHours",
    "getUTCHours",
    "getMinutes",
    "getUTCMinutes",
    "getSeconds",
    "getUTCSeconds",
    "getMilliseconds",
    "getUTCMilliseconds",
    "getTimezoneOffset",
    "getYear",
    "setTime",
    "setFullYear",
    "setUTCFullYear",
    "setMonth",
    "setUTCMonth",
    "setDate",
    "setUTCDate",
    "setHours",
    "setUTCHours",
    "setMinutes",
    "setUTCMinutes",
    "setSeconds",
    "setUTCSeconds",
    "setMilliseconds",
    "setUTCMilliseconds",
    "toDateString",
    "toTimeString",
    "toISOString",
    "toUTCString",
    "toJSON",
    "toLocaleString",
    "toLocaleDateString",
    "toLocaleTimeString",
    "setYear",
    "toGMTString",
    "RegExp",
    "escape",
    "$_",
    "lastMatch",
    "$&",
    "lastParen",
    "$+",
    "leftContext",
    "$`",
    "rightContext",
    "$'",
    "$1",
    "$2",
    "$3",
    "$4",
    "$5",
    "$6",
    "$7",
    "$8",
    "$9",
    "compile",
    "test",
    "source",
    "global",
    "ignoreCase",
    "multiline",
    "dotAll",
    "unicode",
    "unicodeSets",
    "sticky",
    "hasIndices",
    "replaceAll",
    "values",
    "keys",
    "entries",
    "at",
    "copyWithin",
    "fill",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "toReversed",
    "toSorted",
    "toSpliced",
    "description",
    "globalThis",
    "Object",
    "hasOwn",
    "is",
    "fromEntries",
    "groupBy",
    "getOwnPropertySymbols",
    "freeze",
    "isFrozen",
    "seal",
    "isSealed",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "getOwnPropertyNames",
    "create",
    "defineProperties",
    "getOwnPropertyDescriptors",
    "assign",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "call",
    "bind",
    "caller",
    "arguments",
    "DisposableStack",
    "adopt",
    "defer",
    "use",
    "move",
    "disposed",
    "AsyncDisposableStack",
    "disposeAsync",
    "Function",
    "Array",
    "isArray",
    "push",
    "pop",
    "Proxy",
    "revocable",
    "indexOf",
    "slice",
    "lastIndexOf",
    "reduceRight",
    "shift",
    "unshift",
    "reverse",
    "splice",
    "sort",
    "with",
    "of",
    "fromAsync",
    "Error",
    "TypeError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "EvalError",
    "URIError",
    "AggregateError",
    "SuppressedError",
    "isError",
    "stack",
    "captureStackTrace",
    "stackTraceLimit",
    "prepareStackTrace",
    "Map",
    "getOrInsert",
    "getOrInsertComputed",
    "delete",
    "clear",
    "size",
    "Set",
    "add",
    "union",
    "intersection",
    "difference",
    "symmetricDifference",
    "isSubsetOf",
    "isSupersetOf",
    "isDisjointFrom",
    "WeakMap",
    "WeakSet",
    "WeakRef",
    "deref",
    "ShadowRealm",
    "evaluate",
    "importValue",
    "FinalizationRegistry",
    "register",
    "unregister",
    "SharedArrayBuffer",
    "byteLength",
    "growable",
    "maxByteLength",
    "grow",
    "DataView",
    "buffer",
    "byteOffset",
    "getInt8",
    "getUint8",
    "getInt16",
    "getUint16",
    "getInt32",
    "getUint32",
    "getFloat16",
    "getFloat32",
    "getFloat64",
    "getBigInt64",
    "getBigUint64",
    "setInt8",
    "setUint8",
    "setInt16",
    "setUint16",
    "setInt32",
    "setUint32",
    "setFloat16",
    "setFloat32",
    "setFloat64",
    "setBigInt64",
    "setBigUint64",
    "BigInt",
    "asIntN",
    "asUintN",
    "ArrayBuffer",
    "isView",
    "resizable",
    "detached",
    "immutable",
    "subarray",
    "resize",
    "transfer",
    "transferToFixedLength",
    "transferToImmutable",
    "sliceToImmutable",
    "BYTES_PER_ELEMENT",
    "Int8Array",
    "Uint8Array",
    "fromBase64",
    "fromHex",
    "toBase64",
    "toHex",
    "setFromBase64",
    "setFromHex",
    "Uint8ClampedArray",
    "Int16Array",
    "Uint16Array",
    "Int32Array",
    "Uint32Array",
    "Float16Array",
    "Float32Array",
    "Float64Array",
    "BigInt64Array",
    "BigUint64Array",
    "String",
    "fromCharCode",
    "fromCodePoint",
    "raw",
    "charCodeAt",
    "normalize",
    "charAt",
    "substring",
    "substr",
    "trim",
    "trimStart",
    "trimEnd",
    "trimLeft",
    "trimRight",
    "anchor",
    "big",
    "blink",
    "bold",
    "fixed",
    "fontcolor",
    "fontsize",
    "italics",
    "link",
    "small",
    "strike",
    "sub",
    "sup",
    "padStart",
    "padEnd",
    "toLowerCase",
    "toLocaleLowerCase",
    "toUpperCase",
    "toLocaleUpperCase",
    "localeCompare",
    "isWellFormed",
    "toWellFormed",
    "startsWith",
    "endsWith",
    "repeat",
    "codePointAt",
    "Number",
    "POSITIVE_INFINITY",
    "NEGATIVE_INFINITY",
    "MAX_VALUE",
    "MIN_VALUE",
    "EPSILON",
    "toExponential",
    "toPrecision",
    "toFixed",
    "isFinite",
    "isNaN",
    "isInteger",
    "isSafeInteger",
    "MAX_SAFE_INTEGER",
    "MIN_SAFE_INTEGER",
    "encodeURI",
    "encodeURIComponent",
    "decodeURI",
    "unescape",
    "decodeURIComponent",
    "undefined",
    "eval",
    "parseInt",
    "parseFloat",
    "Boolean",
    "Math",
    "floor",
    "ceil",
    "abs",
    "sqrt",
    "max",
    "min",
    "round",
    "pow",
    "trunc",
    "sign",
    "log",
    "exp",
    "acos",
    "acosh",
    "asin",
    "asinh",
    "atan",
    "atanh",
    "atan2",
    "cbrt",
    "cos",
    "cosh",
    "expm1",
    "log1p",
    "log2",
    "log10",
    "sin",
    "sinh",
    "tan",
    "tanh",
    "hypot",
    "fround",
    "imul",
    "clz32",
    "random",
    "f16round",
    "sumPrecise",
    "PI",
    "E",
    "LN10",
    "LN2",
    "LOG10E",
    "LOG2E",
    "SQRT1_2",
    "SQRT2",
    "Atomics",
    "and",
    "compareExchange",
    "exchange",
    "isLockFree",
    "load",
    "or",
    "store",
    "wait",
    "waitAsync",
    "notify",
    "xor",
    "pause",
];

/// The engine-internal slots between the well-known symbols and the last two.
const PRIVATE_SYMBOLS: usize = 25;

/// How many there are. Their atoms are the first ones.
pub(crate) const COUNT: usize = names::PREDEFINED.len()
    + names::WELL_KNOWN_SYMBOLS.len()
    + PRIVATE_SYMBOLS
    + 3
    + names::LAST.len()
    + OF_BUILT_INS.len();

const TEXTS: ([&str; COUNT], [u8; COUNT]) = {
    const fn add(
        all: &mut ([&str; COUNT], [u8; COUNT]),
        mut at: usize,
        list: &[&'static str],
        kind: u8,
    ) -> usize {
        let mut index = 0;
        while index < list.len() {
            all.0[at] = list[index];
            all.1[at] = kind;
            index += 1;
            at += 1;
        }
        at
    }
    let mut all = ([""; COUNT], [PRIVATE_SYMBOL; COUNT]);
    let at = add(&mut all, 0, &names::PREDEFINED, TEXT);
    let at = add(&mut all, at, &names::WELL_KNOWN_SYMBOLS, DESCRIBED_SYMBOL);
    let last = ["Symbol.dispose", "Symbol.asyncDispose"];
    let at = add(&mut all, at + PRIVATE_SYMBOLS, &last, DESCRIBED_SYMBOL);
    let at = add(&mut all, at + 1, &names::LAST, TEXT);
    let at = add(&mut all, at, &OF_BUILT_INS, TEXT);
    assert!(at == COUNT);
    all
};

/// What each one is; see [`crate::heap::AtomTable`].
static KINDS: [u8; COUNT] = TEXTS.1;

/// Nothing drops them, which a constant needs to be told.
static NAMES: [ManuallyDrop<JsStr>; COUNT] = {
    let mut all = [const { ManuallyDrop::new(JsStr::known("")) }; COUNT];
    let mut index = 0;
    while index < COUNT {
        all[index] = ManuallyDrop::new(JsStr::known(TEXTS.0[index]));
        index += 1;
    }
    all
};

const PLACES: usize = 2048;

/// A hash table with open addressing of the atoms that are text, where `COUNT` is an empty place.
static INDEX: [u16; PLACES] = {
    let mut places = [COUNT as u16; PLACES];
    let mut index = 0;
    while index < COUNT {
        if TEXTS.1[index] == TEXT {
            let mut place = place_of(TEXTS.0[index].as_bytes());
            while places[place] != COUNT as u16 {
                place = (place + 1) % PLACES;
            }
            places[place] = index as u16;
        }
        index += 1;
    }
    places
};

/// A name's length and a few of its bytes are enough to tell most of these apart.
#[inline]
const fn place_of(name: &[u8]) -> usize {
    let len = name.len();
    if len == 0 {
        return 0;
    }
    let bytes = u32::from_le_bytes([name[0], name[len / 2], name[len - 1], name[len / 4]]);
    let mixed = (bytes ^ (len as u32) << 5).wrapping_mul(0x9e37_79b1);
    (mixed ^ mixed >> 15) as usize % PLACES
}

#[inline]
pub(crate) fn name(atom: Atom) -> Option<&'static JsStr> {
    NAMES.get(atom.0 as usize).map(|name| &**name)
}

#[inline]
pub(crate) fn kind(atom: Atom) -> Option<u8> {
    KINDS.get(atom.0 as usize).copied()
}

/// The atom of a name that is Latin-1, if it is one of these.
#[inline]
pub(crate) fn find(name: &[u8]) -> Option<Atom> {
    let mut place = place_of(name);
    loop {
        let atom = INDEX[place];
        match NAMES.get(usize::from(atom)).map(|name| &**name) {
            Some(JsStr::Latin1(known)) if **known == *name => return Some(Atom(atom.into())),
            Some(_) => place = (place + 1) % PLACES,
            None => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_found_and_none_is_there_twice() {
        let mut longest = 0;
        for (index, expected) in TEXTS.0.iter().enumerate() {
            let atom = Atom(index as u32);
            let text = name(atom).expect("name").to_rust_string();
            assert_eq!(text, *expected);
            if kind(atom) == Some(TEXT) {
                assert_eq!(find(text.as_bytes()), Some(atom), "{text}");
                let first = place_of(text.as_bytes());
                let place = INDEX.iter().position(|&known| usize::from(known) == index);
                longest = longest.max((place.expect("place") + PLACES - first) % PLACES);
            }
        }
        assert!(longest < 8, "{longest} steps");
        assert_eq!(find(b"no such name"), None);
        assert_eq!(find(b""), None);
        assert_eq!(find("Symbol.iterator".as_bytes()), None);
        assert_eq!(
            name(names::CONSTRUCT).map(JsStr::to_rust_string).as_deref(),
            Some("construct")
        );
        assert_eq!(
            name(names::ASYNC_DISPOSE)
                .map(JsStr::to_rust_string)
                .as_deref(),
            Some("Symbol.asyncDispose")
        );
        assert_eq!(kind(names::MODULE_SOURCE_CLASS), Some(PRIVATE_SYMBOL));
    }

    /// Otherwise each runtime makes the missing ones, which only takes more memory.
    #[test]
    fn a_new_realm_needs_no_other_name() {
        let runtime = crate::Runtime::new(crate::Limits::default()).expect("runtime");
        assert_eq!(runtime.vm.heap.atoms.own_names(), 0);
    }
}
