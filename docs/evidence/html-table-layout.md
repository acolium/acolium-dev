# HTML table layout subset

## Contract

Layout treats recovered HTML `<table>`, `<tr>`, `<td>` and `<th>` structure as a row/column algorithm separate from parser tree recovery. A table uses the content width assigned by the existing block sizing path. The widest visible row determines the number of equal-width columns; cells occupy columns in DOM order. Every cell in a row starts at the row's top, and the row advances by the tallest used cell height. Cell text and images use the existing layout code within the cell's padded content width. The user-agent style makes tables block-level and makes headers centered and bold.

This implementation follows the structural distinction between table rows, columns and cells described in [CSS 2.2, Tables](https://www.w3.org/TR/CSS22/tables.html), while implementing only the contract above. It is not a claim of CSS table formatting conformance.

## Deliberate limits

The implementation does not support `rowspan` or `colspan`, `col`/`colgroup` sizing, intrinsic auto table sizing, borders or border spacing/collapse, CSS `display: table*` mappings, CSS table wrapper/caption placement, row-group styles/backgrounds, or table-specific direction and background rules. Columns divide equally; cell minimum-content and percentage sizing do not participate. Captions follow their DOM position through ordinary block flow. Table layout changes do not change parser recovery behavior.

## Deterministic coverage

`tests/fixtures/table-layout.html` exercises `thead`/`tbody`, two columns, equal x placement, header centering and weight, a wrapped cell that determines row height, a nested table, and following content at the table's bottom edge. The unit test is `html_table_rows_share_columns_and_use_the_tallest_cell_height` in `crates/acro-layout/src/lib.rs`.

## Synthetic timing

Command: `CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout`.

The benchmark builds and styles a fixed-width four-column table before timing layout. It warms each case twice, then takes seven samples; each sample is the average of 16, 16, 6 and 1 layouts for 16, 64, 256 and 1,024 cells respectively. The listed result is the median sample. Text is measured by a deterministic character-count measurer. This is one local run on Darwin 23.6.0 arm64; CPU model lookup was denied by the environment. It does not measure font shaping, allocations, retained capacities, RSS, or general site behavior.

| Rows × columns | Source bytes | Text fragments | Box fragments | Median µs/layout |
|---:|---:|---:|---:|---:|
| 4 × 4 | 898 | 96 | 19 | 77.062 |
| 16 × 4 | 3,382 | 384 | 67 | 307.554 |
| 64 × 4 | 13,414 | 1,536 | 259 | 1,218.618 |
| 256 × 4 | 54,166 | 6,144 | 1,027 | 4,889.584 |

These values describe only the synthetic workload and machine above. They are not performance thresholds or a before/after optimization claim.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-layout html_table_rows_share_columns_and_use_the_tallest_cell_height -- --nocapture` passed (1 test).
- `CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout` completed and emitted the measurements above.
- After the table fixture and parser corpus changes, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed for the workspace, Clippy, documentation and no-hosted-CI assertion. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that the trace matches its fixture; `cargo fmt --all -- --check` and `git diff --check` passed.
- Native capture was not used as evidence for this fixture. The current macOS native launcher failed earlier in the session at LaunchServices with `NSOSStatusErrorDomain -10822`; direct-binary capture hung before producing a capture and was interrupted. This environment failure does not establish native table rendering.
