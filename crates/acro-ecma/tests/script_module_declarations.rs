//! A Script has no ImportDeclaration or ExportDeclaration (ECMA-262 16.1), so they are
//! SyntaxErrors there; `import(` stays a (not yet supported) expression.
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
fn dynamic_import_is_still_reported_as_unsupported() {
    let error = error_of("import('m');");
    assert!(!error.contains("SyntaxError"), "{error}");
}
