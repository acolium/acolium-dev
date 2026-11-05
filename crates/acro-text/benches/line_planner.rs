use std::hint::black_box;
use std::mem::size_of;
use std::time::Instant;

use acro_text::{
    CssLineBreakMode, LetterSpacingMetric, LineBreakContext, LineBreakMode, LineBreakWritingSystem,
    PlannedTextLine, ShapedClusterMetric, SoftHyphenBreakMode, TextLinePlanScratch, TextLineWidths,
    TextRange, TextWrapMode, WordBreakMode, line_break_opportunities, plan_text_lines,
    plan_text_lines_with_edge_widths_and_modes, plan_text_lines_with_edge_widths_and_wrap_mode,
    plan_text_lines_with_letter_spacing, plan_text_lines_with_scratch,
    plan_text_lines_with_widths_and_css_line_break,
    plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens,
    plan_text_lines_with_widths_and_line_break_mode,
};

const SOURCE_SIZES: [usize; 2] = [4 * 1024, 64 * 1024];
const SAMPLE_COUNT: usize = 7;
const MAX_WIDTH: f32 = 48.0;

struct Fixture {
    name: &'static str,
    source: String,
    clusters: Vec<ShapedClusterMetric>,
}

fn main() {
    println!(
        "mode,case,source_bytes,clusters,opportunities,lines,iterations,median_us,workspace_capacity_lower_bound_bytes,retained_capacity_bytes"
    );
    for source_size in SOURCE_SIZES {
        for fixture in [
            scalar_fixture(
                "latin-prose",
                "The browser paints a page while preserving source order, line boundaries, and deterministic glyph positions. ",
                source_size,
                latin_advance,
            ),
            scalar_fixture(
                "cjk",
                "日本語の文章を狭い幅で折り返しても文字列の順序を保ちます。",
                source_size,
                |_| 1.0,
            ),
            scalar_fixture(
                "mixed-bidi",
                "Acrolium 文本 שלום العربية 123, ",
                source_size,
                latin_advance,
            ),
            grapheme_fixture(source_size),
            scalar_fixture(
                "long-url-token",
                "https://example.com/path/to/a-very-long-resource-name-without-spaces?query=browser&locale=ja#section",
                source_size,
                latin_advance,
            ),
            scalar_fixture(
                "soft-hyphen",
                "readi\u{00ad}ness ",
                source_size,
                soft_hyphen_advance,
            ),
        ] {
            print_measurement(&fixture);
            print_letter_spacing_measurement(&fixture);
        }
        print_preserved_whitespace_measurement(source_size);
        print_overflow_wrap_measurement(source_size);
        print_word_break_measurement(source_size);
        print_line_break_anywhere_measurement(source_size);
        print_language_conditioned_line_break_measurement(source_size);
        print_loose_centered_punctuation_measurement(source_size);
        print_loose_east_asian_prefix_measurement(source_size);
        print_loose_east_asian_suffix_measurement(source_size);
        print_soft_hyphen_measurement(source_size);
        print_manual_soft_hyphen_measurement(source_size);
    }
}

fn latin_advance(character: char) -> f32 {
    match character {
        ' ' => 0.35,
        ',' | '.' | ';' | ':' => 0.3,
        _ => 0.55,
    }
}

fn soft_hyphen_advance(character: char) -> f32 {
    if character == '\u{00ad}' {
        0.0
    } else {
        latin_advance(character)
    }
}

fn scalar_fixture(
    name: &'static str,
    pattern: &str,
    target_bytes: usize,
    advance: fn(char) -> f32,
) -> Fixture {
    let pattern = pattern.chars().collect::<Vec<_>>();
    let mut source = String::with_capacity(target_bytes);
    let mut clusters = Vec::with_capacity(target_bytes);
    let mut index = 0;
    while source.len() < target_bytes {
        let character = pattern[index % pattern.len()];
        let start = source.len();
        source.push(character);
        clusters.push(ShapedClusterMetric {
            range: TextRange {
                start: start as u32,
                len: character.len_utf8() as u32,
            },
            advance: advance(character),
        });
        index += 1;
    }
    Fixture {
        name,
        source,
        clusters,
    }
}

