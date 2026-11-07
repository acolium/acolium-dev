use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_dom::{Attribute, Document};
use acro_foundation::NodeId;

fn document_with_radio_group(
    node_count: usize,
    radio_node_count: usize,
) -> (Document, NodeId, NodeId) {
    let mut document = Document::new();
    let first = document
        .create_element(
            "input",
            vec![
                Attribute::new("type", "radio"),
                Attribute::new("name", "choice"),
                Attribute::new("checked", ""),
            ],
        )
        .unwrap();
    let second = document
        .create_element(
            "input",
            vec![
                Attribute::new("type", "radio"),
                Attribute::new("name", "choice"),
            ],
        )
        .unwrap();
    document.append_child(document.root(), first).unwrap();
    document.append_child(document.root(), second).unwrap();

    for index in 3..node_count {
        let other = if index <= radio_node_count {
            document
                .create_element(
                    "input",
                    vec![
                        Attribute::new("type", "radio"),
                        Attribute::new("name", "choice"),
                    ],
                )
                .unwrap()
        } else {
            document.create_element("input", vec![]).unwrap()
        };
        document.append_child(document.root(), other).unwrap();
    }
    (document, first, second)
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn iterations(node_count: usize) -> usize {
    match node_count {
        0..=256 => 2_000,
        257..=1_024 => 500,
        1_025..=16_384 => 50,
        _ => 10,
    }
}

fn run_case(node_count: usize, radio_node_count: usize) {
    let (mut document, first, second) = document_with_radio_group(node_count, radio_node_count);
    let repetitions = iterations(node_count);
    for index in 0..4 {
        let target = if index % 2 == 0 { second } else { first };
        black_box(document.set_radio_checkedness(target, true).unwrap());
    }

    let mut samples = Vec::with_capacity(7);
    for _ in 0..7 {
        let started = Instant::now();
        for index in 0..repetitions {
            let target = if index % 2 == 0 { second } else { first };
            black_box(document.set_radio_checkedness(target, true).unwrap());
        }
        samples.push(started.elapsed() / repetitions as u32);
    }

    let stats = document.memory_stats();
    let state_bytes = stats.checkedness_state_bytes;
    let radio_index_capacity_bytes = stats.radio_node_index_buffer_capacity_bytes;
    assert!(radio_index_capacity_bytes >= radio_node_count * std::mem::size_of::<NodeId>());
    assert_eq!(state_bytes, node_count.div_ceil(4));
    println!(
        "{node_count},{radio_node_count},{:.3},{radio_index_capacity_bytes},{state_bytes}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn explicit_owner_document(node_count: usize) -> (Document, NodeId, NodeId, NodeId) {
    let mut document = Document::new();
    let form = document
        .create_element("form", vec![Attribute::new("id", "owner")])
        .unwrap();
    let first = document
        .create_element(
            "input",
            vec![
                Attribute::new("type", "radio"),
                Attribute::new("name", "choice"),
                Attribute::new("form", "owner"),
                Attribute::new("checked", ""),
            ],
        )
        .unwrap();
    let second = document
        .create_element(
            "input",
            vec![
                Attribute::new("type", "radio"),
                Attribute::new("name", "choice"),
                Attribute::new("form", "owner"),
            ],
        )
        .unwrap();
    document.append_child(document.root(), form).unwrap();
    document.append_child(document.root(), first).unwrap();
    document.append_child(document.root(), second).unwrap();
    while document.len() < node_count {
        let filler = document.create_element("div", vec![]).unwrap();
        document.append_child(document.root(), filler).unwrap();
    }
    (document, form, first, second)
}

fn run_explicit_owner_selection_case(node_count: usize) {
    let (mut document, _form, first, second) = explicit_owner_document(node_count);
    for index in 0..4 {
        let target = if index % 2 == 0 { second } else { first };
        black_box(document.set_radio_checkedness(target, true).unwrap());
    }

    let repetitions = iterations(node_count);
    let mut samples = Vec::with_capacity(7);
    for _ in 0..7 {
        let started = Instant::now();
        for index in 0..repetitions {
            let target = if index % 2 == 0 { second } else { first };
            black_box(document.set_radio_checkedness(target, true).unwrap());
        }
        samples.push(started.elapsed() / repetitions as u32);
    }

    let stats = document.memory_stats();
    println!(
        "explicit_owner_selection,{node_count},2,{:.3},{},{}",
        median(samples).as_secs_f64() * 1_000_000.0,
        stats.radio_form_owner_index_buffer_capacity_bytes,
        stats.radio_form_owner_index_key_bytes,
    );
}

fn run_owner_id_mutation_case(node_count: usize) {
    let (mut document, form, _first, _second) = explicit_owner_document(node_count);
    let operations_per_sample = 4;
    let mut samples = Vec::with_capacity(7);
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..operations_per_sample {
            document
                .set_element_attribute(form, "id", "changed")
                .unwrap();
            document.set_element_attribute(form, "id", "owner").unwrap();
        }
        samples.push(started.elapsed() / (operations_per_sample * 2) as u32);
    }

    println!(
        "explicit_owner_id_mutation,{node_count},2,{:.3},{},{}",
        median(samples).as_secs_f64() * 1_000_000.0,
        document
            .memory_stats()
            .radio_form_owner_index_buffer_capacity_bytes,
        document.memory_stats().radio_form_owner_index_key_bytes,
    );
}

fn run_connected_subtree_case(radio_count: usize, same_group: bool) {
    let mut samples = Vec::with_capacity(7);
    let mut group_index_capacity_bytes = 0;
    let mut group_index_key_bytes = 0;
    for _ in 0..7 {
        let mut document = Document::new();
        let container = document.create_element("div", vec![]).unwrap();
        for index in 0..radio_count {
            let name = if same_group {
                "choice".to_owned()
            } else {
                format!("choice-{index}")
            };
            let radio = document
                .create_element(
                    "input",
                    vec![
                        Attribute::new("type", "radio"),
                        Attribute::new("name", name),
                        Attribute::new("checked", ""),
                    ],
                )
                .unwrap();
            document.append_child(container, radio).unwrap();
        }

        let started = Instant::now();
        document.append_child(document.root(), container).unwrap();
        samples.push(started.elapsed());
        let stats = document.memory_stats();
        group_index_capacity_bytes = stats.checked_radio_group_index_buffer_capacity_bytes;
        group_index_key_bytes = stats.checked_radio_group_index_key_bytes;
    }

    println!(
        "connected_subtree,{radio_count},{},{:.3},{group_index_capacity_bytes},{group_index_key_bytes}",
        if same_group {
            "same_group"
        } else {
            "unique_groups"
        },
        median(samples).as_secs_f64() * 1_000.0,
    );
}

fn run_individual_insert_case(radio_count: usize, same_group: bool) {
    let mut samples = Vec::with_capacity(7);
    let mut group_index_capacity_bytes = 0;
    let mut group_index_key_bytes = 0;
    for _ in 0..7 {
        let mut document = Document::new();
        let mut radios = Vec::with_capacity(radio_count);
        for index in 0..radio_count {
            let name = if same_group {
                "choice".to_owned()
            } else {
                format!("choice-{index}")
            };
            radios.push(
                document
                    .create_element(
                        "input",
                        vec![
                            Attribute::new("type", "radio"),
                            Attribute::new("name", name),
                            Attribute::new("checked", ""),
                        ],
                    )
                    .unwrap(),
            );
        }

        let started = Instant::now();
        for radio in radios {
            document.append_child(document.root(), radio).unwrap();
        }
        samples.push(started.elapsed());
        let stats = document.memory_stats();
        group_index_capacity_bytes = stats.checked_radio_group_index_buffer_capacity_bytes;
        group_index_key_bytes = stats.checked_radio_group_index_key_bytes;
    }

    println!(
        "individual_insert,{radio_count},{},{:.3},{group_index_capacity_bytes},{group_index_key_bytes}",
        if same_group {
            "same_group"
        } else {
            "unique_groups"
        },
        median(samples).as_secs_f64() * 1_000.0,
    );
}

fn main() {
    println!(
        "document_nodes,radio_nodes,median_microseconds_per_selection,radio_index_capacity_bytes,checkedness_state_bytes"
    );
    for node_count in [64, 256, 1_024, 16_384, 65_536] {
        run_case(node_count, 2);
    }
    run_case(32_768, 32_767);
    println!(
        "operation,document_nodes,radio_nodes,median_microseconds,owner_index_capacity_bytes,owner_index_key_bytes"
    );
    run_explicit_owner_selection_case(65_536);
    run_owner_id_mutation_case(65_536);

    println!(
        "operation,radio_nodes,group_shape,median_milliseconds,group_index_capacity_bytes,group_index_key_bytes"
    );
    for radio_count in [16, 64, 256, 512, 1_024] {
        run_connected_subtree_case(radio_count, true);
        run_connected_subtree_case(radio_count, false);
        run_individual_insert_case(radio_count, true);
        run_individual_insert_case(radio_count, false);
    }
}
