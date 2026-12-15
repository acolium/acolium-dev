//! A Script has no ImportDeclaration or ExportDeclaration (ECMA-262 16.1), so they are
//! SyntaxErrors there. An ImportCall (13.3.10) is parsed with its early errors, though dynamic
//! import itself is not supported yet.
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
        // An early error after the call still wins over the unsupported feature.
        "import('m'); break;",
    ] {
        let error = error_of(script);
        assert!(error.contains("SyntaxError"), "{script}: {error}");
    }
}

#[test]
fn valid_dynamic_import_is_still_reported_as_unsupported() {
    for script in [
        "import('m');",
        "import('m', {},);",
        "x = import('m').then(f);",
        "async function f() { await import('m'); }",
    ] {
        let error = error_of(script);
        assert!(!error.contains("SyntaxError"), "{script}: {error}");
        assert!(error.contains("modules"), "{script}: {error}");
    }
}
