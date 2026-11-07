#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
./scripts/assert-no-ci.sh

actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-render-smoke.XXXXXX")
absolute_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-absolute-position-render-smoke.XXXXXX")
fixed_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-fixed-position-render-smoke.XXXXXX")
gap_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-flex-gap-render-smoke.XXXXXX")
textarea_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-textarea-render-smoke.XXXXXX")
word_spacing_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-word-spacing-render-smoke.XXXXXX")
letter_spacing_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-letter-spacing-render-smoke.XXXXXX")
viewport_sizing_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-viewport-sizing-render-smoke.XXXXXX")
viewport_calc_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-viewport-calc-render-smoke.XXXXXX")
font_size_rem_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-size-rem-render-smoke.XXXXXX")
rem_spacing_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-rem-spacing-render-smoke.XXXXXX")
em_spacing_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-em-spacing-render-smoke.XXXXXX")
font_relative_border_widths_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-border-widths-render-smoke.XXXXXX")
font_relative_border_radii_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-border-radii-render-smoke.XXXXXX")
font_relative_border_radius_calculations_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-border-radius-calculations-render-smoke.XXXXXX")
font_relative_flex_gaps_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-flex-gaps-render-smoke.XXXXXX")
font_relative_flex_gap_calculations_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-flex-gap-calculations-render-smoke.XXXXXX")
font_relative_line_height_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-line-height-render-smoke.XXXXXX")
font_relative_line_height_calc_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-line-height-calc-render-smoke.XXXXXX")
font_relative_outline_calculations_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-outline-calculations-render-smoke.XXXXXX")
font_relative_text_indent_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-text-indent-render-smoke.XXXXXX")
font_relative_tab_size_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-tab-size-render-smoke.XXXXXX")
font_relative_word_spacing_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-font-relative-word-spacing-render-smoke.XXXXXX")
trap 'rm -f "$actual" "$absolute_actual" "$fixed_actual" "$gap_actual" "$textarea_actual" "$word_spacing_actual" "$letter_spacing_actual" "$viewport_sizing_actual" "$viewport_calc_actual" "$font_size_rem_actual" "$rem_spacing_actual" "$em_spacing_actual" "$font_relative_border_widths_actual" "$font_relative_border_radii_actual" "$font_relative_border_radius_calculations_actual" "$font_relative_flex_gaps_actual" "$font_relative_flex_gap_calculations_actual" "$font_relative_line_height_actual" "$font_relative_line_height_calc_actual" "$font_relative_outline_calculations_actual" "$font_relative_text_indent_actual" "$font_relative_tab_size_actual" "$font_relative_word_spacing_actual"' EXIT HUP INT TERM
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/basic.html --dump >"$actual"
diff -u tests/fixtures/basic.trace "$actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/absolute-position.html --dump >"$absolute_actual"
diff -u tests/fixtures/absolute-position.trace "$absolute_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/fixed-position.html --dump >"$fixed_actual"
diff -u tests/fixtures/fixed-position.trace "$fixed_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/flex-gap-percent.html --dump >"$gap_actual"
diff -u tests/fixtures/flex-gap-percent.trace "$gap_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/textarea.html --dump >"$textarea_actual"
diff -u tests/fixtures/textarea.trace "$textarea_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/word-spacing.html --dump >"$word_spacing_actual"
diff -u tests/fixtures/word-spacing.trace "$word_spacing_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/letter-spacing.html --dump >"$letter_spacing_actual"
diff -u tests/fixtures/letter-spacing.trace "$letter_spacing_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/viewport-sizing.html --dump >"$viewport_sizing_actual"
diff -u tests/fixtures/viewport-sizing.trace "$viewport_sizing_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/viewport-calc-sizing.html --dump >"$viewport_calc_actual"
diff -u tests/fixtures/viewport-calc-sizing.trace "$viewport_calc_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-size-rem.html --dump >"$font_size_rem_actual"
diff -u tests/fixtures/font-size-rem.trace "$font_size_rem_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/rem-spacing.html --dump >"$rem_spacing_actual"
diff -u tests/fixtures/rem-spacing.trace "$rem_spacing_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/em-spacing.html --dump >"$em_spacing_actual"
diff -u tests/fixtures/em-spacing.trace "$em_spacing_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-border-widths.html --dump >"$font_relative_border_widths_actual"
diff -u tests/fixtures/font-relative-border-widths.trace "$font_relative_border_widths_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-border-radii.html --dump >"$font_relative_border_radii_actual"
diff -u tests/fixtures/font-relative-border-radii.trace "$font_relative_border_radii_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-border-radius-calculations.html --dump >"$font_relative_border_radius_calculations_actual"
diff -u tests/fixtures/font-relative-border-radius-calculations.trace "$font_relative_border_radius_calculations_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-flex-gaps.html --dump >"$font_relative_flex_gaps_actual"
diff -u tests/fixtures/font-relative-flex-gaps.trace "$font_relative_flex_gaps_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-flex-gap-calculations.html --dump >"$font_relative_flex_gap_calculations_actual"
diff -u tests/fixtures/font-relative-flex-gap-calculations.trace "$font_relative_flex_gap_calculations_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-line-height.html --dump >"$font_relative_line_height_actual"
diff -u tests/fixtures/font-relative-line-height.trace "$font_relative_line_height_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-line-height-calc.html --dump >"$font_relative_line_height_calc_actual"
diff -u tests/fixtures/font-relative-line-height-calc.trace "$font_relative_line_height_calc_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-outline-calculations.html --dump >"$font_relative_outline_calculations_actual"
diff -u tests/fixtures/font-relative-outline-calculations.trace "$font_relative_outline_calculations_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-text-indent.html --dump >"$font_relative_text_indent_actual"
diff -u tests/fixtures/font-relative-text-indent.trace "$font_relative_text_indent_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-tab-size.html --dump >"$font_relative_tab_size_actual"
diff -u tests/fixtures/font-relative-tab-size.trace "$font_relative_tab_size_actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/font-relative-word-spacing.html --dump >"$font_relative_word_spacing_actual"
diff -u tests/fixtures/font-relative-word-spacing.trace "$font_relative_word_spacing_actual"
printf 'render traces match fixtures\n'
