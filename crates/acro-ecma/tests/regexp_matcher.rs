//! The RegExp matcher on long input, and the methods that skip property reads when no script can
//! tell: every change that a script could notice has to turn the shortcut off.

use acro_ecma::{Completion, Limits, Runtime};

fn check(source: &str, expected: &str) {
    let source = format!("(()=>{{{source}}})()+''");
    let result = Runtime::new(Limits::default()).unwrap().eval(&source);
    assert_eq!(result, Ok(Completion::String(expected.into())), "{source}");
}

#[test]
fn repeats_of_groups_match_long_input() {
    for (source, expected) in [
        ("return /^(?:a|b)*$/.test('ab'.repeat(1e5))", "true"),
        ("return /^(?:(a)|b)+?$/.exec('ab'.repeat(1e5)).length", "2"),
        (
            "return /^(?:(a)|b)+$/.exec('ab'.repeat(1e5))[1]",
            "undefined",
        ),
        (
            "return /^((a)|(b))*$/.exec('ab'.repeat(1e5)).slice(1)",
            "b,,b",
        ),
        (
            "return /(?:a.)*?c/.exec('ab'.repeat(1e5)+'c')[0].length",
            "200001",
        ),
        ("return /(?:ab){5,}$/.exec('ab'.repeat(1e5)).index", "0"),
        (
            "return /(?<=^(?:a|b)*)$/.exec('ab'.repeat(1e3)).index",
            "2000",
        ),
        (
            "return ('ab'.repeat(1e5)+'😀').match(/(?:a|b|😀)*/u)[0].length",
            "200002",
        ),
        (
            "return 'x'.repeat(3e5).replace(/(?:x)/g,'yy').length",
            "600000",
        ),
        ("return 'a,'.repeat(1e5).split(/,/).length", "100001"),
    ] {
        check(source, expected);
    }
}

#[test]
fn branches_look_ahead_as_far_as_they_may() {
    for (source, expected) in [
        ("return /(?:a|(b)|)c/.exec('bc')", "bc,b"),
        ("return /[^b]*b/.exec('aaab')", "aaab"),
        ("return /a*$/.exec('baaa').index", "1"),
        ("return /a*?$/m.exec('ab\\naa').index", "2"),
        ("return /\\w*\\b/.exec('ab cd')", "ab"),
        ("return /\\w+(?=c)c?/.exec('abcc')", "abcc"),
        ("return /.*\\u{1F600}/u.exec('a😀b😀c')", "a😀b😀"),
        ("return /[^a]*a/iu.exec('\\u212aKA')", "\u{212a}KA"),
        ("return /(?:k|x)\\u017f/iu.exec('\\u212as')", "\u{212a}s"),
        ("return /(a*)*b/.exec('aab')", "aab,aa"),
        ("return /(?:a?){3}/.exec('aa')", "aa"),
        ("return /(?:|(a)){3}b/.exec('ab')", "ab,a"),
        ("return /(?=(a+))a*b\\1/.exec('baaabac')", "aba,a"),
        ("return /(?!(a)b)a(c)/.exec('ac')", "ac,,c"),
        ("return /(?<=(\\d+)(\\d+))$/.exec('1053')", ",1,053"),
        ("return /\\p{RGI_Emoji}{2}/v.exec('a👨‍👩‍👧😀')[0].length", "10"),
    ] {
        check(source, expected);
    }
}

/// Runs `'aXbX'` through a method with the RegExp `r`, after a change that it has to notice.
#[test]
fn changed_regexps_are_read_as_specified() {
    for (change, call, expected) in [
        ("", "s.replace(r,'-')", "a-b-"),
        ("r.exec=()=>null", "s.replace(r,'-')", "aXbX"),
        (
            "let n=0;RegExp.prototype.exec=()=>n++?null:{index:1,0:'X',length:1}",
            "s.replace(r,'-')",
            "a-bX",
        ),
        (
            "Object.defineProperty(r,'flags',{value:''})",
            "s.replace(r,'-')",
            "a-bX",
        ),
        (
            "Object.defineProperty(r,'global',{value:false})",
            "s.replace(r,'-')",
            "a-bX",
        ),
        (
            "Object.defineProperty(RegExp.prototype,'global',{get(){return false}})",
            "s.replace(r,'-')",
            "a-bX",
        ),
        (
            "Object.defineProperty(RegExp.prototype,'flags',{get(){return ''}})",
            "s.match(r).index",
            "1",
        ),
        ("RegExp.prototype.extra=1", "s.replace(r,'-')", "a-b-"),
        (
            "Object.setPrototypeOf(r,{__proto__:RegExp.prototype,exec:()=>null})",
            "s.match(r)",
            "null",
        ),
        (
            "r.lastIndex={valueOf(){r.seen=1;return 0}}",
            "[s.search(r),typeof r.lastIndex,r.seen]",
            "1,object,",
        ),
        (
            "r=/X/y;let n=0;r.lastIndex={valueOf(){n++;return 1}}",
            "[r.test(s),n,r.lastIndex]",
            "true,1,2",
        ),
        (
            "Object.freeze(r)",
            "(()=>{try{return s.replace(r,'')}catch(e){return e.name}})()",
            "TypeError",
        ),
        ("", "[...s.matchAll(r)].map(m=>m.index)", "1,3"),
        (
            "r.lastIndex=2",
            "[...s.matchAll(r)].map(m=>m.index)+';'+r.lastIndex",
            "3;2",
        ),
        (
            "r.constructor={[Symbol.species]:function(p,f){return new RegExp('a',f)}}",
            "[s.split(r),[...s.matchAll(r)]]",
            ",XbX,a",
        ),
        (
            "RegExp.prototype.constructor={[Symbol.species]:function(p,f){return new RegExp('a',f)}}",
            "s.split(r)",
            ",XbX",
        ),
        (
            "Object.defineProperty(RegExp,Symbol.species,{value:function(p,f){return new RegExp('b',f)}})",
            "s.split(r)",
            "aX,X",
        ),
        (
            "RegExp.prototype[Symbol.replace]=()=>'own'",
            "s.replace(r,'-')",
            "own",
        ),
        (
            "class R extends RegExp{exec(t){const m=super.exec(t);if(m)m[0]='';return m}}r=new R('X')",
            "s.replace(r,'-')",
            "a-XbX",
        ),
    ] {
        check(
            &format!("let s='aXbX',r=/X/g;{change};return {call}"),
            expected,
        );
    }
}

