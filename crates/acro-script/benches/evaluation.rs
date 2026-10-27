use std::{hint::black_box, time::Instant};

use acro_dom::{Attribute, Document};
use acro_script::{ScriptLimits, ScriptRuntime, ScriptValue};

const FIXTURE: &str =
    "(() => { let sum = 0; for (let i = 0; i < 64; i++) sum += i; return sum; })()";
const WARMUP_ITERATIONS: usize = 256;
const MEASURED_ITERATIONS: usize = 4096;
const QUERY_DOCUMENT_BUTTONS: usize = 4_096;
const QUERY_COMB_DEPTH: usize = 1_024;
const QUERIES_PER_EVALUATION: usize = 64;
const QUERY_WARMUP_EVALUATIONS: usize = 16;
const QUERY_MEASURED_EVALUATIONS: usize = 128;
const QUERY_ALL_PER_EVALUATION: usize = 8;
const QUERY_ALL_WARMUP_EVALUATIONS: usize = 4;
const QUERY_ALL_MEASURED_EVALUATIONS: usize = 16;

fn main() {
    if std::env::args().any(|argument| argument == "--control-states-only") {
        benchmark_query_selector_control_states();
        return;
    }

    let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
    for _ in 0..WARMUP_ITERATIONS {
        black_box(
            runtime
                .evaluate(black_box(FIXTURE))
                .expect("fixture evaluates"),
        );
    }

    let start = Instant::now();
    for _ in 0..MEASURED_ITERATIONS {
        black_box(
            runtime
                .evaluate(black_box(FIXTURE))
                .expect("fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let nanos_per_evaluation = elapsed.as_nanos() / MEASURED_ITERATIONS as u128;

    println!(
        "evaluations={MEASURED_ITERATIONS} elapsed_ns={} ns_per_evaluation={nanos_per_evaluation}",
        elapsed.as_nanos()
    );

    benchmark_query_selector();
}

fn benchmark_query_selector() {
    let mut document = Document::new();
    let root = document
        .create_element("main", Vec::new())
        .expect("query benchmark root fits document limits");
    document
        .append_child(document.root(), root)
        .expect("query benchmark root is detached");
    let near_sibling_before = document
        .create_element(
            "aside",
            vec![Attribute::new("class", "near-sibling-before")],
        )
        .expect("near sibling predecessor fits document limits");
    let near_sibling_text = document
        .create_text("text between adjacent elements")
        .expect("near sibling text fits document limits");
    let near_sibling_target = document
        .create_element("aside", vec![Attribute::new("id", "near-sibling-target")])
        .expect("near sibling target fits document limits");
    document
        .append_child(root, near_sibling_before)
        .expect("near sibling predecessor is detached");
    document
        .append_child(root, near_sibling_text)
        .expect("near sibling text is detached");
    document
        .append_child(root, near_sibling_target)
        .expect("near sibling target is detached");
    for index in 0..QUERY_DOCUMENT_BUTTONS {
        let is_target = index + 1 == QUERY_DOCUMENT_BUTTONS;
        let mut attributes = vec![Attribute::new(
            "class",
            if is_target { "item active" } else { "item" },
        )];
        if is_target {
            attributes.push(Attribute::new("id", "query-target"));
        }
        let button = document
            .create_element("button", attributes)
            .expect("query benchmark button fits document limits");
        document
            .append_child(root, button)
            .expect("query benchmark button is detached");
    }

    let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
    runtime.bind_document(document).expect("document binds");
    runtime
        .evaluate("globalThis.expectedQueryTarget = document.getElementById('query-target'); globalThis.expectedNearSiblingTarget = document.getElementById('near-sibling-target'); true")
        .expect("query benchmark target is stored");
    benchmark_query_selector_case(
        &mut runtime,
        "#near-sibling-target",
        "expectedNearSiblingTarget",
        "near-sibling simple baseline",
    );
    benchmark_query_selector_case(
        &mut runtime,
        ".near-sibling-before + #near-sibling-target",
        "expectedNearSiblingTarget",
        "near adjacent-sibling match",
    );
    benchmark_query_selector_case(
        &mut runtime,
        ".near-sibling-before ~ #query-target",
        "expectedQueryTarget",
        "long-list general-sibling match",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "button.item.active#query-target",
        "expectedQueryTarget",
        "last-node match",
    );
    benchmark_query_selector_case(&mut runtime, "button.item.missing", "null", "no match");
    benchmark_query_selector_all_case(
        &mut runtime,
        "button",
        QUERY_DOCUMENT_BUTTONS,
        "all matches",
    );
    benchmark_query_selector_all_case(
        &mut runtime,
        ".item ~ button.item",
        QUERY_DOCUMENT_BUTTONS - 1,
        "long-list general-sibling matches",
    );
    benchmark_query_selector_all_case(&mut runtime, "button.missing", 0, "no match");
    benchmark_query_selector_comb();
    benchmark_query_selector_position();
    benchmark_query_selector_language();
    benchmark_query_selector_checked_options();
    benchmark_query_selector_disabled_state();
    benchmark_query_selector_control_states();
}

fn benchmark_query_selector_language() {
    for depth in [64, 1_024] {
        let mut document = Document::new();
        let root = document
            .create_element("main", vec![Attribute::new("lang", "ja")])
            .expect("language benchmark root fits document limits");
        document
            .append_child(document.root(), root)
            .expect("language benchmark root is detached");

        let mut parent = root;
        for _ in 0..depth {
            let nested = document
                .create_element("section", Vec::new())
                .expect("language benchmark ancestor fits document limits");
            document
                .append_child(parent, nested)
                .expect("language benchmark ancestor is detached");
            parent = nested;
        }
        for _ in 0..QUERY_DOCUMENT_BUTTONS {
            let button = document
                .create_element("button", Vec::new())
                .expect("language benchmark button fits document limits");
            document
                .append_child(parent, button)
                .expect("language benchmark button is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let name = format!("inherited language across {depth} ancestor levels");
        benchmark_query_selector_all_case(
            &mut runtime,
            "button:lang(ja)",
            QUERY_DOCUMENT_BUTTONS,
            &name,
        );
    }
}

fn benchmark_query_selector_checked_options() {
    let option_count = QUERY_DOCUMENT_BUTTONS;
    let mut document = Document::new();
    let root = document
        .create_element("main", Vec::new())
        .expect("checked-option benchmark root fits document limits");
    let select = document
        .create_element("select", vec![Attribute::new("size", "2")])
        .expect("checked-option benchmark select fits document limits");
    document
        .append_child(document.root(), root)
        .expect("checked-option benchmark root is detached");
    document
        .append_child(root, select)
        .expect("checked-option benchmark select is detached");
    for index in 0..option_count {
        let attributes = if index == option_count / 2 {
            vec![Attribute::new("selected", "")]
        } else {
            Vec::new()
        };
        let option = document
            .create_element("option", attributes)
            .expect("checked-option benchmark option fits document limits");
        document
            .append_child(select, option)
            .expect("checked-option benchmark option is detached");
    }

    let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
    runtime.bind_document(document).expect("document binds");
    let query_fixture = format!(
        "(() => {{ for (let i = 0; i < {QUERY_ALL_PER_EVALUATION}; i++) globalThis.checkedOptionsResult = document.querySelectorAll('option:checked'); return checkedOptionsResult.length === 1; }})()"
    );
    for _ in 0..QUERY_ALL_WARMUP_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("checked-option querySelectorAll benchmark evaluates"),
        );
    }
    assert_eq!(
        runtime
            .evaluate(black_box(&query_fixture))
            .expect("checked-option querySelectorAll benchmark evaluates"),
        ScriptValue::Boolean(true),
        "checked-option benchmark returns the selected single-select option"
    );

    let start = Instant::now();
    for _ in 0..QUERY_ALL_MEASURED_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("checked-option querySelectorAll benchmark evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let queries = QUERY_ALL_MEASURED_EVALUATIONS * QUERY_ALL_PER_EVALUATION;
    let nanos_per_query = elapsed.as_nanos() / queries as u128;
    println!(
        "query_selector_all_options={option_count} case=single-select checked match queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
        elapsed.as_nanos()
    );
}

fn benchmark_query_selector_disabled_state() {
    for depth in [0, 64, 1_024] {
        let mut document = Document::new();
        let root = document
            .create_element("main", Vec::new())
            .expect("disabled-state benchmark root fits document limits");
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .expect("disabled-state benchmark fieldset fits document limits");
        document
            .append_child(document.root(), root)
            .expect("disabled-state benchmark root is detached");
        document
            .append_child(root, fieldset)
            .expect("disabled-state benchmark fieldset is detached");

        let mut parent = fieldset;
        for _ in 0..depth {
            let nested = document
                .create_element("div", Vec::new())
                .expect("disabled-state benchmark ancestor fits document limits");
            document
                .append_child(parent, nested)
                .expect("disabled-state benchmark ancestor is detached");
            parent = nested;
        }
        for _ in 0..QUERY_DOCUMENT_BUTTONS {
            let button = document
                .create_element("button", Vec::new())
                .expect("disabled-state benchmark button fits document limits");
            document
                .append_child(parent, button)
                .expect("disabled-state benchmark button is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let name = format!("inherited disabled state across {depth} ancestor levels");
        benchmark_query_selector_all_case(
            &mut runtime,
            "button:disabled",
            QUERY_DOCUMENT_BUTTONS,
            &name,
        );
    }
}

fn benchmark_query_selector_control_states() {
    for (required, selector, name, expected_matches) in [
        (
            true,
            "input:required",
            "required inputs",
            QUERY_DOCUMENT_BUTTONS,
        ),
        (
            false,
            "input:optional",
            "optional inputs",
            QUERY_DOCUMENT_BUTTONS,
        ),
        (
            false,
            "input:read-write",
            "read-write text inputs",
            QUERY_DOCUMENT_BUTTONS,
        ),
        (false, "input:read-only", "read-only inputs", 0),
    ] {
        let mut document = Document::new();
        let root = document
            .create_element("main", Vec::new())
            .expect("required-state benchmark root fits document limits");
        document
            .append_child(document.root(), root)
            .expect("required-state benchmark root is detached");
        for _ in 0..QUERY_DOCUMENT_BUTTONS {
            let attributes = if required {
                vec![Attribute::new("required", "")]
            } else {
                Vec::new()
            };
            let input = document
                .create_element("input", attributes)
                .expect("required-state benchmark input fits document limits");
            document
                .append_child(root, input)
                .expect("required-state benchmark input is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let query_fixture = format!(
            "(() => {{ for (let i = 0; i < {QUERY_ALL_PER_EVALUATION}; i++) globalThis.controlStateResult = document.querySelectorAll('{selector}'); return controlStateResult.length === {expected_matches}; }})()"
        );
        for _ in 0..QUERY_ALL_WARMUP_EVALUATIONS {
            black_box(
                runtime
                    .evaluate(black_box(&query_fixture))
                    .expect("control-state querySelectorAll benchmark evaluates"),
            );
        }
        assert_eq!(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("control-state querySelectorAll benchmark evaluates"),
            ScriptValue::Boolean(true),
            "control-state benchmark returns the expected matching inputs"
        );

        let start = Instant::now();
        for _ in 0..QUERY_ALL_MEASURED_EVALUATIONS {
            black_box(
                runtime
                    .evaluate(black_box(&query_fixture))
                    .expect("control-state querySelectorAll benchmark evaluates"),
            );
        }
        let elapsed = start.elapsed();
        let queries = QUERY_ALL_MEASURED_EVALUATIONS * QUERY_ALL_PER_EVALUATION;
        let nanos_per_query = elapsed.as_nanos() / queries as u128;
        println!(
            "query_selector_all_inputs={QUERY_DOCUMENT_BUTTONS} case={name} expected_matches={expected_matches} queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
            elapsed.as_nanos()
        );
    }
}

fn benchmark_query_selector_position() {
    for button_count in [256, 1_024, QUERY_DOCUMENT_BUTTONS] {
        let mut document = Document::new();
        let root = document
            .create_element("main", Vec::new())
            .expect("position benchmark root fits document limits");
        document
            .append_child(document.root(), root)
            .expect("position benchmark root is detached");
        for index in 0..button_count {
            let attributes = if index + 1 == button_count {
                vec![Attribute::new("id", "position-last")]
            } else {
                Vec::new()
            };
            let button = document
                .create_element("button", attributes)
                .expect("position benchmark button fits document limits");
            document
                .append_child(root, button)
                .expect("position benchmark button is detached");
            if index + 1 != button_count {
                let text = document
                    .create_text("content")
                    .expect("position benchmark text fits document limits");
                document
                    .append_child(button, text)
                    .expect("position benchmark text is detached");
            }
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        runtime
            .evaluate(
                "globalThis.expectedPositionLast = document.getElementById('position-last'); globalThis.expectedPositionRoot = document.querySelector('main'); true",
            )
            .expect("position benchmark targets are stored");
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            "main:root",
            "expectedPositionRoot",
            "root querySelector document element",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "main:root",
            1,
            "root querySelectorAll document element",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:root",
            0,
            "root querySelectorAll no match",
        );
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            "button:last-child",
            "expectedPositionLast",
            "last-child querySelector",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:only-child",
            0,
            "only-child querySelectorAll no match",
        );
        let nth_last = format!("button:nth-child({button_count})");
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            &nth_last,
            "expectedPositionLast",
            "nth-child querySelector last match",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:nth-child(0n)",
            0,
            "nth-child querySelectorAll no match",
        );
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            "button:nth-last-child(1)",
            "expectedPositionLast",
            "nth-last-child querySelector last match",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:nth-last-child(0n)",
            0,
            "nth-last-child querySelectorAll no match",
        );
        let nth_of_type_last = format!("button:nth-of-type({button_count})");
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            &nth_of_type_last,
            "expectedPositionLast",
            "nth-of-type querySelector last match",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:nth-of-type(0n)",
            0,
            "nth-of-type querySelectorAll no match",
        );
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            "button:nth-last-of-type(1)",
            "expectedPositionLast",
            "nth-last-of-type querySelector last match",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:nth-last-of-type(0n)",
            0,
            "nth-last-of-type querySelectorAll no match",
        );
        benchmark_query_selector_position_case(
            &mut runtime,
            button_count,
            "button:empty",
            "expectedPositionLast",
            "empty querySelector last match",
        );
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:empty",
            1,
            "empty querySelectorAll single match",
        );
    }

    benchmark_query_selector_mixed_type_position();
    benchmark_query_selector_empty_no_match();
}

fn benchmark_query_selector_mixed_type_position() {
    for element_count in [256, 1_024, QUERY_DOCUMENT_BUTTONS] {
        let mut document = Document::new();
        let root = document
            .create_element("main", Vec::new())
            .expect("mixed-type position benchmark root fits document limits");
        document
            .append_child(document.root(), root)
            .expect("mixed-type position benchmark root is detached");
        for index in 0..element_count {
            let tag_name = if index % 2 == 0 { "button" } else { "span" };
            let element = document
                .create_element(tag_name, Vec::new())
                .expect("mixed-type position benchmark element fits document limits");
            document
                .append_child(root, element)
                .expect("mixed-type position benchmark element is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        benchmark_query_selector_mixed_type_all_case(
            &mut runtime,
            element_count,
            ":nth-of-type(0n)",
            "nth-of-type mixed-tag querySelectorAll no match",
        );
        benchmark_query_selector_mixed_type_all_case(
            &mut runtime,
            element_count,
            ":nth-last-of-type(0n)",
            "nth-last-of-type mixed-tag querySelectorAll no match",
        );
    }
}

fn benchmark_query_selector_mixed_type_all_case(
    runtime: &mut ScriptRuntime,
    element_count: usize,
    selector: &str,
    name: &str,
) {
    let query_fixture = format!(
        "(() => {{ for (let i = 0; i < {QUERY_ALL_PER_EVALUATION}; i++) globalThis.mixedTypePositionQueryAllResult = document.querySelectorAll('{selector}'); return mixedTypePositionQueryAllResult.length === 0; }})()"
    );
    for _ in 0..QUERY_ALL_WARMUP_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("mixed-type position querySelectorAll benchmark fixture evaluates"),
        );
    }
    assert_eq!(
        runtime
            .evaluate(black_box(&query_fixture))
            .expect("mixed-type position querySelectorAll benchmark fixture evaluates"),
        ScriptValue::Boolean(true),
        "mixed-type position querySelectorAll benchmark returns no matches"
    );

    let start = Instant::now();
    for _ in 0..QUERY_ALL_MEASURED_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("mixed-type position querySelectorAll benchmark fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let queries = QUERY_ALL_MEASURED_EVALUATIONS * QUERY_ALL_PER_EVALUATION;
    let nanos_per_query = elapsed.as_nanos() / queries as u128;
    println!(
        "query_selector_all_position_mixed_elements={element_count} case={name} queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
        elapsed.as_nanos()
    );
}

fn benchmark_query_selector_empty_no_match() {
    for button_count in [256, 1_024, QUERY_DOCUMENT_BUTTONS] {
        let mut document = Document::new();
        let root = document
            .create_element("main", Vec::new())
            .expect("empty benchmark root fits document limits");
        document
            .append_child(document.root(), root)
            .expect("empty benchmark root is detached");
        for _ in 0..button_count {
            let button = document
                .create_element("button", Vec::new())
                .expect("empty benchmark button fits document limits");
            let text = document
                .create_text("content")
                .expect("empty benchmark text fits document limits");
            document
                .append_child(root, button)
                .expect("empty benchmark button is detached");
            document
                .append_child(button, text)
                .expect("empty benchmark text is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        benchmark_query_selector_position_all_case(
            &mut runtime,
            button_count,
            "button:empty",
            0,
            "empty querySelectorAll no match",
        );
    }
}

fn benchmark_query_selector_comb() {
    let mut document = Document::new();
    let root = document
        .create_element("main", Vec::new())
        .expect("query comb root fits document limits");
    document
        .append_child(document.root(), root)
        .expect("query comb root is detached");

    let mut branch = root;
    for index in 0..QUERY_COMB_DEPTH {
        let nested = document
            .create_element("div", Vec::new())
            .expect("query comb branch fits document limits");
        document
            .append_child(branch, nested)
            .expect("query comb branch is detached");
        let tooth_attributes = if index == 0 {
            vec![Attribute::new("id", "comb-target")]
        } else {
            Vec::new()
        };
        let tooth = document
            .create_element("span", tooth_attributes)
            .expect("query comb tooth fits document limits");
        document
            .append_child(branch, tooth)
            .expect("query comb tooth is detached");
        branch = nested;
    }
    let deep_target = document
        .create_element("span", vec![Attribute::new("id", "comb-deep-target")])
        .expect("deep query target fits document limits");
    document
        .append_child(branch, deep_target)
        .expect("deep query target is detached");
    let deep_sibling_before = document
        .create_element("span", vec![Attribute::new("id", "deep-sibling-before")])
        .expect("deep sibling predecessor fits document limits");
    let deep_sibling_target = document
        .create_element("span", vec![Attribute::new("id", "deep-sibling-target")])
        .expect("deep sibling target fits document limits");
    document
        .append_child(branch, deep_sibling_before)
        .expect("deep sibling predecessor is detached");
    document
        .append_child(branch, deep_sibling_target)
        .expect("deep sibling target is detached");

    let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
    runtime.bind_document(document).expect("document binds");
    runtime
        .evaluate("globalThis.expectedCombTarget = document.getElementById('comb-target'); globalThis.expectedDeepCombTarget = document.getElementById('comb-deep-target'); globalThis.expectedDeepSiblingTarget = document.getElementById('deep-sibling-target'); true")
        .expect("query comb target is stored");
    benchmark_query_selector_case(
        &mut runtime,
        "#deep-sibling-target",
        "expectedDeepSiblingTarget",
        "deep-sibling simple baseline",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "main div #deep-sibling-before + #deep-sibling-target",
        "expectedDeepSiblingTarget",
        "deep adjacent-sibling match",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "main div #deep-sibling-before ~ #deep-sibling-target",
        "expectedDeepSiblingTarget",
        "deep general-sibling match",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "main div div span#deep-sibling-target:last-child",
        "expectedDeepSiblingTarget",
        "deep chain with last-child",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "span#comb-target",
        "expectedCombTarget",
        "deep-comb last-node match",
    );
    benchmark_query_selector_case(&mut runtime, "button.missing", "null", "deep-comb no match");
    benchmark_query_selector_case(
        &mut runtime,
        "main div div span#comb-deep-target",
        "expectedDeepCombTarget",
        "deep descendant chain",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "main > div div span#comb-deep-target",
        "expectedDeepCombTarget",
        "deep mixed relation chain",
    );
    benchmark_query_selector_case(
        &mut runtime,
        "main div div span.missing",
        "null",
        "deep combinator no match",
    );
    benchmark_query_selector_all_case(
        &mut runtime,
        "main div div span.missing",
        0,
        "deep combinator no match",
    );
}

fn benchmark_query_selector_case(
    runtime: &mut ScriptRuntime,
    selector: &str,
    expected: &str,
    name: &str,
) {
    let query_fixture = format!(
        "(() => {{ let found = false; for (let i = 0; i < {QUERIES_PER_EVALUATION}; i++) found = document.querySelector('{selector}') === {expected}; return found; }})()"
    );
    for _ in 0..QUERY_WARMUP_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("query benchmark fixture evaluates"),
        );
    }
    assert_eq!(
        runtime
            .evaluate(black_box(&query_fixture))
            .expect("query benchmark fixture evaluates"),
        ScriptValue::Boolean(true),
        "query benchmark result matches its expected node or null value"
    );

    let start = Instant::now();
    for _ in 0..QUERY_MEASURED_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("query benchmark fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let queries = QUERY_MEASURED_EVALUATIONS * QUERIES_PER_EVALUATION;
    let nanos_per_query = elapsed.as_nanos() / queries as u128;
    println!(
        "query_selector_buttons={QUERY_DOCUMENT_BUTTONS} case={name} queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
        elapsed.as_nanos()
    );
}

fn benchmark_query_selector_all_case(
    runtime: &mut ScriptRuntime,
    selector: &str,
    expected_length: usize,
    name: &str,
) {
    let query_fixture = format!(
        "(() => {{ for (let i = 0; i < {QUERY_ALL_PER_EVALUATION}; i++) globalThis.queryAllResult = document.querySelectorAll('{selector}'); return queryAllResult.length === {expected_length}; }})()"
    );
    for _ in 0..QUERY_ALL_WARMUP_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("querySelectorAll benchmark fixture evaluates"),
        );
    }
    assert_eq!(
        runtime
            .evaluate(black_box(&query_fixture))
            .expect("querySelectorAll benchmark fixture evaluates"),
        ScriptValue::Boolean(true),
        "querySelectorAll benchmark result matches its expected collection size"
    );

    let start = Instant::now();
    for _ in 0..QUERY_ALL_MEASURED_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("querySelectorAll benchmark fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let queries = QUERY_ALL_MEASURED_EVALUATIONS * QUERY_ALL_PER_EVALUATION;
    let nanos_per_query = elapsed.as_nanos() / queries as u128;
    println!(
        "query_selector_all_buttons={QUERY_DOCUMENT_BUTTONS} case={name} queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
        elapsed.as_nanos()
    );
}

