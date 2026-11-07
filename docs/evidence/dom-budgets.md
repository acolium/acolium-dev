# DOM aggregate budget evidence

## Contract

`Document::new` and `acro_html::parse` use logical maxima of 65,536 arena nodes, 65,536 total attributes and 8 MiB of UTF-8 tag-name, attribute and text payload. Detached nodes count because the arena does not reclaim IDs. One text-node replacement remains limited to 1 MiB. `Document::with_limits` and `parse_with_limits` let callers choose lower caps; values above the maxima and node capacities below the document root are rejected.

Each node or attribute mutation computes the next aggregate totals before it changes the arena, payloads or mutation revision. DOM failures return typed `DomError` values; the parser wraps them with the source byte offset. Mutation checks use maintained counters and do not scan the arena. `memory_stats()` remains an accounting observation and scans capacities/payloads; it does not enforce the limits.

The limits count logical payload and records only. They exclude parser source/token scratch, allocator metadata, vector spare capacity, platform/runtime memory and process RSS. They do not form a complete untrusted-input memory boundary.

## Boundary observations

The exact-limit DOM regression creates three nodes, one attribute and seven UTF-8 payload bytes. `Document::memory_stats()` reports those same values. Separate tests reject a third node after the root and one detached element, reject limits above any default maximum, reject a second document attribute across elements, and reject text/attribute replacements that would exceed the aggregate payload. Each rejection preserves the node count, prior values and mutation revision.

The parser regression parses `<p>ab` at its exact 6-node, 0-attribute and 15-byte limits. Reducing the payload cap to 14 returns `StringPayloadLimitExceeded` at byte offset 3. Parsing `<p x='y'>z` at one attribute and 16 payload bytes succeeds; reducing the attribute cap to zero returns `AttributeLimitExceeded` at byte offset 0.

The checked-in `tests/fixtures/*.html` set contains 9,475 source bytes total, and its largest file is 1,763 bytes. Parser stress tests include 2,048 whitespace runs, 256 fostered runs, 128 whitespace/fostered runs and 32 distinct formatting entries. These inputs fit the default limits; their source sizes are context for the defaults, not a representative-web guarantee.

## Verification

`CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-dom -p acro-html --locked` passed the DOM and HTML parser unit suites. `./scripts/check-local.sh`, render smoke, formatting and no-hosted-CI checks are recorded in the current handover after they run on the final source state.
