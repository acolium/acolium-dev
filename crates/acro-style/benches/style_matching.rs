use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_dom::{Attribute, Document, NodeKind};
use acro_foundation::NodeId;
use acro_html::parse;
use acro_style::{StyleInteractionState, compute_styles, compute_styles_with_interaction_state};

const RULE_COUNTS: [usize; 4] = [16, 64, 256, 512];
const ELEMENT_COUNTS: [usize; 4] = [128, 512, 2_048, 4_096];
const SAMPLE_COUNT: usize = 9;
const TARGET_RULE_CHECKS_PER_SAMPLE: usize = 1_000_000;

#[derive(Clone, Copy)]
enum SelectorPattern {
    Class,
    Universal,
    Tag,
}

fn main() {
    if std::env::args().any(|argument| argument == "--language-only") {
        print_language_selector_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--checked-only") {
        print_checked_option_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--indeterminate-only") {
        print_indeterminate_input_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--required-only") {
        print_required_control_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--optional-only") {
        print_optional_control_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--mutability-only") {
        print_mutability_control_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--of-type-only") {
        print_of_type_selector_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--active-only") {
        print_active_selector_cases();
        return;
    }
    if std::env::args().any(|argument| argument == "--general-sibling-only") {
        print_general_sibling_cases();
        return;
    }
    println!(
        "pattern,rules,elements,text_nodes,selector_checks_per_pass,legacy_document_work_estimate,iterations,median_us_per_pass"
    );
    for rule_count in RULE_COUNTS {
        for element_count in ELEMENT_COUNTS {
            print_case(SelectorPattern::Class, rule_count, element_count);
        }
    }
    print_case(SelectorPattern::Universal, 512, 4_096);
    print_case(SelectorPattern::Tag, 512, 4_096);
    print_text_heavy_case();
    print_duplicate_candidate_case();
    print_combinator_depth_cases();
    print_adjacent_sibling_cases();
    print_general_sibling_cases();
    print_first_child_cases();
    print_last_child_cases();
    print_nth_child_cases();
    print_nth_last_child_cases();
    print_of_type_selector_cases();
    print_empty_pseudo_cases();
    print_attribute_selector_cases();
    print_negation_selector_cases();
    print_only_child_selector_cases();
    print_root_selector_cases();
    print_language_selector_cases();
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
    print_measurement(pattern_name(pattern), rule_count, &document);
}

fn print_text_heavy_case() {
    const RULE_COUNT: usize = 512;
    const BODY_TEXT_NODE_COUNT: usize = 256;
    let document = text_heavy_fixture(RULE_COUNT, BODY_TEXT_NODE_COUNT);
    print_measurement("text-heavy", RULE_COUNT, &document);
}

fn print_duplicate_candidate_case() {
    const RULE_COUNT: usize = 512;
    const ELEMENT_COUNT: usize = 130;
    const DUPLICATE_RULE_COUNT: usize = 100;
    let document = duplicate_candidate_fixture(RULE_COUNT, ELEMENT_COUNT, DUPLICATE_RULE_COUNT);
    print_measurement("duplicate-candidates", RULE_COUNT, &document);
}

fn print_combinator_depth_cases() {
    println!("pattern,depth,elements,matching_elements,iterations,median_us_per_pass");
    for depth in [4, 16, 64, 256, 1_024] {
        let document = combinator_depth_fixture(depth);
        let element_count = document
            .node_ids()
            .filter(|id| {
                matches!(
                    document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(_))
                )
            })
            .count();
        let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / (258 * element_count)).clamp(10, 15);
        black_box(compute_styles(&document));
        let mut samples = Vec::with_capacity(SAMPLE_COUNT);
        for _ in 0..SAMPLE_COUNT {
            let elapsed = measure(&document, iterations);
            samples.push(elapsed.as_nanos() as f64 / iterations as f64);
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "ancestor-combinators,{depth},{element_count},1,{iterations},{:.3}",
            samples[SAMPLE_COUNT / 2] / 1_000.0
        );
    }
}

