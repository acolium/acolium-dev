# Inline baseline metrics contract

`ShapedText` now retains ascent and descent as backend-neutral CSS-pixel distances from the
baseline. The native shaper measures them from each font face; a shaped result that contains
fallback faces keeps the greatest ascent and descent across those faces. The existing natural
line-height calculation is unchanged.

The retained record grows from 32 to 40 bytes on the current 64-bit target: its existing 24-byte
`Vec` header and two `f32` values gain two more `f32` values. That is an 8-byte increase per
shaped record, or 32 KiB across 4,096 cache records. The shaping-cache `retained_bytes` statistic
continues to count source and glyph payload only, so it does not include this metadata or other
record/vector allocation overhead. Scenes can also retain shaped records after cache eviction;
the cache limit is not a page-wide text-memory limit.

Layout tests retain metrics for same-line fragments with different font sizes, weight and style.
The fallback shaping test mixes a primary-font glyph with an installed fallback glyph and checks
that the aggregate metrics remain finite and positive. Source byte clusters remain available in
the same shaped records.

This change only exposes the geometry contract. Layout still vertically centers glyph bounds in
each used line-height, and the macOS renderer still computes a baseline per font run. Shared-line
baseline alignment and a native pixel comparison are deferred until the native capture path works;
no visual baseline was changed as part of this contract.

Verification performed for this contract:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-text -p acro-layout -p acro-gpu-wgpu
```

The command passed all 50 unit tests. `native-render-smoke.sh` was attempted separately, but its
application launch failed with LaunchServices `NSOSStatusErrorDomain -10822`; no fresh native
capture was produced.