fn grapheme_fixture(target_bytes: usize) -> Fixture {
    let graphemes = ["e\u{301}", "👩\u{200d}💻", "👍🏽", "界", " "];
    let mut source = String::with_capacity(target_bytes);
    let mut clusters = Vec::with_capacity(target_bytes / 2);
    let mut index = 0;
    while source.len() < target_bytes {
        let grapheme = graphemes[index % graphemes.len()];
        let start = source.len();
        source.push_str(grapheme);
        clusters.push(ShapedClusterMetric {
            range: TextRange {
                start: start as u32,
                len: (source.len() - start) as u32,
            },
            advance: if grapheme == " " { 0.35 } else { 1.0 },
        });
        index += 1;
    }
    Fixture {
        name: "combining-emoji",
        source,
        clusters,
    }
}

fn print_measurement(fixture: &Fixture) {
    let opportunities = line_break_opportunities(&fixture.source).count();
    let output = plan_text_lines(&fixture.source, &fixture.clusters, MAX_WIDTH)
        .expect("synthetic clusters cover the source");
    let iterations = if fixture.source.len() < SOURCE_SIZES[1] {
        24
    } else {
        2
    };
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());
    let mut scratch = TextLinePlanScratch::default();
    plan_text_lines_with_scratch(&fixture.source, &fixture.clusters, MAX_WIDTH, &mut scratch)
        .expect("synthetic clusters cover the source");
    let mut convenience_samples = Vec::with_capacity(SAMPLE_COUNT);
    let mut scratch_samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(
                plan_text_lines(
                    black_box(&fixture.source),
                    black_box(&fixture.clusters),
                    black_box(MAX_WIDTH),
                )
                .expect("synthetic clusters cover the source"),
            );
        }
        convenience_samples.push(start.elapsed().as_nanos() as f64 / iterations as f64);

        let start = Instant::now();
        for _ in 0..iterations {
            black_box(
                plan_text_lines_with_scratch(
                    black_box(&fixture.source),
                    black_box(&fixture.clusters),
                    black_box(MAX_WIDTH),
                    black_box(&mut scratch),
                )
                .expect("synthetic clusters cover the source"),
            );
        }
        scratch_samples.push(start.elapsed().as_nanos() as f64 / iterations as f64);
    }
    convenience_samples.sort_by(f64::total_cmp);
    scratch_samples.sort_by(f64::total_cmp);

    print_row(
        "convenience",
        fixture,
        opportunities,
        output.len(),
        iterations,
        convenience_samples[SAMPLE_COUNT / 2] / 1_000.0,
        (
            workspace_capacity_lower_bound_bytes,
            output.capacity() * size_of::<PlannedTextLine>(),
        ),
    );
    print_row(
        "reused-scratch",
        fixture,
        opportunities,
        output.len(),
        iterations,
        scratch_samples[SAMPLE_COUNT / 2] / 1_000.0,
        (
            workspace_capacity_lower_bound_bytes,
            scratch.retained_capacity_bytes(),
        ),
    );
}

