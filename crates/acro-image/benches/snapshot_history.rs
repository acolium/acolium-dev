use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_image::{
    DecodedImage, ImageResourceMemoryStats, ImageResources, ImageResourcesBuilder,
    MAX_IMAGE_SOURCE_BYTES, decode_image,
};

const SNAPSHOT_COUNT: usize = 64;

fn build_history(decoded: &DecodedImage) -> (Vec<ImageResources>, Duration) {
    let started = Instant::now();
    let mut builder = ImageResourcesBuilder::default();
    let mut snapshots = Vec::with_capacity(SNAPSHOT_COUNT);
    let prefix = "x".repeat(MAX_IMAGE_SOURCE_BYTES - 8);
    for index in 0..SNAPSHOT_COUNT {
        let source = format!("{prefix}{index:08}");
        builder.push_decoded(&source, decoded.clone()).unwrap();
        snapshots.push(builder.snapshot());
    }
    let elapsed = started.elapsed();
    (black_box(snapshots), elapsed)
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn main() {
    let decoded = decode_image(include_bytes!("../../../tests/fixtures/intrinsic.jpg")).unwrap();
    let _ = build_history(&decoded);
    let mut durations = Vec::with_capacity(7);
    let mut snapshot_source_bytes = 0;
    let mut latest_snapshot_source_bytes = 0;
    let mut snapshot_entry_capacity_bytes = 0;
    let mut snapshot_record_bytes = 0;
    for _ in 0..7 {
        let (snapshots, elapsed) = build_history(&decoded);
        durations.push(elapsed);
        let totals = snapshots.iter().map(ImageResources::memory_stats).fold(
            ImageResourceMemoryStats::default(),
            |mut total, stats| {
                total.source_key_payload_bytes = total
                    .source_key_payload_bytes
                    .saturating_add(stats.source_key_payload_bytes);
                total.source_entry_capacity_bytes = total
                    .source_entry_capacity_bytes
                    .saturating_add(stats.source_entry_capacity_bytes);
                total.image_record_table_bytes = total
                    .image_record_table_bytes
                    .saturating_add(stats.image_record_table_bytes);
                total
            },
        );
        snapshot_source_bytes = totals.source_key_payload_bytes;
        latest_snapshot_source_bytes = snapshots
            .last()
            .map(ImageResources::memory_stats)
            .unwrap()
            .source_key_payload_bytes;
        snapshot_entry_capacity_bytes = totals.source_entry_capacity_bytes;
        snapshot_record_bytes = totals.image_record_table_bytes;
        black_box(snapshots);
    }

    println!(
        "retained_snapshots,unique_source_names,source_name_bytes,snapshot_key_reference_bytes,latest_snapshot_source_key_payload_bytes,snapshot_index_entry_capacity_bytes,snapshot_record_bytes,median_build_microseconds"
    );
    println!(
        "{SNAPSHOT_COUNT},{SNAPSHOT_COUNT},{MAX_IMAGE_SOURCE_BYTES},{snapshot_source_bytes},{latest_snapshot_source_bytes},{snapshot_entry_capacity_bytes},{snapshot_record_bytes},{:.3}",
        median(durations).as_secs_f64() * 1_000_000.0,
    );
}
