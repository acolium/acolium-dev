# HTML table layout subset

## Contract

Layout treats recovered HTML `<table>`, `<tr>`, `<td>` and `<th>` structure as a row/column algorithm separate from parser tree recovery. A table uses the content width assigned by the existing block sizing path. The largest visible row's total direct-cell `colspan` determines the number of equal-width columns; cells occupy columns in DOM order. Each `colspan` follows the HTML integer parsing behavior, defaults to one for invalid or zero values, and clamps values above 1,000 to 1,000 as specified by the [HTML Standard](https://html.spec.whatwg.org/multipage/tables.html#attr-tdth-colspan). Every cell in a row starts at the row's top, and the row advances by the tallest used cell height. Cell text and images use the existing layout code within the cell's padded content width. The user-agent style makes tables block-level and makes headers centered and bold.

Layout builds one row-range record per visible row and one column-interval record per visible cell. It stores spans sparsely rather than allocating one slot for every covered column. Both vectors live in the current layout pass/table context; `LayoutOutput::peak_table_grid_capacity_bytes` reports their maximum simultaneously retained buffer capacity, excluding vector headers, allocator metadata, DOM storage, and output fragments. `rowspan` remains unsupported because it requires row-group occupancy plus a defined way to distribute a spanning cell's used height across future rows.

This implementation follows the structural distinction between table rows, columns and cells described in [CSS 2.2, Tables](https://www.w3.org/TR/CSS22/tables.html), while implementing only the contract above. It is not a claim of CSS table formatting conformance.

## Deliberate limits

The implementation supports bounded `colspan` placement but does not support `rowspan`, `col`/`colgroup` sizing, intrinsic auto table sizing, borders or border spacing/collapse, CSS `display: table*` mappings, CSS table wrapper/caption placement, row-group styles/backgrounds, or table-specific direction and background rules. Columns divide equally; cell minimum-content and percentage sizing do not participate. Captions follow their DOM position through ordinary block flow. Table layout changes do not change parser recovery behavior.

## Deterministic coverage

`tests/fixtures/table-layout.html` exercises `thead`/`tbody`, two columns, equal x placement, header centering and weight, a wrapped cell that determines row height, a nested table, and following content at the table's bottom edge. `tests/fixtures/table-spans.html` exercises mixed spans, shorter and wider rows, hidden cells, nested-table isolation, wrapping inside a spanning cell, malformed/zero values, a leading plus sign, and following flow. A test-generated 4,096-digit span verifies clamping without per-column allocation. The tests are `html_table_rows_share_columns_and_use_the_tallest_cell_height` and `html_table_colspans_use_bounded_sparse_grid_placements` in `crates/acro-layout/src/lib.rs`.

## Synthetic timing

Command: `CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout`.

The benchmark builds and styles each table before timing layout. It warms each case twice and takes seven samples; each sample averages 16, 16, 6 and 1 layouts for 16, 64, 256 and 1,024 cells respectively. The listed result is the median sample. Text is measured by a deterministic character-count measurer. The comparison below is one pre-change run at `d88bf97` and one post-change run on macOS 14.7.1 arm64. Timing is observational only. The capacity metric covers the row/cell vector buffers and excludes vector headers, allocator overhead, font shaping, RSS, and general site behavior.

| Rows × cells | Cell colspan | Source bytes | Text fragments | Box fragments | Grid buffer capacity bytes | Before µs/layout | After µs/layout |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 4 × 4 | 1 | 898 | 96 | 19 | 448 | 75.322 | 74.817 |
| 16 × 4 | 1 | 3,382 | 384 | 67 | 1,792 | 299.955 | 302.260 |
| 64 × 4 | 1 | 13,414 | 1,536 | 259 | 7,168 | 1,191.201 | 1,195.861 |
| 256 × 4 | 1 | 54,166 | 6,144 | 1,027 | 28,672 | 4,809.875 | 4,886.375 |
| 64 × 4 | 250 | 16,998 | 1,536 | 259 | 7,168 | — | 1,201.812 |
| 2 × 2 | 1,000 | 352 | 24 | 7 | 160 | — | 18.942 |

The comparison cases use byte-identical source before and after. Their observed timings vary by roughly −0.7% to +1.6%; treat that spread as noise from single local runs, not a regression or speedup claim. At 64 × 4, increasing each cell's span to 250 expands the table to 1,000 columns without increasing row/cell buffer capacity over the same 256-cell shape. The 2 × 2 maximum-span case stores 160 bytes of row/cell buffers while covering 2,000 columns. These values describe only the synthetic workload and machine above; they are not thresholds or broad-site claims.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-layout html_table_rows_share_columns_and_use_the_tallest_cell_height -- --nocapture` passed (1 test).
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout html_table_colspans_use_bounded_sparse_grid_placements -- --nocapture` passed (1 test), including a 4,096-digit attribute string.
- `CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench table_layout` completed and emitted the measurements above.
- After the table fixture and parser corpus changes, `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed for the workspace, Clippy, documentation and no-hosted-CI assertion. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that the trace matches its fixture; `cargo fmt --all -- --check` and `git diff --check` passed.
- Native capture was not used as evidence for this fixture. The current macOS native launcher failed earlier in the session at LaunchServices with `NSOSStatusErrorDomain -10822`; direct-binary capture hung before producing a capture and was interrupted. This environment failure does not establish native table rendering.
