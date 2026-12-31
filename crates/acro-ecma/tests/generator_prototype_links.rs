//! %GeneratorPrototype% and %AsyncGeneratorPrototype% link back to their function prototypes
//! through a read-only, configurable `constructor` (ECMA-262 27.5.1.1, 27.6.1.1).

use acro_ecma::{Limits, Runtime};

#[test]
fn generator_prototypes_name_their_function_prototypes_as_constructor() {
    let mut runtime = Runtime::new(Limits::default()).expect("runtime starts");
    let result = runtime
        .eval(
            "[function* () {}, async function* () {}].map(f => {
               const fnProto = Object.getPrototypeOf(f);
               const d = Object.getOwnPropertyDescriptor(fnProto.prototype, 'constructor');
               return [d.value === fnProto, d.writable, d.enumerable, d.configurable,
                       Object.getOwnPropertyNames(fnProto.prototype)[0]].join();
             }).join('|')",
        )
        .expect("script runs");
    assert_eq!(
        result.to_js_string(),
        "true,false,false,true,constructor|true,false,false,true,constructor"
    );
}