fn print_letter_spacing_measurement(fixture: &Fixture) {
    let spacing = fixture
        .clusters
        .windows(2)
        .map(|pair| {
            let start = pair[0].range.start;
            let end = pair[1].range.start + pair[1].range.len;
            LetterSpacingMetric {
                range: TextRange {
                    start,
                    len: end - start,
                },
                advance: 0.1,
            }
        })
        .collect::<Vec<_>>();
    let opportunities = line_break_opportunities(&fixture.source).count();
    let iterations = if fixture.source.len() < SOURCE_SIZES[1] {
        24
    } else {
        2
    };
    let mut scratch = TextLinePlanScratch::default();
    let lines = plan_text_lines_with_letter_spacing(
        &fixture.source,
        &fixture.clusters,
        &spacing,
        None,
        None,
        None,
        MAX_WIDTH,
        TextWrapMode::Wrap,
        WordBreakMode::Normal,
        &mut scratch,
    )
    .expect("synthetic clusters cover the source")
    .len();
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(
                plan_text_lines_with_letter_spacing(
                    black_box(&fixture.source),
                    black_box(&fixture.clusters),
                    black_box(&spacing),
                    None,
                    None,
                    None,
                    black_box(MAX_WIDTH),
                    TextWrapMode::Wrap,
                    WordBreakMode::Normal,
                    black_box(&mut scratch),
                )
                .expect("synthetic clusters cover the source"),
            );
        }
        samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>())
        + spacing.len() * (size_of::<LetterSpacingMetric>() + size_of::<f32>());
    print_row(
        "reused-scratch-letter-spacing",
        fixture,
        opportunities,
        lines,
        iterations,
        samples[SAMPLE_COUNT / 2] / 1_000.0,
        (
            workspace_capacity_lower_bound_bytes,
            scratch.retained_capacity_bytes(),
        ),
    );
}

fn print_overflow_wrap_measurement(target_bytes: usize) {
    let fixture = scalar_fixture("unbreakable-latin", "x", target_bytes, |_| 1.0);
    let opportunities = line_break_opportunities(&fixture.source).count();
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

    for (name, wrap_mode) in [
        ("normal", TextWrapMode::Wrap),
        ("anywhere", TextWrapMode::Anywhere),
    ] {
        let mut output_scratch = TextLinePlanScratch::default();
        let line_count = plan_text_lines_with_edge_widths_and_wrap_mode(
            &fixture.source,
            &fixture.clusters,
            None,
            None,
            None,
            MAX_WIDTH,
            wrap_mode,
            &mut output_scratch,
        )
        .expect("synthetic clusters cover the source")
        .len();
        let mut scratch = TextLinePlanScratch::default();
        plan_text_lines_with_edge_widths_and_wrap_mode(
            &fixture.source,
            &fixture.clusters,
            None,
            None,
            None,
            MAX_WIDTH,
            wrap_mode,
            &mut scratch,
        )
        .expect("synthetic clusters cover the source");

        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let started = Instant::now();
            for _ in 0..iterations {
                black_box(
                    plan_text_lines_with_edge_widths_and_wrap_mode(
                        black_box(&fixture.source),
                        black_box(&fixture.clusters),
                        None,
                        None,
                        None,
                        black_box(MAX_WIDTH),
                        wrap_mode,
                        black_box(&mut scratch),
                    )
                    .expect("synthetic clusters cover the source"),
                );
            }
            samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        let mode = format!("reused-scratch-{name}");
        print_row(
            &mode,
            &fixture,
            opportunities,
            line_count,
            iterations,
            samples[SAMPLE_COUNT / 2] / 1_000.0,
            (
                workspace_capacity_lower_bound_bytes,
                scratch.retained_capacity_bytes(),
            ),
        );
    }
}

