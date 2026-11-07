# Acrolium patch record

This directory is based on `rquickjs` commit `c0bef90967bd91fbe12ce882b81d280db94843d0`; its `sys/quickjs` source is QuickJS-NG commit `6d46d07d04041b40f4f49eaa7fdebe44c314c699` (0.17.0). The upstream `LICENSE` files are retained.

## Set-like size conversion

`sys/quickjs/quickjs.c` now checks `trunc(d) < 0` in `js_setlike_get_props`. ECMA-262 applies `ToIntegerOrInfinity` before testing whether a generic set-like object's reported size is negative. A value between -1 and 0 therefore becomes negative zero and is valid. The prior direct `d < 0` check rejected it. `sys/quickjs/tests/test_builtin.js` adds `-0.5` to the existing legal-size cases, and Acrolium's `acro-script` wrapper test verifies the same behavior through `ScriptRuntime`.

When updating either upstream revision, reapply and revalidate this patch against the new implementation. Keep the C-runner regression and Rust-wrapper regression aligned.

## `Array.fromAsync` iterator close timing

`sys/quickjs/builtin-array-fromasync.js` no longer closes its iterator in an unconditional `finally`. It lets errors from `next()` and normal `done` completion propagate without calling `return()`. On mapper or element-creation abrupt completion, it awaits asynchronous `return()` and preserves the original error. When a synchronous iterator yields a rejected promise, it invokes synchronous `return()` without awaiting its result and preserves the yielded rejection, as required by Async-from-Sync Iterator continuation. The built-in uses the engine's captured `call` helper for close/mapping invocation. Rust `ScriptRuntime` regressions cover async `next()` rejection without close, normal completion without close, awaited mapper close despite a shadowed `return.call`, and synchronous yielded-value rejection while `return()` returns a pending promise. Recheck this behavior against ECMA-262 when rebasing the QuickJS-NG source.
