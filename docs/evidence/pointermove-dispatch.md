# Pointermove dispatch benchmark evidence

## Scope

The `pointermove` benchmark dispatches trusted events through one active `ScriptRuntime` to a bubbling listener on the fixture body. The listener reads `clientX` and writes a global JavaScript number. Each sample warms the runtime with 1,000 events, then measures 50,000 dispatches using the optimized bench profile. No document mutation or worker snapshot is requested by the listener.

## Measurements

On macOS 14.7.1 arm64 with Rust 1.95.0, three serial runs measured:

| Run | Events | Elapsed | Nanoseconds per event |
| --- | ---: | ---: | ---: |
| 1 | 50,000 | 393,362,125 ns | 7,867 |
| 2 | 50,000 | 399,134,000 ns | 7,982 |
| 3 | 50,000 | 396,903,083 ns | 7,938 |

The median was 7,938 ns per event, with a 7,867–7,982 ns range.

## Limits

This measures QuickJS event creation, target-to-body bubbling and one JavaScript callback on the runtime owner. It excludes active-scene hit testing, task-queue admission/coalescing, worker scheduling, microtask pumping, document snapshots, style/layout/paint, native event delivery and UI latency. The benchmark has no before-state comparison and does not establish a speedup or native responsiveness. It characterizes only the bounded runtime dispatch path.

Run with:

```sh
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo bench -p acro-script --bench pointermove
```
