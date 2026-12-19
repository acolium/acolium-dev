//! The legacy static properties of %RegExp% (`RegExp.$1`, `RegExp.lastMatch`, `RegExp.input` and
//! the rest) and the realm and subclass checks of the RegExp legacy features.
use acro_ecma::{Completion, Limits, Runtime};

fn runtime() -> Runtime {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .define_realm_creator("createRealm", "globalThis")
        .expect("defines the realm creator");
    runtime
}

fn check(runtime: &mut Runtime, source: &str) {
    assert_eq!(
        runtime.eval(source).expect("evaluates"),
        Completion::Bool(true),
        "{source}"
    );
}

#[test]
fn statics_start_empty_and_follow_each_match() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "RegExp.lastMatch === '' && RegExp.$1 === '' && RegExp.input === ''",
    );
    check(
        &mut runtime,
        "/(b)(c)?(d)/.exec('abdef');
         RegExp.lastMatch === 'bd' && RegExp['$&'] === 'bd'
           && RegExp.$1 === 'b' && RegExp.$2 === '' && RegExp.$3 === 'd' && RegExp.$4 === ''
           && RegExp.lastParen === 'd' && RegExp['$+'] === 'd'
           && RegExp.leftContext === 'a' && RegExp['$`'] === 'a'
           && RegExp.rightContext === 'ef' && RegExp[\"$'\"] === 'ef'
           && RegExp.input === 'abdef' && RegExp.$_ === 'abdef'",
    );
    // A failed match leaves the statics as they were; `test` updates them too.
    check(
        &mut runtime,
        "/zzz/.test('abc'); var kept = RegExp.lastMatch === 'bd';
         /x/.test('axb');
         kept && RegExp.lastMatch === 'x' && RegExp.lastParen === ''",
    );
    // The input setter converts its value; the other slots stay.
    check(
        &mut runtime,
        "RegExp.input = 12; RegExp.input === '12' && RegExp.lastMatch === 'x'",
    );
}

#[test]
fn a_subclass_invalidates_the_statics() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "class R extends RegExp {}
         new R('b').exec('abc');
         var thrown = [];
         for (var name of ['lastMatch', '$1', 'input', 'leftContext']) {
           try { RegExp[name]; } catch (e) { thrown.push(e instanceof TypeError); }
         }
         /c/.exec('abc');
         thrown.join() === 'true,true,true,true' && RegExp.lastMatch === 'c'",
    );
    // The getters throw for a receiver other than %RegExp%, a subclass included.
    check(
        &mut runtime,
        "class S extends RegExp {}
         var thrown;
         try { S.lastMatch; } catch (e) { thrown = e; }
         thrown instanceof TypeError",
    );
    // compile refuses a RegExp without legacy features.
    check(
        &mut runtime,
        "var thrown;
         try { new (class extends RegExp {})('a').compile('b'); } catch (e) { thrown = e; }
         thrown instanceof TypeError",
    );
}

#[test]
fn statics_and_compile_stay_in_their_realm() {
    let mut runtime = runtime();
    check(
        &mut runtime,
        "var other = createRealm();
         /a/.exec('a');
         new other.RegExp('(b)').exec('xb');
         RegExp.lastMatch === 'a' && other.RegExp.lastMatch === 'b' && other.RegExp.$1 === 'b'",
    );
    // A RegExp of another realm matched by this realm's exec touches neither realm's statics.
    check(
        &mut runtime,
        "var other = createRealm();
         /a/.exec('a');
         RegExp.prototype.exec.call(new other.RegExp('c'), 'c');
         RegExp.lastMatch === 'a' && other.RegExp.lastMatch === ''",
    );
    check(
        &mut runtime,
        "var other = createRealm();
         var thrown;
         try { Reflect.get(RegExp, 'lastMatch', other.RegExp); } catch (e) { thrown = e; }
         var compileThrown;
         try { RegExp.prototype.compile.call(new other.RegExp('')); } catch (e) {
           compileThrown = e;
         }
         thrown instanceof TypeError && compileThrown instanceof TypeError",
    );
}

#[test]
fn statics_survive_a_collection_in_another_realm() {
    // A moving collection must update every realm's %RegExp%, active or not.
    let mut runtime = runtime();
    check(&mut runtime, "var other = createRealm(); true");
    runtime.collect_garbage();
    check(
        &mut runtime,
        "new other.RegExp('(b)').exec('xb');
         other.RegExp.lastMatch === 'b' && other.RegExp.$1 === 'b'
           && new other.RegExp('c') instanceof other.RegExp",
    );
    runtime.collect_garbage();
    check(&mut runtime, "/a/.exec('a'); RegExp.lastMatch === 'a'");
}
