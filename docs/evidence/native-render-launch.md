# Native renderer launch recovery

## Result at navigation-controller commit `40d0183`

The native renderer smoke completed successfully on the available macOS/Apple Silicon host when run outside the Codex command sandbox:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

`/usr/bin/open -n -W` launched the generated `target/Acrolium.app`; all nine canonical RGB baselines matched and the validator reported that tracked evidence was unchanged. The smoke also completed its renderer/resource assertions. No baseline was regenerated.

In the same work session, invoking the smoke under the default command sandbox failed before app launch when LaunchServices returned `NSOSStatusErrorDomain Code=-10822 (kLSServerCommunicationErr)`. Running the command with normal host GUI access succeeded. This A/B result identifies the failure as sandboxed LaunchServices access for this host, not a renderer failure. No change to the app bundle or smoke script was needed. Do not use direct executable launch as a fallback: prior attempts logged a HIServices connection failure and did not finish capture.

This verifies the renderer and exact pixels at `40d0183`. It does not verify real pointer, touchpad, keyboard, clipboard or text-selection input in the separate interactive demo.

## Reconfirmation after PR #16 merged — 2026-10-21

On macOS 14.7.1 with Rust 1.95.0, the same offline command was run outside the command sandbox from branch base `dc5cdff73358f8281a0dc27b26b8ae257b0c3007`:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

It exited successfully, matched all nine canonical RGB baselines, and reported tracked evidence unchanged. The renderer files and baselines were not modified by the following formatting and macOS input-state commits. Sandboxed LaunchServices access can still fail with `-10822`; normal host GUI access is required for this smoke on this host. This run remains renderer-only evidence and does not cover interactive-demo input.

## Reconfirmation after PR #17 merged — 2026-10-21

At merged `main` commit `774aab31940836cc9bd12b57bf39881d5a57a4c4`, on macOS 14.7.1 arm64 with Rust 1.95.0, the following command was run outside the command sandbox:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

LaunchServices opened the generated app and the command exited successfully. The smoke matched all nine canonical RGB baselines, its run status reported success with nine captures, and the validator reported tracked evidence unchanged. The `-10822` failure did not recur with normal host GUI access, so no renderer, bundle or smoke-script change was justified. This remains renderer-only evidence; the separate interactive demo's real input path is still unverified.
