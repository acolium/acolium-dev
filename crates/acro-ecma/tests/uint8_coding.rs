//! ECMAScript 2026 Uint8Array Base64/hex APIs and observable edge cases.
use acro_ecma::{Completion, EvalError, Limits, Runtime};

fn eval(source: &str) -> Completion {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(source)
        .unwrap_or_else(|error| panic!("{source}\n=> {error}"))
}

fn text(source: &str) -> String {
    eval(source).to_js_string()
}

fn thrown_name(source: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    match runtime.eval(source) {
        Err(EvalError::Thrown { name, .. }) => name,
        result => panic!("{source}\n=> expected throw, got {result:?}"),
    }
}

#[test]
fn methods_and_function_lengths() {
    assert_eq!(
        text(
            "[Uint8Array.fromBase64.length, Uint8Array.fromHex.length,\
              Uint8Array.prototype.toBase64.length, Uint8Array.prototype.toHex.length,\
              Uint8Array.prototype.setFromBase64.length, Uint8Array.prototype.setFromHex.length].join()"
        ),
        "1,1,0,0,1,1"
    );
    assert_eq!(text("Object.keys(Uint8Array).includes('fromHex')"), "false");
    assert_eq!(
        text("Uint8ClampedArray.fromHex === undefined && Uint8Array.prototype.toHex !== undefined"),
        "true"
    );
}

#[test]
fn roundtrip_base64_hex_and_url_alphabet() {
    assert_eq!(text("new Uint8Array([0, 15, 255]).toHex()"), "000fff");
    assert_eq!(text("Uint8Array.fromHex('deadBEEF').toHex()"), "deadbeef");
    assert_eq!(text("new Uint8Array([0, 255]).toBase64()"), "AP8=");
    assert_eq!(
        text("new Uint8Array([251, 255]).toBase64({alphabet:'base64url'})"),
        "-_8="
    );
    assert_eq!(
        text("new Uint8Array([251, 255]).toBase64({alphabet:'base64url',omitPadding:true})"),
        "-_8"
    );
    assert_eq!(
        text("Uint8Array.fromBase64('-_8=',{alphabet:'base64url'}).toHex()"),
        "fbff"
    );
    assert_eq!(text("Uint8Array.fromBase64('Z m9v\\t').toHex()"), "666f6f");
}

#[test]
fn base64_tail_modes_and_strict_extra_bits() {
    assert_eq!(text("Uint8Array.fromBase64('Zg').toHex()"), "66");
    assert_eq!(
        text("Uint8Array.fromBase64('Zg',{lastChunkHandling:'stop-before-partial'}).length"),
        "0"
    );
    assert_eq!(
        text("Uint8Array.fromBase64('Zh==',{lastChunkHandling:'loose'}).toHex()"),
        "66"
    );
    assert_eq!(
        thrown_name("Uint8Array.fromBase64('Zg',{lastChunkHandling:'strict'})"),
        "SyntaxError"
    );
    assert_eq!(
        thrown_name("Uint8Array.fromBase64('Zh==',{lastChunkHandling:'strict'})"),
        "SyntaxError"
    );
    assert_eq!(thrown_name("Uint8Array.fromBase64('Z')"), "SyntaxError");
    assert_eq!(thrown_name("Uint8Array.fromBase64('Zg=')"), "SyntaxError");
    assert_eq!(
        thrown_name("Uint8Array.fromBase64('Zg==!',{lastChunkHandling:'loose'})"),
        "SyntaxError"
    );
    assert_eq!(thrown_name("Uint8Array.fromHex('abc')"), "SyntaxError");
    assert_eq!(thrown_name("Uint8Array.fromHex('zz')"), "SyntaxError");
}

#[test]
fn partial_writes_and_consumed_counts() {
    assert_eq!(
        text(
            "const a=new Uint8Array(4); const r=a.setFromBase64('Zm9vYmFy');\
             [r.read,r.written,a.toHex()].join(':')"
        ),
        "4:3:666f6f00"
    );
    assert_eq!(
        text(
            "const a=new Uint8Array(2); const r=a.setFromHex('deafbeef');\
             [r.read,r.written,a.toHex()].join(':')"
        ),
        "4:2:deaf"
    );
    assert_eq!(
        text(
            "const a=new Uint8Array(4);let out;\
             try { a.setFromBase64('Zm9v!'); }\
             catch(e) { out=[e.name,a.toHex()].join(':'); }out"
        ),
        "SyntaxError:666f6f00"
    );
    // A filled destination intentionally stops scanning before trailing bad input.
    assert_eq!(
        text(
            "const a=new Uint8Array(3);const r=a.setFromBase64('Zm9v!');\
             [r.read,r.written,a.toHex()].join(':')"
        ),
        "4:3:666f6f"
    );
    assert_eq!(
        text(
            "const a=new Uint8Array(3);let out;\
             try { a.setFromHex('0123qq'); }\
             catch(e) { out=[e.name,a.toHex()].join(':'); }out"
        ),
        "SyntaxError:012300"
    );
    assert_eq!(
        text(
            "const a=new Uint8Array([4]);let out;\
             try { a.setFromHex('123'); }\
             catch(e) { out=[e.name,a.toHex()].join(':'); }out"
        ),
        "SyntaxError:04"
    );
    assert_eq!(
        text(
            "const a=new Uint8Array(0); const b=a.setFromBase64('not valid');\
             const c=a.setFromHex('ab'); [b.read,b.written,c.read,c.written].join(':')"
        ),
        "0:0:0:0"
    );
}

#[test]
fn options_order_and_detachment_revalidation() {
    assert_eq!(
        text(
            "const seen=[]; const a=Uint8Array.fromBase64('Zg==',{\
               get alphabet(){seen.push('alphabet');return 'base64'},\
               get lastChunkHandling(){seen.push('tail');return 'strict'}});\
             seen.join(',')+':'+a.toHex()"
        ),
        "alphabet,tail:66"
    );
    assert_eq!(
        thrown_name("Uint8Array.fromBase64({}, {get alphabet(){throw Error('should not read')}})"),
        "TypeError"
    );
    assert_eq!(
        thrown_name("Uint8Array.fromBase64('Zg==',null)"),
        "TypeError"
    );
    assert_eq!(
        thrown_name("Uint8Array.fromBase64('Zg==',{alphabet:'other'})"),
        "TypeError"
    );
    assert_eq!(thrown_name("new Uint8ClampedArray(1).toHex()"), "TypeError");
    // A length-tracking view remains valid (but empty) after shrinking to zero.
    assert_eq!(
        text(
            "const b=new ArrayBuffer(2,{maxByteLength:2});const a=new Uint8Array(b);\
             a.toBase64({get alphabet(){b.resize(0);return 'base64'}})"
        ),
        ""
    );
    assert_eq!(
        thrown_name(
            "const b=new ArrayBuffer(2,{maxByteLength:2});const a=new Uint8Array(b,0,2);\
             a.toBase64({get alphabet(){b.resize(0);return 'base64'}})"
        ),
        "TypeError"
    );
}