fn print_word_break_measurement(target_bytes: usize) {
    let fixtures = [
        scalar_fixture("unbreakable-latin", "x", target_bytes, |_| 1.0),
        scalar_fixture(
            "mixed-cjk-hangul",
            "日本語の文章でHangul한글mixedLatin ",
            target_bytes,
            |_| 1.0,
        ),
    ];
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };

    for fixture in fixtures {
        let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
            * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

        for (name, word_break_mode) in [
            ("normal", WordBreakMode::Normal),
            ("keep-all", WordBreakMode::KeepAll),
            ("break-all", WordBreakMode::BreakAll),
        ] {
            let opportunities = if word_break_mode == WordBreakMode::BreakAll {
                fixture.source.chars().count()
            } else {
                line_break_opportunities(&fixture.source).count()
            };
            let mut output_scratch = TextLinePlanScratch::default();
            let line_count = plan_text_lines_with_edge_widths_and_modes(
                &fixture.source,
                &fixture.clusters,
                None,
                None,
                None,
                MAX_WIDTH,
                TextWrapMode::Wrap,
                word_break_mode,
                &mut output_scratch,
            )
            .expect("synthetic clusters cover the source")
            .len();
            let mut scratch = TextLinePlanScratch::default();
            plan_text_lines_with_edge_widths_and_modes(
                &fixture.source,
                &fixture.clusters,
                None,
                None,
                None,
                MAX_WIDTH,
                TextWrapMode::Wrap,
                word_break_mode,
                &mut scratch,
            )
            .expect("synthetic clusters cover the source");

            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let started = Instant::now();
                for _ in 0..iterations {
                    black_box(
                        plan_text_lines_with_edge_widths_and_modes(
                            black_box(&fixture.source),
                            black_box(&fixture.clusters),
                            None,
                            None,
                            None,
                            black_box(MAX_WIDTH),
                            TextWrapMode::Wrap,
                            word_break_mode,
                            black_box(&mut scratch),
                        )
                        .expect("synthetic clusters cover the source"),
                    );
                }
                samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let mode = format!("reused-scratch-word-break-{name}");
            print_row(
                &mode,
                &fixture,
                opportunities,
                line_count,
                iterations,
                samples[SAMPLE_COUNT / 2] / 1_000.0,
                (
                    workspace_capacity_lower_bound_bytes,
                    scratch.retained_capacity_bytes(),
                ),
            );
        }
    }
}

fn print_line_break_anywhere_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "punctuation-rich",
        "Check /etc paths: (日本語) ‘quoted’ text — and URLs?",
        target_bytes,
        latin_advance,
    );
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

    for (name, line_break_mode) in [
        ("auto", LineBreakMode::Auto),
        ("loose", LineBreakMode::Loose),
        ("anywhere", LineBreakMode::Anywhere),
    ] {
        let opportunities = if line_break_mode == LineBreakMode::Anywhere {
            fixture.source.chars().count()
        } else {
            line_break_opportunities(&fixture.source).count()
        };
        let widths = TextLineWidths::uniform(MAX_WIDTH);
        let mut scratch = TextLinePlanScratch::default();
        let line_count = plan_text_lines_with_widths_and_line_break_mode(
            &fixture.source,
            &fixture.clusters,
            widths,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            line_break_mode,
            &[],
            &mut scratch,
        )
        .expect("synthetic clusters cover the source")
        .len();
        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let started = Instant::now();
            for _ in 0..iterations {
                black_box(
                    plan_text_lines_with_widths_and_line_break_mode(
                        black_box(&fixture.source),
                        black_box(&fixture.clusters),
                        widths,
                        TextWrapMode::Wrap,
                        WordBreakMode::Normal,
                        line_break_mode,
                        &[],
                        black_box(&mut scratch),
                    )
                    .expect("synthetic clusters cover the source"),
                );
            }
            samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        let mode = format!("reused-scratch-line-break-{name}");
        print_row(
            &mode,
            &fixture,
            opportunities,
            line_count,
            iterations,
            samples[SAMPLE_COUNT / 2] / 1_000.0,
            (
                workspace_capacity_lower_bound_bytes,
                scratch.retained_capacity_bytes(),
            ),
        );
    }
}

