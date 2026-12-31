//! Measures one script in `acro-ecma` alone. `scripts/acro-ecma-cells.py` compares it with
//! `cell_quickjs`.

include!("../benches/support/cell.rs");

fn main() {
    cell_main(|source| {
        let start = Instant::now();
        let mut runtime = acro_ecma::Runtime::new(acro_ecma::Limits {
            heap_bytes: HEAP_BYTES,
            source_bytes: 16 * 1024 * 1024,
            ..acro_ecma::Limits::default()
        })
        .expect("runtime");
        let setup = start.elapsed();
        let start = Instant::now();
        let value = match runtime.eval(source) {
            Ok(value) => value.to_js_string(),
            Err(error) => format!("error: {error}"),
        };
        (value, setup, start.elapsed())
    });
}
