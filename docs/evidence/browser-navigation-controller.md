# Browser navigation controller evidence

Commit `40d0183` adds `acro-browser::NavigationController<Location>` as a platform-neutral owner of one tab's bounded history and active load generation. History is capped at 16 entries by default; redirects replace the current pending entry; navigation, Back, Forward and Reload start new generations; Stop invalidates an in-flight generation; and stale completion/failure callbacks are rejected. The fixture demo uses this controller and maps Command+[ to Back, Command+] to Forward and Command+R to Reload.

The controller has seven unit tests for redirect replacement, Back/Forward, branch truncation, history eviction and limit validation, Reload, failure state, Stop and stale completion rejection. The macOS platform adapter has four tests, including key mapping and physical-to-logical pointer conversion. The interactive demo replay has 17 tests.

## Verification

At `40d0183` the following checks passed:

- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh`
- `CARGO_NET_OFFLINE=true cargo test -p acro-browser` — 7 tests passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --lib` — 4 tests passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-platform-macos --example interactive_demo` — 17 tests passed.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` — deterministic trace matched.
- `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` — nine pixel baselines matched when launched outside the command sandbox; see [launch recovery](native-render-launch.md).
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

This is navigation state and keyboard-control scaffolding for the existing two-route fixture demo. It does not add address-bar UI, typed URL resolution, a network loader or a Stop control in the demo. The user-reported touchpad click and text-selection problem remains unverified: the app bundle open command returned successfully, but the available CUA bridge timed out attaching to the interactive window and its app inventory. CPU event replay does not establish real native input behavior.
