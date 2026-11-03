# Native HTML render evidence

The checked-in native evidence was captured locally on macOS 14.7.1, arm64, Apple M1 Pro using WGPU's Metal backend. One renderer produced ten canonical captures at backing scale factor 2; metadata reports CSS viewport sizes in logical pixels.

Reproduce the current baselines with `./scripts/native-render-smoke.sh`. The script writes PPM frames, JSON metadata and PNG previews under `target/native-captures/`, validates decoded pixels/counters, and compares generated RGB pixels with the checked-in PNG baselines. PNG compression bytes are not the visual contract. Ordinary smoke runs must leave tracked evidence unchanged; intentional regeneration uses the explicit update mode and requires semantic review of every changed frame.

## Captures

| Frame | Logical viewport | Physical capture | Scene generation | Recorded uploaded bytes | Recorded GPU capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| `basic-800x600` | 800×600 | 1600×1200 | 2 | 58,228 | 11,907,344 B |
| `basic-320x480` | 320×480 | 640×960 | 3 | 29,040 | 6,684,944 B |
| `basic-1000x600` | 1000×600 | 2000×1200 | 4 | 29,040 | 13,827,344 B |
| `tall-top-320x480` | 320×480 | 640×960 | 5 | 324,914 | 7,181,008 B |
| `tall-scrolled-320x480` | 320×480 | 640×960 | 5 | 16 | 7,181,008 B |
| `lists-400x500` | 400×500 | 800×1000 | 6 | 23,888 | 7,923,408 B |
| `links-420x520` | 420×520 | 840×1040 | 7 | 35,960 | 8,217,808 B |
| `images-440x540` | 440×540 | 880×1080 | 8 | 41,100 | 8,529,104 B |
| `author-css-500x520` | 500×520 | 1000×1040 | 9 | 130,112 | 8,516,576 B |
| `opacity-groups-121x80` | 121×80 | 242×160 | 27 | 2,880 | 4,821,712 B |

These numbers belong to the recorded run that generated the evidence. They are observations, not benchmark thresholds. Later source changes require a new successful run before the same values or pixels can be claimed for that later head.

The native smoke shares renderer resources across captures. The CJK link fixture loads one 23,278,008-byte fallback face within the 32 MiB fallback-face limit, so later-frame metadata can include that retained face and cumulative shaping-cache activity even when a later screenshot is otherwise unchanged.

The recorded tall fixture has 872.615 logical pixels of content in the captured Unicode-line-planning baseline. Its scrolled capture uses a 120-pixel logical offset, keeps the same scene generation and uploads only the 16-byte transform. The recorded smoke also exercises an unchanged redraw with zero upload work.

## Text, bidi and inline evidence

The captured baseline includes the shared line-baseline/half-leading and Unicode 15.0 cluster-safe line-planning transition documented in [inline baseline evidence](../inline-baseline-contract.md) and [Unicode line-break evidence](../unicode-line-break-boundaries.md). Layout retains shaped glyph IDs, byte clusters, advances/offsets, face identity and bidi direction through `acro-text`; paint carries an absolute baseline to the renderer. The shaping/fallback caches remain explicitly bounded.

PR #10 later extends the platform-neutral inline model beyond those captured pixels: decorated inline images can include horizontal margins, padding and solid borders and support `vertical-align: baseline|top|bottom`; supported non-replaced inline wrappers can emit wrapped background/border fragments. Those later behaviors are covered by CPU layout/paint evidence in [inline formatting evidence](../inline-formatting.md), **not** by the checked-in native PNGs. Broader vertical alignment, inline relative positioning, full CSS Text white-space, selection/caret geometry, bidi mirroring and color glyphs remain unsupported.

## Images and page-resource ownership

The checked-in image baseline exercises retained decoded PNG/JPEG resources, intrinsic sizing/aspect ratio and failed-image alternate text. The decoder remains a synchronous local/in-memory API under bounded encoded/dimension/decoded limits.

PR #10 adds `acro-engine::PageResourceOwner` above that decoder. It accepts bytes already obtained by a caller, applies per-navigation request/encoded-byte/decode-lease bounds, exposes jobs to an external executor, rejects stale completions and publishes immutable CPU image snapshots. It does **not** implement URL resolution, network fetch, response MIME policy, a worker pool/event loop, animation or responsive sources. Therefore older wording that “page-resource lifecycle is absent” no longer describes the current engine, while no browser-level asynchronous-loading claim is made.

Decoded pixel backing and source-name `Arc<str>` payloads are shared across immutable snapshots; old snapshots retained by scenes still own separate source-index/hash-table storage and decoded resources outside the page owner's current snapshot budget. Renderer-owned GPU image copies remain a separate bounded owner.

## CSS/layout evidence boundary

