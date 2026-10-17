use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_html::parse;
use acro_style::compute_styles;

const RULE_COUNTS: [usize; 4] = [16, 64, 256, 512];
const ELEMENT_COUNTS: [usize; 4] = [128, 512, 2_048, 4_096];
const FIXTURE_ELEMENT_OVERHEAD: usize = 4;
const SAMPLE_COUNT: usize = 9;
const TARGET_RULE_CHECKS_PER_SAMPLE: usize = 1_000_000;

#[derive(Clone, Copy)]
enum SelectorPattern {
    Class,
    Universal,
    Tag,
}

fn main() {
    println!("pattern,rules,elements,selector_checks_per_pass,iterations,median_us_per_pass");
    for rule_count in RULE_COUNTS {
        for element_count in ELEMENT_COUNTS {
            print_case(SelectorPattern::Class, rule_count, element_count);
        }
    }
    print_case(SelectorPattern::Universal, 512, 4_096);
    print_case(SelectorPattern::Tag, 512, 4_096);
}

fn measure(document: &acro_dom::Document, iterations: usize) -> Duration {
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(compute_styles(black_box(document)));
    }
    start.elapsed()
}

fn print_case(pattern: SelectorPattern, rule_count: usize, element_count: usize) {
    let document = fixture(pattern, rule_count, element_count);
    let selector_checks_per_pass = rule_count * (element_count + FIXTURE_ELEMENT_OVERHEAD);
    let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / selector_checks_per_pass).clamp(
        1,
        TARGET_RULE_CHECKS_PER_SAMPLE / RULE_COUNTS[0] / ELEMENT_COUNTS[0],
    );

    black_box(compute_styles(&document));
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let elapsed = measure(&document, iterations);
        samples.push(elapsed.as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    let median_us = samples[SAMPLE_COUNT / 2] / 1_000.0;
    let pattern_name = match pattern {
        SelectorPattern::Class => "class",
        SelectorPattern::Universal => "universal",
        SelectorPattern::Tag => "tag",
    };
    println!(
        "{pattern_name},{rule_count},{element_count},{selector_checks_per_pass},{iterations},{median_us:.3}"
    );
}

fn fixture(
    pattern: SelectorPattern,
    rule_count: usize,
    element_count: usize,
) -> acro_dom::Document {
    let mut html = String::with_capacity(
        rule_count.saturating_mul(36) + element_count.saturating_mul(32) + 16,
    );
    html.push_str("<style>");
    for rule in 0..rule_count {
        let selector = match pattern {
            SelectorPattern::Class => format!(".bucket{rule}"),
            SelectorPattern::Universal => "*".to_owned(),
            SelectorPattern::Tag => "div".to_owned(),
        };
        html.push_str(&format!(
            "{selector} {{ color: #{:06x}; }}",
            rule & 0x00ff_ffff
        ));
    }
    html.push_str("</style>");
    for element in 0..element_count {
        html.push_str(&format!(
            "<div class='bucket{}'></div>",
            element % rule_count
        ));
    }
    parse(&html).expect("generated style-matching fixture parses")
}
