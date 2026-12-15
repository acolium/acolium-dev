//! A Script has no ImportDeclaration or ExportDeclaration (ECMA-262 16.1), so they are
//! SyntaxErrors there. An ImportCall (13.3.10) is parsed with its early errors and evaluated;
//! this host loads no modules, so its promise is rejected.
use acro_ecma::{Limits, Runtime};

fn error_of(script: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime.eval(script).expect_err(script).to_string()
}

#[test]
fn import_and_export_declarations_are_syntax_errors_in_scripts() {
    for script in [
        "export default null;",
        "export var x = 1;",
        "import x from 'm';",
        "import 'm';",
        "import.meta;",
        "if (false) { export {}; }",
    ] {
        let error = error_of(script);
        assert!(error.contains("SyntaxError"), "{script}: {error}");
    }
}

#[test]
fn import_call_early_errors_are_syntax_errors() {
    for script in [
        "import();",
        "import(...a);",
        "import('m', {}, 3);",
        "import('m')++;",
        "import('m') = 1;",
        "new import('m');",
        "x = import.meta;",
        "typeof import;",
        "import('m'); break;",
    ] {
        let error = error_of(script);
        assert!(error.contains("SyntaxError"), "{script}: {error}");
    }
}

fn settled(script: &str) -> String {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    runtime
        .eval(&format!(
            "var out = []; var p = {script}; \
             p.then(() => out.push('fulfilled'), e => out.push(e.name + ': ' + e.message));"
        ))
        .unwrap_or_else(|error| panic!("{script}\n=> {error}"));
    runtime.eval("out.join()").expect("result").to_js_string()
}

#[test]
fn import_calls_evaluate_to_rejected_promises() {
    let unsupported = "TypeError: modules cannot be loaded by this host";
    assert_eq!(settled("import('m')"), unsupported);
    assert_eq!(settled("import('m', {},)"), unsupported);
    assert_eq!(
        settled("import('m', { with: { type: 'json' } })"),
        unsupported
    );
    // Errors in the specifier and the options reject the promise too.
    assert_eq!(
        settled("import({ toString() { throw new RangeError('spec'); } })"),
        "RangeError: spec"
    );
    assert_eq!(
        settled("import('m', 1)"),
        "TypeError: import options must be an object"
    );
    assert_eq!(
        settled("import('m', { with: { type: 1 } })"),
        "TypeError: an import attribute must be a string"
    );
    // Each call makes a new promise.
    assert_eq!(
        settled("Promise.resolve(import('m') !== import('m'))"),
        "fulfilled"
    );
}