#[test]
fn replacements_run_after_all_matches() {
    for (source, expected) in [
        (
            "const r=/\\w/g,l=[];const t='abc'.replace(r,m=>{l.push(r.lastIndex,RegExp.lastMatch);\
             r.lastIndex=2;/z/.test('z');return m+m});return [t,l,r.lastIndex]",
            "aabbcc,0,c,2,z,2,z,2",
        ),
        (
            "return '2024-05'.replace(/(?<y>\\d+)-(?<m>\\d+)/,'$<m>/$<y>/$<n>$1$2$3$10$`$&$$')",
            "05/2024/202405$3202402024-05$",
        ),
        (
            "return 'ab'.replace(/(?<x>a)|b/g,(...a)=>JSON.stringify(a.at(-1)))",
            "{\"x\":\"a\"}{}",
        ),
        (
            "return 'aéb'.replace(/é/,'\\u4e00')+'xyx'.replaceAll('x','[$&$`$\\']')",
            "a一b[xyx]y[xxy]",
        ),
        (
            "return 'abc'.replace(/(?:)/g,'-')+'😀'.replace(/(?:)/gu,'-')",
            "-a-b-c--😀-",
        ),
        (
            "return ['abc'.split(/(?:)/),''.split(/a/).length,''.split(/(?:)/).length,'a1b2'.split(/(\\d)/,3)]",
            "a,b,c,1,0,a,1,b",
        ),
        // What is made for the callbacks is garbage that can be collected on the way.
        (
            "let n=0;'x'.repeat(2e4).replace(/x/g,()=>{n+=new Array(100).fill(1).length;return ''});return n",
            "2000000",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn long_texts_are_not_too_complex() {
    for (source, expected) in [
        (
            "return (' '.repeat(40000)+'x').replace(/\\s+$/,'').length",
            "40001",
        ),
        (
            "return ('x'+' '.repeat(40000)).replace(/\\s+$/,'').length",
            "1",
        ),
        ("return /(\\d+)$/.test('1'.repeat(1e6)+'x')", "false"),
        ("return /<b>.*<\\/b>/s.test('<b>'.repeat(10000))", "false"),
        ("return /[ab]x/.test('a'.repeat(1e7))", "false"),
    ] {
        check(source, expected);
    }
}

#[test]
fn a_run_that_fails_is_not_tried_from_its_middle() {
    for (source, expected) in [
        // Where it matters which start is found first, and what a group refers to.
        ("return /a+b/.exec('aaacaab').index", "4"),
        ("return /a*b/.exec('aaacb').index", "4"),
        ("return /a+?b/.exec('aacaab').index", "3"),
        ("return /(a+)b\\1$/.exec('aaabaa').index", "1"),
        ("return /(?<x>a+)b\\k<x>$/.exec('aaabaa').index", "1"),
        ("return /a+(?<=^a)b/.exec('aab')+''", "null"),
        ("return /a+(?<!aa)$/.exec('aa')+''", "null"),
        ("return /a{2,}b/.exec('abaab').index", "2"),
        ("return /(?:a+b?)+c/.exec('aabaxabac').index", "5"),
        ("return /(a*)(?:b|$)/.exec('aac').index", "3"),
        ("return /.+z/su.exec('\u{1F600}\u{1F600}y')+''", "null"),
        (
            "return [...'aab ab b'.matchAll(/a+b/g)].map(m=>m.index)",
            "0,4",
        ),
        (
            "return /\\w+@\\w+/.exec('one two three@four')[0]",
            "three@four",
        ),
    ] {
        check(source, expected);
    }
}

#[test]
fn the_deadline_ends_an_exponential_pattern() {
    use std::time::{Duration, Instant};
    for source in [
        "/^(a+)+b/.test('a'.repeat(60))",
        "/(a|aa)+$/.test('a'.repeat(99)+'b')",
        "/(x+x+)+y/.test('x'.repeat(64))",
        "/^(?:a|a)*b/.test('a'.repeat(64))",
        "/(?:(?:a*)*)*b/.test('a'.repeat(5e3))",
    ] {
        let mut runtime = Runtime::new(Limits::default()).unwrap();
        let started = Instant::now();
        runtime.set_deadline(Some(started + Duration::from_millis(300)));
        let result = runtime.eval(source);
        assert!(
            matches!(result, Err(acro_ecma::EvalError::Interrupted(_))),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