fn print_language_conditioned_line_break_measurement(target_bytes: usize) {
    let fixture = scalar_fixture("cjk-hyphen-like", "漢〜字゠漢", target_bytes, |_| 1.0);
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let opportunities = line_break_opportunities(&fixture.source).count();
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

    for (name, writing_system) in [
        ("cjk", LineBreakWritingSystem::ChineseOrJapanese),
        ("unknown", LineBreakWritingSystem::Unknown),
    ] {
        let context = LineBreakContext {
            mode: CssLineBreakMode::Normal,
            writing_system,
        };
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            &fixture.source,
            &fixture.clusters,
            TextLineWidths::uniform(MAX_WIDTH),
            context,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .expect("synthetic clusters cover the source")
        .len();
        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let started = Instant::now();
            for _ in 0..iterations {
                black_box(
                    plan_text_lines_with_widths_and_css_line_break(
                        black_box(&fixture.source),
                        black_box(&fixture.clusters),
                        TextLineWidths::uniform(MAX_WIDTH),
                        context,
                        TextWrapMode::Wrap,
                        WordBreakMode::Normal,
                        &[],
                        black_box(&mut scratch),
                    )
                    .expect("synthetic clusters cover the source"),
                );
            }
            samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        let mode = format!("reused-scratch-line-break-normal-{name}");
        print_row(
            &mode,
            &fixture,
            opportunities,
            lines,
            iterations,
            samples[SAMPLE_COUNT / 2] / 1_000.0,
            (
                workspace_capacity_lower_bound_bytes,
                scratch.retained_capacity_bytes(),
            ),
        );
    }
}

fn print_loose_centered_punctuation_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "loose-centered-punctuation-set",
        "漢・字漢：字漢；字漢･字漢‼字漢⁇字漢⁈字漢⁉字漢！字漢？字",
        target_bytes,
        |_| 1.0,
    );
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let baseline_opportunities = line_break_opportunities(&fixture.source).count();
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

    for (name, writing_system) in [
        ("cjk", LineBreakWritingSystem::ChineseOrJapanese),
        ("unknown", LineBreakWritingSystem::Unknown),
    ] {
        let context = LineBreakContext {
            mode: CssLineBreakMode::Loose,
            writing_system,
        };
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            &fixture.source,
            &fixture.clusters,
            TextLineWidths::uniform(MAX_WIDTH),
            context,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .expect("synthetic clusters cover the source")
        .len();
        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let started = Instant::now();
            for _ in 0..iterations {
                black_box(
                    plan_text_lines_with_widths_and_css_line_break(
                        black_box(&fixture.source),
                        black_box(&fixture.clusters),
                        TextLineWidths::uniform(MAX_WIDTH),
                        context,
                        TextWrapMode::Wrap,
                        WordBreakMode::Normal,
                        &[],
                        black_box(&mut scratch),
                    )
                    .expect("synthetic clusters cover the source"),
                );
            }
            samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        let mode = format!("reused-scratch-line-break-loose-centered-{name}");
        print_row(
            &mode,
            &fixture,
            baseline_opportunities,
            lines,
            iterations,
            samples[SAMPLE_COUNT / 2] / 1_000.0,
            (
                workspace_capacity_lower_bound_bytes,
                scratch.retained_capacity_bytes(),
            ),
        );
    }
}

fn print_loose_east_asian_prefix_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "loose-east-asian-prefix-set",
        "漢¤字漢±字漢€字漢№字漢﹩字漢＄字漢￡字漢￥字漢￦字漢$字漢£字漢¥字漢₩字",
        target_bytes,
        |_| 1.0,
    );
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let baseline_opportunities = line_break_opportunities(&fixture.source).count();
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

    for (name, writing_system) in [
        ("cjk", LineBreakWritingSystem::ChineseOrJapanese),
        ("unknown", LineBreakWritingSystem::Unknown),
    ] {
        let context = LineBreakContext {
            mode: CssLineBreakMode::Loose,
            writing_system,
        };
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            &fixture.source,
            &fixture.clusters,
            TextLineWidths::uniform(MAX_WIDTH),
            context,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .expect("synthetic clusters cover the source")
        .len();
        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let started = Instant::now();
            for _ in 0..iterations {
                black_box(
                    plan_text_lines_with_widths_and_css_line_break(
                        black_box(&fixture.source),
                        black_box(&fixture.clusters),
                        TextLineWidths::uniform(MAX_WIDTH),
                        context,
                        TextWrapMode::Wrap,
                        WordBreakMode::Normal,
                        &[],
                        black_box(&mut scratch),
                    )
                    .expect("synthetic clusters cover the source"),
                );
            }
            samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        let mode = format!("reused-scratch-line-break-loose-prefix-{name}");
        print_row(
            &mode,
            &fixture,
            baseline_opportunities,
            lines,
            iterations,
            samples[SAMPLE_COUNT / 2] / 1_000.0,
            (
                workspace_capacity_lower_bound_bytes,
                scratch.retained_capacity_bytes(),
            ),
        );
    }
}