fn benchmark_query_selector_position_case(
    runtime: &mut ScriptRuntime,
    button_count: usize,
    selector: &str,
    expected: &str,
    name: &str,
) {
    let query_fixture = format!(
        "(() => {{ let found = false; for (let i = 0; i < {QUERIES_PER_EVALUATION}; i++) found = document.querySelector('{selector}') === {expected}; return found; }})()"
    );
    for _ in 0..QUERY_WARMUP_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("position query benchmark fixture evaluates"),
        );
    }
    assert_eq!(
        runtime
            .evaluate(black_box(&query_fixture))
            .expect("position query benchmark fixture evaluates"),
        ScriptValue::Boolean(true),
        "position querySelector benchmark result matches its expected node"
    );

    let start = Instant::now();
    for _ in 0..QUERY_MEASURED_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("position query benchmark fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let queries = QUERY_MEASURED_EVALUATIONS * QUERIES_PER_EVALUATION;
    let nanos_per_query = elapsed.as_nanos() / queries as u128;
    println!(
        "query_selector_position_buttons={button_count} case={name} queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
        elapsed.as_nanos()
    );
}

fn benchmark_query_selector_position_all_case(
    runtime: &mut ScriptRuntime,
    button_count: usize,
    selector: &str,
    expected_length: usize,
    name: &str,
) {
    let query_fixture = format!(
        "(() => {{ for (let i = 0; i < {QUERY_ALL_PER_EVALUATION}; i++) globalThis.positionQueryAllResult = document.querySelectorAll('{selector}'); return positionQueryAllResult.length === {expected_length}; }})()"
    );
    for _ in 0..QUERY_ALL_WARMUP_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("position querySelectorAll benchmark fixture evaluates"),
        );
    }
    assert_eq!(
        runtime
            .evaluate(black_box(&query_fixture))
            .expect("position querySelectorAll benchmark fixture evaluates"),
        ScriptValue::Boolean(true),
        "position querySelectorAll benchmark result matches its expected collection size"
    );

    let start = Instant::now();
    for _ in 0..QUERY_ALL_MEASURED_EVALUATIONS {
        black_box(
            runtime
                .evaluate(black_box(&query_fixture))
                .expect("position querySelectorAll benchmark fixture evaluates"),
        );
    }
    let elapsed = start.elapsed();
    let queries = QUERY_ALL_MEASURED_EVALUATIONS * QUERY_ALL_PER_EVALUATION;
    let nanos_per_query = elapsed.as_nanos() / queries as u128;
    println!(
        "query_selector_all_position_buttons={button_count} case={name} queries={queries} elapsed_ns={} ns_per_query={nanos_per_query}",
        elapsed.as_nanos()
    );
}
