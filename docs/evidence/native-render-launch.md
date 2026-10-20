# Native renderer launch recovery

## Result at navigation-controller commit `40d0183`

The native renderer smoke completed successfully on the available macOS/Apple Silicon host when run outside the Codex command sandbox:

```sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
```

`/usr/bin/open -n -W` launched the generated `target/Acrolium.app`; all nine canonical RGB baselines matched and the validator reported that tracked evidence was unchanged. The smoke also completed its renderer/resource assertions. No baseline was regenerated.

In the same work session, invoking the smoke under the default command sandbox failed before app launch when LaunchServices returned `NSOSStatusErrorDomain Code=-10822 (kLSServerCommunicationErr)`. Running the command with normal host GUI access succeeded. This A/B result identifies the failure as sandboxed LaunchServices access for this host, not a renderer failure. No change to the app bundle or smoke script was needed. Do not use direct executable launch as a fallback: prior attempts logged a HIServices connection failure and did not finish capture.

This verifies the renderer and exact pixels at `40d0183`. It does not verify real pointer, touchpad, keyboard, clipboard or text-selection input in the separate interactive demo.