fn print_loose_east_asian_suffix_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "loose-east-asian-suffix-set",
        "漢°字漢‰字漢′字漢″字漢‵字漢℃字漢℉字漢﹪字漢％字漢￠字漢%字漢¢字漢٪字漢‱字",
        target_bytes,
        |_| 1.0,
    );
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let baseline_opportunities = line_break_opportunities(&fixture.source).count();
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());

    for (name, writing_system) in [
        ("cjk", LineBreakWritingSystem::ChineseOrJapanese),
        ("unknown", LineBreakWritingSystem::Unknown),
    ] {
        let context = LineBreakContext {
            mode: CssLineBreakMode::Loose,
            writing_system,
        };
        let mut scratch = TextLinePlanScratch::default();
        let lines = plan_text_lines_with_widths_and_css_line_break(
            &fixture.source,
            &fixture.clusters,
            TextLineWidths::uniform(MAX_WIDTH),
            context,
            TextWrapMode::Wrap,
            WordBreakMode::Normal,
            &[],
            &mut scratch,
        )
        .expect("synthetic clusters cover the source")
        .len();
        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let started = Instant::now();
            for _ in 0..iterations {
                black_box(
                    plan_text_lines_with_widths_and_css_line_break(
                        black_box(&fixture.source),
                        black_box(&fixture.clusters),
                        TextLineWidths::uniform(MAX_WIDTH),
                        context,
                        TextWrapMode::Wrap,
                        WordBreakMode::Normal,
                        &[],
                        black_box(&mut scratch),
                    )
                    .expect("synthetic clusters cover the source"),
                );
            }
            samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        let mode = format!("reused-scratch-line-break-loose-suffix-{name}");
        print_row(
            &mode,
            &fixture,
            baseline_opportunities,
            lines,
            iterations,
            samples[SAMPLE_COUNT / 2] / 1_000.0,
            (
                workspace_capacity_lower_bound_bytes,
                scratch.retained_capacity_bytes(),
            ),
        );
    }
}

fn print_soft_hyphen_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "soft-hyphen",
        "readi\u{00ad}ness ",
        target_bytes,
        soft_hyphen_advance,
    );
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let opportunities = line_break_opportunities(&fixture.source).count();
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());
    let mut scratch = TextLinePlanScratch::default();
    let lines = plan_text_lines_with_scratch(&fixture.source, &fixture.clusters, 3.0, &mut scratch)
        .expect("synthetic clusters cover the source")
        .len();
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(
                plan_text_lines_with_scratch(
                    black_box(&fixture.source),
                    black_box(&fixture.clusters),
                    3.0,
                    black_box(&mut scratch),
                )
                .expect("synthetic clusters cover the source"),
            );
        }
        samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    print_row(
        "reused-scratch-soft-hyphen-baseline",
        &fixture,
        opportunities,
        lines,
        iterations,
        samples[SAMPLE_COUNT / 2] / 1_000.0,
        (
            workspace_capacity_lower_bound_bytes,
            scratch.retained_capacity_bytes(),
        ),
    );
}

