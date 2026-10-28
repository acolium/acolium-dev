# Browser navigation controller evidence

Commit `40d0183` adds `acro-browser::NavigationController<Location>` as a platform-neutral owner of one tab's bounded history and active load generation. History is capped at 16 entries by default; redirects replace the current pending entry; navigation, Back, Forward and Reload start new generations; Stop invalidates an in-flight generation; and stale completion/failure callbacks are rejected. The fixture demo uses this controller and maps Command+[ to Back, Command+] to Forward and Command+R to Reload.

The author recorded seven passing controller tests at `40d0183` covering redirect replacement, Back/Forward, branching, eviction, Reload, failure, Stop and stale completion. Review commit `300a22d` adds an eighth test with two concurrent controllers: previously their per-tab counters began at the same value, so a foreign callback delivered to the wrong loading tab could pass a generation equality test. Load tokens now contain a process-unique controller owner identity (assigned once via relaxed atomic) and a per-tab checked sequence. On a 64-bit target the token grows from 8 to 16 bytes; no per-navigation heap allocation or event-hot-path lookup is introduced, though one-tab controller state grows by one word. Owner or sequence exhaustion panics rather than silently aliasing. The review code/test **has not been compiled or executed**. The adapter had four passing tests and the fixture demo 17 at the author head.

## Verification

At `40d0183` the following checks passed:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`
- `CARGO_NET_OFFLINE=true cargo test -p acro-browser` — 7 tests passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib` — 4 tests passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo` — 17 tests passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — nine pixel baselines matched when launched outside the command sandbox; see [launch recovery](native-render-launch.md).
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

The controller remains a platform-neutral one-tab history and load-generation primitive; its generic location type is not automatically URL-bounded. The interactive demo still uses its fixture navigator for the two local routes. A separate HTTPS path accepts credential-free NavigationUrl values up to 8 KiB, uses the macOS URLSession transport and MainDocumentLoader, and renders a successful response as static HTML. It does not add external-page history or link navigation, and Back from external mode restores the saved fixture state. The transport rejects redirects and uses platform TLS trust, but NavigationUrl itself does not restrict host addresses or authorize destinations. The user-reported touchpad click and text-selection problem remains unverified: the app bundle open command succeeded, but the available CUA bridge timed out attaching to the interactive window. CPU event replay does not establish real native input behavior.