fn combinator_depth_fixture(depth: usize) -> Document {
    let mut html = String::from(
        "<style>#root .match { color: red; } #root > .branch .match { font-weight: 700; }",
    );
    for rule in 0..256 {
        html.push_str(&format!(".unused{rule} {{ color: red; }}"));
    }
    html.push_str("</style><div id='root'><section class='branch'>");
    for _ in 0..depth {
        html.push_str("<div>");
    }
    html.push_str("<span class='match'></span>");
    for _ in 0..depth {
        html.push_str("</div>");
    }
    html.push_str("</section></div>");
    for _ in 0..256 {
        html.push_str("<i></i>");
    }
    parse(&html).expect("generated combinator-depth fixture parses")
}

fn print_adjacent_sibling_cases() {
    println!(
        "pattern,sibling_pairs,elements,iterations,median_us_per_pass,previous_element_map_bytes"
    );
    for sibling_pairs in [64, 512, 2_048] {
        for adjacent in [false, true] {
            let document = adjacent_sibling_fixture(sibling_pairs, adjacent);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let map_bytes = if adjacent {
                document
                    .len()
                    .saturating_mul(std::mem::size_of::<Option<NodeId>>())
            } else {
                0
            };
            println!(
                "{},{sibling_pairs},{element_count},{iterations},{:.3},{map_bytes}",
                if adjacent {
                    "adjacent-final"
                } else {
                    "class-only"
                },
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn adjacent_sibling_fixture(sibling_pairs: usize, adjacent: bool) -> Document {
    let selector = if adjacent {
        ".before + .target"
    } else {
        ".target"
    };
    let mut html = format!("<style>{selector} {{ color: red; }}</style><div>");
    for _ in 0..sibling_pairs {
        html.push_str("<span class='before'></span> text <span class='target'>x</span>");
    }
    html.push_str("</div>");
    parse(&html).expect("generated adjacent-sibling fixture parses")
}

fn print_general_sibling_cases() {
    println!("pattern,sibling_targets,elements,iterations,median_us_per_pass,prefix_mask_bytes");
    for sibling_targets in [64, 512, 2_048] {
        for pattern in ["class-only", "general-sibling-hit", "general-sibling-miss"] {
            let document = general_sibling_fixture(sibling_targets, pattern);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let prefix_mask_bytes = if pattern == "general-sibling-hit" {
                document.len().saturating_mul(std::mem::size_of::<u64>())
            } else {
                0
            };
            println!(
                "{pattern},{sibling_targets},{element_count},{iterations},{:.3},{prefix_mask_bytes}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn general_sibling_fixture(sibling_targets: usize, pattern: &str) -> Document {
    let selector = match pattern {
        "class-only" => ".target",
        "general-sibling-hit" => ".marker ~ .target",
        "general-sibling-miss" => ".missing ~ .target",
        _ => unreachable!("benchmark pattern is known"),
    };
    let mut html =
        format!("<style>{selector} {{ color: red; }}</style><div><span class='marker'></span>");
    for _ in 0..sibling_targets {
        html.push_str(" text <span class='target'>x</span>");
    }
    html.push_str("</div>");
    parse(&html).expect("generated general-sibling fixture parses")
}

fn print_first_child_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass,sibling_map_bytes");
    for parent_count in [64, 512, 2_048] {
        for first_child in [false, true] {
            let document = first_child_fixture(parent_count, first_child);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let sibling_map_bytes = if first_child {
                document
                    .len()
                    .saturating_mul(std::mem::size_of::<Option<NodeId>>())
            } else {
                0
            };
            println!(
                "{},{parent_count},{element_count},{iterations},{:.3},{sibling_map_bytes}",
                if first_child {
                    "class-first-child"
                } else {
                    "class-only"
                },
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn first_child_fixture(parent_count: usize, first_child: bool) -> Document {
    let selector = if first_child {
        ".target:first-child"
    } else {
        ".target"
    };
    let mut html = format!("<style>{selector} {{ color: red; }}</style>");
    for _ in 0..parent_count {
        html.push_str(
            "<div>leading text <!-- ignored comment --><span class='target'>x</span><i></i></div>",
        );
    }
    parse(&html).expect("generated first-child fixture parses")
}

fn print_last_child_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass,last_child_bitset_bytes");
    for parent_count in [64, 512, 2_048] {
        for last_child in [false, true] {
            let document = last_child_fixture(parent_count, last_child);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let last_child_bitset_bytes = if last_child {
                document
                    .len()
                    .div_ceil(64)
                    .saturating_mul(std::mem::size_of::<u64>())
            } else {
                0
            };
            println!(
                "{},{parent_count},{element_count},{iterations},{:.3},{last_child_bitset_bytes}",
                if last_child {
                    "class-last-child"
                } else {
                    "class-only"
                },
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn last_child_fixture(parent_count: usize, last_child: bool) -> Document {
    let selector = if last_child {
        ".target:last-child"
    } else {
        ".target"
    };
    let mut html = format!("<style>{selector} {{ color: red; }}</style>");
    for _ in 0..parent_count {
        html.push_str(
            "<div><i></i><span class='target'>x</span> trailing text <!-- ignored comment --></div>",
        );
    }
    parse(&html).expect("generated last-child fixture parses")
}

fn print_nth_child_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass,ordinal_map_bytes");
    for parent_count in [64, 512, 2_048] {
        for nth_child in [false, true] {
            let document = nth_child_fixture(parent_count, nth_child);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let ordinal_map_bytes = if nth_child {
                document.len().saturating_mul(std::mem::size_of::<u16>())
            } else {
                0
            };
            println!(
                "{},{parent_count},{element_count},{iterations},{:.3},{ordinal_map_bytes}",
                if nth_child {
                    "class-nth-child"
                } else {
                    "class-only"
                },
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn nth_child_fixture(parent_count: usize, nth_child: bool) -> Document {
    let selector = if nth_child {
        ".target:nth-child(odd)"
    } else {
        ".target"
    };
    let mut html = format!("<style>{selector} {{ color: red; }}</style>");
    for _ in 0..parent_count {
        html.push_str("<div><span class='target'>x</span><i></i></div>");
    }
    parse(&html).expect("generated nth-child fixture parses")
}

fn print_nth_last_child_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass,ordinal_map_bytes");
    for parent_count in [64, 512, 2_048] {
        for (pattern, selector, ordinal_maps) in [
            ("class-only", ".target", 0),
            ("nth-last-child", ".target:nth-last-child(even)", 1),
            (
                "nth-child-and-nth-last-child",
                ".target:nth-child(odd):nth-last-child(even)",
                2,
            ),
        ] {
            let document = nth_last_child_fixture(parent_count, selector);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let ordinal_map_bytes = document
                .len()
                .saturating_mul(std::mem::size_of::<u16>())
                .saturating_mul(ordinal_maps);
            println!(
                "{pattern},{parent_count},{element_count},{iterations},{:.3},{ordinal_map_bytes}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn nth_last_child_fixture(parent_count: usize, selector: &str) -> Document {
    let mut html = format!("<style>{selector} {{ color: red; }}</style>");
    for _ in 0..parent_count {
        html.push_str("<div><span class='target'>x</span><i></i></div>");
    }
    parse(&html).expect("generated nth-last-child fixture parses")
}

fn print_of_type_selector_cases() {
    println!("pattern,sibling_groups,elements,iterations,median_us_per_pass,ordinal_vector_bytes");
    for sibling_groups in [64, 512, 2_048] {
        for (pattern, selector, ordinal_vectors) in [
            ("class-only", ".target", 0),
            ("nth-of-type", ".target:nth-of-type(odd)", 1),
            ("nth-last-of-type", ".target:nth-last-of-type(even)", 1),
            (
                "both-of-type-directions",
                ".target:nth-of-type(odd):nth-last-of-type(even)",
                2,
            ),
        ] {
            let document = of_type_selector_fixture(sibling_groups, selector);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let ordinal_vector_bytes = if ordinal_vectors > 0 {
                document
                    .len()
                    .saturating_mul(std::mem::size_of::<u16>())
                    .saturating_mul(ordinal_vectors)
            } else {
                0
            };
            println!(
                "{pattern},{sibling_groups},{element_count},{iterations},{:.3},{ordinal_vector_bytes}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_active_selector_cases() {
    println!("pattern,target_elements,elements,iterations,median_us_per_pass,active_bitset_bytes");
    for target_elements in [64, 512, 2_048] {
        for (pattern, conditional_class, active) in [
            ("class-only", "placeholder", false),
            ("active", "target", true),
        ] {
            let (document, target) = active_selector_fixture(target_elements, conditional_class);
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles_with_interaction_state(
                &document,
                StyleInteractionState {
                    active_target: active.then_some(target),
                    ..StyleInteractionState::default()
                },
            ));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let start = Instant::now();
                for _ in 0..iterations {
                    black_box(compute_styles_with_interaction_state(
                        black_box(&document),
                        StyleInteractionState {
                            active_target: active.then_some(target),
                            ..StyleInteractionState::default()
                        },
                    ));
                }
                samples.push(start.elapsed().as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let active_bitset_bytes = if active {
                document
                    .len()
                    .div_ceil(std::mem::size_of::<u64>() * u8::BITS as usize)
                    .saturating_mul(std::mem::size_of::<u64>())
            } else {
                0
            };
            println!(
                "{pattern},{target_elements},{element_count},{iterations},{:.3},{active_bitset_bytes}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn active_selector_fixture(target_elements: usize, conditional_class: &str) -> (Document, NodeId) {
    let mut html = format!(
        "<style>.target {{ color: red; }} .{conditional_class}:active {{ color: blue; }}</style><main>"
    );
    for _ in 0..target_elements {
        html.push_str("<button class='target'>x</button>");
    }
    html.push_str("</main>");
    let document = parse(&html).expect("generated active-selector fixture parses");
    let target = document
        .node_ids()
        .find(|node_id| {
            matches!(
                document.node(*node_id).map(|node| node.kind()),
                Some(NodeKind::Element(element))
                    if element.attributes.iter().any(|attribute| &*attribute.name == "class" && &*attribute.value == "target")
            )
        })
        .expect("active-selector fixture has a target");
    (document, target)
}

fn of_type_selector_fixture(sibling_groups: usize, selector: &str) -> Document {
    let mut html = format!("<style>{selector} {{ color: red; }}</style><div>");
    for _ in 0..sibling_groups {
        html.push_str(
            "<span class='target'>first</span><i></i><span class='target'>second</span><em></em>",
        );
    }
    html.push_str("</div>");
    parse(&html).expect("generated of-type selector fixture parses")
}

fn print_empty_pseudo_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass,extra_scratch_bytes");
    for parent_count in [64, 512, 2_048] {
        for (content, content_name) in [("", "empty"), ("x", "text")] {
            for empty_pseudo in [false, true] {
                let selector = if empty_pseudo {
                    ".target:empty"
                } else {
                    ".target"
                };
                let mut html = format!("<style>{selector} {{ color: red; }}</style>");
                for _ in 0..parent_count {
                    html.push_str(&format!("<div><span class='target'>{content}</span></div>"));
                }
                let document = parse(&html).expect("generated empty-pseudo fixture parses");
                let element_count = document
                    .node_ids()
                    .filter(|id| {
                        matches!(
                            document.node(*id).map(|node| node.kind()),
                            Some(NodeKind::Element(_))
                        )
                    })
                    .count();
                let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
                black_box(compute_styles(&document));
                let mut samples = Vec::with_capacity(SAMPLE_COUNT);
                for _ in 0..SAMPLE_COUNT {
                    let elapsed = measure(&document, iterations);
                    samples.push(elapsed.as_nanos() as f64 / iterations as f64);
                }
                samples.sort_by(f64::total_cmp);
                println!(
                    "{}-{content_name},{parent_count},{element_count},{iterations},{:.3},0",
                    if empty_pseudo {
                        "empty-pseudo"
                    } else {
                        "class-only"
                    },
                    samples[SAMPLE_COUNT / 2] / 1_000.0
                );
            }
        }
    }
}

fn print_attribute_selector_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass");
    for parent_count in [64, 512, 2_048] {
        for (selector, pattern) in [
            (".target", "class-only"),
            ("[data-kind^=report]", "attribute-hit"),
            ("[data-kind^=missing]", "attribute-miss"),
        ] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style>");
            for _ in 0..parent_count {
                html.push_str("<div><span class='target' data-kind='report-entry'></span></div>");
            }
            let document = parse(&html).expect("generated attribute-selector fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{parent_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_negation_selector_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass");
    for parent_count in [64, 512, 2_048] {
        for (selector, pattern, target_class) in [
            (".target", "class-only", "target"),
            (".target:not(.disabled)", "negation-hit", "target"),
            (".target:not(.disabled)", "negation-miss", "target disabled"),
        ] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style>");
            for _ in 0..parent_count {
                html.push_str(&format!("<div><span class='{target_class}'></span></div>"));
            }
            let document = parse(&html).expect("generated negation-selector fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{parent_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_only_child_selector_cases() {
    println!(
        "pattern,parent_count,elements,iterations,median_us_per_pass,previous_sibling_map_bytes,last_child_bitset_bytes"
    );
    for parent_count in [64, 512, 2_048] {
        for (selector, pattern, has_element_sibling) in [
            (".target", "class-only-single", false),
            (".target:only-child", "only-child-hit", false),
            (".target", "class-only-multiple", true),
            (".target:only-child", "only-child-miss", true),
        ] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style>");
            for _ in 0..parent_count {
                html.push_str(if has_element_sibling {
                    "<div><span class='target'></span><em></em></div>"
                } else {
                    "<div><span class='target'></span></div>"
                });
            }
            let document = parse(&html).expect("generated only-child-selector fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            let (previous_sibling_map_bytes, last_child_bitset_bytes) =
                if pattern.starts_with("only-child") {
                    (
                        document.len() * std::mem::size_of::<Option<NodeId>>(),
                        document.len().div_ceil(64) * std::mem::size_of::<u64>(),
                    )
                } else {
                    (0, 0)
                };
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{parent_count},{element_count},{iterations},{:.3},{previous_sibling_map_bytes},{last_child_bitset_bytes}",
                samples[SAMPLE_COUNT / 2] / 1_000.0,
            );
        }
    }
}

fn print_root_selector_cases() {
    println!("pattern,parent_count,elements,iterations,median_us_per_pass");
    for parent_count in [64, 512, 2_048] {
        for root_class in [true, false] {
            for (selector, pattern) in [
                (
                    ".target",
                    if root_class {
                        "class-only-root"
                    } else {
                        "class-only-descendant"
                    },
                ),
                (
                    ".target:root, .target",
                    if root_class { "root-hit" } else { "root-miss" },
                ),
            ] {
                let mut html = format!("<style>{selector} {{ color: red; }}</style>");
                html.push_str(if root_class {
                    "<html class='target'><body>"
                } else {
                    "<html><body>"
                });
                for _ in 0..parent_count {
                    html.push_str("<div><span class='target'></span></div>");
                }
                let document = parse(&html).expect("generated root-selector fixture parses");
                let element_count = document
                    .node_ids()
                    .filter(|id| {
                        matches!(
                            document.node(*id).map(|node| node.kind()),
                            Some(NodeKind::Element(_))
                        )
                    })
                    .count();
                let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
                black_box(compute_styles(&document));
                let mut samples = Vec::with_capacity(SAMPLE_COUNT);
                for _ in 0..SAMPLE_COUNT {
                    let elapsed = measure(&document, iterations);
                    samples.push(elapsed.as_nanos() as f64 / iterations as f64);
                }
                samples.sort_by(f64::total_cmp);
                println!(
                    "{pattern},{parent_count},{element_count},{iterations},{:.3}",
                    samples[SAMPLE_COUNT / 2] / 1_000.0
                );
            }
        }
        for (selector, pattern) in [("*", "universal"), (":root, *", "root-universal")] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style><html><body>");
            for _ in 0..parent_count {
                html.push_str("<div><span></span></div>");
            }
            let document = parse(&html).expect("generated universal root-selector fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{parent_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_language_selector_cases() {
    println!(
        "pattern,target_count,elements,iterations,median_us_per_pass,language_source_bytes,language_ready_bytes"
    );
    for target_count in [64, 512, 2_048] {
        for (selector, pattern) in [
            (".target", "class-only"),
            (".target:lang(en)", "class-lang"),
        ] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style><main lang='en'>");
            for _ in 0..target_count {
                html.push_str("<div><span class='target'>x</span></div>");
            }
            html.push_str("</main>");
            let document = parse(&html).expect("generated language-selector fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            let (language_source_bytes, language_ready_bytes) = if pattern == "class-lang" {
                (
                    document.len() * std::mem::size_of::<Option<NodeId>>(),
                    document.len().div_ceil(64) * std::mem::size_of::<u64>(),
                )
            } else {
                (0, 0)
            };
            println!(
                "{pattern},{target_count},{element_count},{iterations},{:.3},{language_source_bytes},{language_ready_bytes}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_checked_option_cases() {
    println!(
        "pattern,option_count,elements,iterations,median_us_per_pass,checked_bitset_bytes,option_list_stack_upper_bound_bytes"
    );
    for option_count in [64, 512, 2_048, 4_096] {
        for (state, select_attributes, selected_index) in [
            ("implicit-default", "", None),
            ("explicit-selected", " size='2'", Some(option_count - 1)),
            ("no-selection", " size='2'", None),
        ] {
            for (pattern, selector) in [("option", "option"), ("option-checked", "option:checked")]
            {
                let mut html = format!(
                    "<style>{selector} {{ color: red; }}</style><select{select_attributes}>"
                );
                for index in 0..option_count {
                    if Some(index) == selected_index {
                        html.push_str("<option selected>Option</option>");
                    } else {
                        html.push_str("<option>Option</option>");
                    }
                }
                html.push_str("</select>");
                let document = parse(&html).expect("generated checked-option fixture parses");
                let element_count = document
                    .node_ids()
                    .filter(|id| {
                        matches!(
                            document.node(*id).map(|node| node.kind()),
                            Some(NodeKind::Element(_))
                        )
                    })
                    .count();
                let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
                black_box(compute_styles(&document));
                let mut samples = Vec::with_capacity(SAMPLE_COUNT);
                for _ in 0..SAMPLE_COUNT {
                    let elapsed = measure(&document, iterations);
                    samples.push(elapsed.as_nanos() as f64 / iterations as f64);
                }
                samples.sort_by(f64::total_cmp);
                let checked_bitset_bytes = if pattern == "option-checked" {
                    document.len().div_ceil(64) * std::mem::size_of::<u64>()
                } else {
                    0
                };
                let option_list_stack_upper_bound_bytes = if pattern == "option-checked" {
                    document.len() * std::mem::size_of::<(NodeId, bool, bool)>()
                } else {
                    0
                };
                println!(
                    "{state}-{pattern},{option_count},{element_count},{iterations},{:.3},{checked_bitset_bytes},{option_list_stack_upper_bound_bytes}",
                    samples[SAMPLE_COUNT / 2] / 1_000.0
                );
            }
        }
    }
}

fn print_indeterminate_input_cases() {
    println!("pattern,input_count,elements,iterations,median_us_per_pass");
    for input_count in [128, 512, 2_048, 4_096] {
        for (pattern, selector) in [
            ("input", "input"),
            ("input-indeterminate", "input:indeterminate"),
        ] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style><div>");
            for _ in 0..input_count {
                html.push_str("<input type='checkbox'>");
            }
            html.push_str("</div>");
            let mut document = parse(&html).expect("generated indeterminate fixture parses");
            if pattern == "input-indeterminate" {
                for node_id in document.node_ids().collect::<Vec<_>>() {
                    if matches!(document.node(node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("input"))
                    {
                        document
                            .set_input_indeterminate(node_id, true)
                            .expect("fixture input supports indeterminate state");
                    }
                }
            }
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{input_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_required_control_cases() {
    println!("pattern,input_count,elements,iterations,median_us_per_pass");
    for input_count in [128, 512, 2_048, 4_096] {
        for (pattern, selector) in [("input", "input"), ("input-required", "input:required")] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style><div>");
            for _ in 0..input_count {
                html.push_str("<input required>");
            }
            html.push_str("</div>");
            let document = parse(&html).expect("generated required-control fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{input_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_optional_control_cases() {
    println!("pattern,input_count,elements,iterations,median_us_per_pass");
    for input_count in [128, 512, 2_048, 4_096] {
        for (pattern, selector) in [("input", "input"), ("input-optional", "input:optional")] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style><div>");
            for _ in 0..input_count {
                html.push_str("<input>");
            }
            html.push_str("</div>");
            let document = parse(&html).expect("generated optional-control fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{input_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_mutability_control_cases() {
    println!("pattern,input_count,elements,iterations,median_us_per_pass");
    for input_count in [128, 512, 2_048, 4_096] {
        for (pattern, selector) in [("input", "input"), ("input-read-write", "input:read-write")] {
            let mut html = format!("<style>{selector} {{ color: red; }}</style><div>");
            for _ in 0..input_count {
                html.push_str("<input>");
            }
            html.push_str("</div>");
            let document = parse(&html).expect("generated mutability-control fixture parses");
            let element_count = document
                .node_ids()
                .filter(|id| {
                    matches!(
                        document.node(*id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
                })
                .count();
            let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / element_count).clamp(1, 64);
            black_box(compute_styles(&document));
            let mut samples = Vec::with_capacity(SAMPLE_COUNT);
            for _ in 0..SAMPLE_COUNT {
                let elapsed = measure(&document, iterations);
                samples.push(elapsed.as_nanos() as f64 / iterations as f64);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{pattern},{input_count},{element_count},{iterations},{:.3}",
                samples[SAMPLE_COUNT / 2] / 1_000.0
            );
        }
    }
}

fn print_measurement(pattern: &str, rule_count: usize, document: &acro_dom::Document) {
    let element_count = document
        .node_ids()
        .filter(|id| {
            matches!(
                document.node(*id).map(|node| node.kind()),
                Some(NodeKind::Element(_))
            )
        })
        .count();
    let text_node_count = document
        .node_ids()
        .filter(|id| {
            matches!(
                document.node(*id).map(|node| node.kind()),
                Some(NodeKind::Text(_))
            )
        })
        .count();
    let selector_checks_per_pass = rule_count.saturating_mul(element_count);
    let legacy_document_work_estimate = rule_count.saturating_mul(document.len());
    let iterations = (TARGET_RULE_CHECKS_PER_SAMPLE / selector_checks_per_pass).clamp(
        1,
        TARGET_RULE_CHECKS_PER_SAMPLE / RULE_COUNTS[0] / ELEMENT_COUNTS[0],
    );

    black_box(compute_styles(document));
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let elapsed = measure(document, iterations);
        samples.push(elapsed.as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    let median_us = samples[SAMPLE_COUNT / 2] / 1_000.0;
    println!(
        "{pattern},{rule_count},{element_count},{text_node_count},{selector_checks_per_pass},{legacy_document_work_estimate},{iterations},{median_us:.3}"
    );
}

fn pattern_name(pattern: SelectorPattern) -> &'static str {
    match pattern {
        SelectorPattern::Class => "class",
        SelectorPattern::Universal => "universal",
        SelectorPattern::Tag => "tag",
    }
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

fn text_heavy_fixture(rule_count: usize, body_text_node_count: usize) -> Document {
    let mut document = Document::new();
    let html = document.create_element("html", Vec::new()).unwrap();
    document.append_child(document.root(), html).unwrap();
    let head = document.create_element("head", Vec::new()).unwrap();
    document.append_child(html, head).unwrap();
    let style = document.create_element("style", Vec::new()).unwrap();
    document.append_child(head, style).unwrap();
    let mut stylesheet = String::with_capacity(rule_count.saturating_mul(36));
    for rule in 0..rule_count {
        stylesheet.push_str(&format!(
            ".bucket{rule} {{ color: #{:06x}; }}",
            rule & 0x00ff_ffff
        ));
    }
    let stylesheet_text = document.create_text(stylesheet.into_boxed_str()).unwrap();
    document.append_child(style, stylesheet_text).unwrap();
    let body = document.create_element("body", Vec::new()).unwrap();
    document.append_child(html, body).unwrap();
    let target = document
        .create_element("div", vec![Attribute::new("class", "bucket0")])
        .unwrap();
    document.append_child(body, target).unwrap();
    for _ in 0..body_text_node_count {
        let text = document.create_text("x").unwrap();
        document.append_child(body, text).unwrap();
    }
    document
}

fn duplicate_candidate_fixture(
    rule_count: usize,
    element_count: usize,
    duplicate_rule_count: usize,
) -> Document {
    let mut html = String::new();
    html.push_str("<style>");
    for rule in 0..duplicate_rule_count {
        html.push_str(&format!(
            "#winner, .a{rule}, .b{rule}, div {{ color: #{:06x}; }}",
            rule & 0x00ff_ffff
        ));
    }
    for rule in duplicate_rule_count..rule_count {
        html.push_str(&format!(".unused{rule} {{ color: red; }}"));
    }
    html.push_str("</style>");
    let mut classes = String::new();
    for rule in 0..duplicate_rule_count {
        classes.push_str(&format!(" a{rule} b{rule}"));
    }
    for _ in 0..element_count {
        html.push_str(&format!("<div id='winner' class='{classes}'></div>"));
    }
    parse(&html).expect("generated duplicate-candidate fixture parses")
}