fn print_manual_soft_hyphen_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "soft-hyphen",
        "readi\u{00ad}ness ",
        target_bytes,
        soft_hyphen_advance,
    );
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let opportunities = line_break_opportunities(&fixture.source).count();
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());
    let mut scratch = TextLinePlanScratch::default();
    let line_count = plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
        &fixture.source,
        &fixture.clusters,
        TextLineWidths::uniform(3.0),
        LineBreakContext::default(),
        TextWrapMode::Wrap,
        WordBreakMode::Normal,
        &[],
        SoftHyphenBreakMode::Manual {
            hyphen_advance: 0.25,
        },
        &mut scratch,
    )
    .expect("synthetic clusters cover the source")
    .len();
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(
                plan_text_lines_with_widths_and_css_line_break_and_soft_hyphens(
                    black_box(&fixture.source),
                    black_box(&fixture.clusters),
                    TextLineWidths::uniform(3.0),
                    LineBreakContext::default(),
                    TextWrapMode::Wrap,
                    WordBreakMode::Normal,
                    &[],
                    SoftHyphenBreakMode::Manual {
                        hyphen_advance: 0.25,
                    },
                    black_box(&mut scratch),
                )
                .expect("synthetic clusters cover the source"),
            );
        }
        samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    print_row(
        "reused-scratch-soft-hyphen-manual",
        &fixture,
        opportunities,
        line_count,
        iterations,
        samples[SAMPLE_COUNT / 2] / 1_000.0,
        (
            workspace_capacity_lower_bound_bytes,
            scratch.retained_capacity_bytes(),
        ),
    );
}

fn print_preserved_whitespace_measurement(target_bytes: usize) {
    let fixture = scalar_fixture(
        "pre-wrap-whitespace",
        "A   B\t  C 日本語 ",
        target_bytes,
        latin_advance,
    );
    let opportunities = line_break_opportunities(&fixture.source).count();
    let iterations = if target_bytes < 8 * 1024 { 24 } else { 2 };
    let workspace_capacity_lower_bound_bytes = fixture.clusters.len()
        * (size_of::<ShapedClusterMetric>() + size_of::<(u32, f32)>() + size_of::<u32>());
    let mut scratch = TextLinePlanScratch::default();
    let line_count = plan_text_lines_with_edge_widths_and_wrap_mode(
        &fixture.source,
        &fixture.clusters,
        None,
        None,
        None,
        MAX_WIDTH,
        TextWrapMode::WrapPreservedWhitespace,
        &mut scratch,
    )
    .expect("synthetic clusters cover the source")
    .len();
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        for _ in 0..iterations {
            black_box(
                plan_text_lines_with_edge_widths_and_wrap_mode(
                    black_box(&fixture.source),
                    black_box(&fixture.clusters),
                    None,
                    None,
                    None,
                    black_box(MAX_WIDTH),
                    TextWrapMode::WrapPreservedWhitespace,
                    black_box(&mut scratch),
                )
                .expect("synthetic clusters cover the source"),
            );
        }
        samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    print_row(
        "reused-scratch-pre-wrap",
        &fixture,
        opportunities,
        line_count,
        iterations,
        samples[SAMPLE_COUNT / 2] / 1_000.0,
        (
            workspace_capacity_lower_bound_bytes,
            scratch.retained_capacity_bytes(),
        ),
    );
}

fn print_row(
    mode: &str,
    fixture: &Fixture,
    opportunities: usize,
    lines: usize,
    iterations: usize,
    median_us: f64,
    capacities: (usize, usize),
) {
    let (workspace_capacity_lower_bound_bytes, retained_capacity_bytes) = capacities;
    println!(
        "{mode},{},{},{},{},{},{},{median_us:.3},{workspace_capacity_lower_bound_bytes},{retained_capacity_bytes}",
        fixture.name,
        fixture.source.len(),
        fixture.clusters.len(),
        opportunities,
        lines,
        iterations,
    );
}