The captured author-CSS frame documents embedded stylesheet/inline-style behavior, inheritance, specificity/source order, display, dimensions/padding/margins, canvas-background propagation and block overflow clipping. Its current baseline also captures bounded `uppercase full-width`, `lowercase full-width` and `lowercase full-size-kana` text-transform samples; see [CSS text-transform evidence](../css-text-transform.md). Its overflow-hidden fixture adds one draw call as clip transitions split batching; the native pixel comparison and CPU contracts are recorded in [CSS overflow clipping evidence](../css-overflow-clipping.md). Later CPU-only PR #10 additions include solid borders, definite width percentages, sparse table `colspan`, wrapped inline fragments and active-formatting parser recovery. The native images must not be used as proof of those later additions without a fresh run.

The current basic fixture adds two links positioned in a limited single-line row Flexbox layout. Compared with the earlier `basic-800x600` baseline, only that row and the following content change; the visual comparison recorded 9,129 changed pixels out of 1,920,000 (0.4755%) at 1600×1200. The expected row addition moves following text down by 36 CSS pixels. The current native smoke was rerun after that comparison and all ten frames matched their checked-in RGB baselines.

The `opacity-groups-121x80` fixture keeps the zero-opacity red parent, linked blue child and outline ahead of a visible green sibling, then overlaps nested 0.5-opacity groups over that sibling using translucent blue content. Native pixel assertions preserve the hidden-content checks and distinguish single group compositing from applying opacity to each draw. Metadata confirms the hidden link remains in scene hit regions, hidden text is skipped before GPU preparation, the two visible groups require two retained targets, and both group outlines are composited. The capture itself does not exercise activation. `acro-engine::tests::opacity_zero_parent_keeps_descendant_link_pointer_activation` verifies controller-level pointer activation; interactive-demo tests verify synthetic pointer navigation and Enter navigation through the correlated keydown result, including cancellation. Physical native pointer and keyboard activation remain unverified.

## Runtime/resource accounting

Per-frame metadata records parse/style/layout/paint CPU durations and output counts. Renderer metadata records scene rebuild time; renderer-side shaped-glyph lookup/raster/quad time; glyph rasterization; glyph-atlas used/dirty/upload bytes and upload regions; shaping-cache hits/misses; fallback-face retained bytes; scene/text resource sizes; vertex scratch/buffer use; capture-target capacity; image texture bytes; draw calls; queue submissions; and renderer-accounted GPU capacity.

New glyph atlas content is uploaded as bounded dirty row regions rather than retransferring the full used rectangle. Warm identical rebuilds should report zero dirty/uploaded atlas bytes. These are queue-write payload metrics, not GPU execution time.

Normal non-capture frames render directly to the surface and release any full-size capture target. Capture frames allocate the offscreen target needed for deterministic readback/presentation. `trim_memory()` releases the documented CPU atlas/glyph/shaping/fallback/image caches while retaining the fixed GPU glyph-atlas texture. The recorded same-size reload loop showed bounded stable selected capacities; it is not process RSS, allocator, driver-memory or live-window lifecycle evidence.

## Historical visual comparisons

Historical reports under this directory explain intentional transitions such as shaped text, emphasis, scrolling, list markers, link styling, image sizing and initial author CSS. They should not be interpreted as descriptions of every capability at the current source head. Generated exploratory diff products normally belong under `target/`; check in only canonical baselines and compact decision evidence.

## Current verification boundary

The checked-in run establishes the ten listed macOS frames, decoded-RGB baselines and renderer invariants **at the commit(s) that produced that evidence**. Separate deterministic tests establish later parser/style/layout/resource/accounting contracts.

PR #10 did not obtain fresh current-head native evidence. `/usr/bin/open` returned LaunchServices `NSOSStatusErrorDomain -10822`; a direct example execution then failed to complete the capture loop after a HIServices connection problem and was interrupted. No PR #10 border/inline/percentage/resource/profile pixel result is claimed.

For the later navigation-controller continuation, the same LaunchServices error reproduced under the command sandbox. Running `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` with normal host GUI access passed all nine baselines at `40d0183`, with tracked evidence unchanged. See [the exact launch-recovery record](../native-render-launch.md). This run supersedes the earlier claim that the continuation had no current-head pixel check; it does not establish live demo input behavior.

The native evidence does not establish full HTML/CSS/text compatibility, browser/network image loading, selection/editing, complete inline formatting, pointer-driven navigation, real device-wheel direction, display-scale transitions, repeated window open/close memory behavior, process RSS, GPU time, idle CPU, accessibility/IME completeness or Windows/Linux runtime behavior. PR #13 reran the renderer's nine canonical pixel checks successfully, correcting a historically stale total draw-call assertion (6 on both merged `main` and PR #13, with 2 image draw calls). The separate persistent demo launched but real pointer/key/clipboard actions were not exercised because the UI automation bridge timed out. CPU event replay and renderer pixels do not establish interactive native behavior.

If the generated `.app` fails through LaunchServices, record the exact host/sandbox context and rerun the app-bundle smoke with normal host GUI access where available. Record direct executable results separately; they are not equivalent to a successful app-bundle launch. Never regenerate canonical frames merely to hide an unexplained current-head difference.
