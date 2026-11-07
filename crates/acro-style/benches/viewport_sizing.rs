use std::hint::black_box;
use std::time::Instant;

use acro_dom::Document;
use acro_html::parse;
use acro_style::{MediaViewport, compute_styles_with_linked_stylesheets_for_viewport};

const SAMPLE_COUNT: usize = 7;

fn main() {
    println!(
        "elements,iterations,absolute_us_per_pass,vw_vh_us_per_pass,vmin_vmax_us_per_pass,viewport_calc_us_per_pass"
    );
    for element_count in [128, 512, 2_048, 4_096] {
        let absolute_document = fixture(element_count, "50px", "25px");
        let width_height_document = fixture(element_count, "50vw", "25vh");
        let min_max_document = fixture(element_count, "50vmin", "25vmax");
        let calc_document = fixture(element_count, "calc(50vw + 10px)", "calc(25vh + 4px)");
        let iterations = (32_768 / element_count).max(2);
        let absolute_median = measure(&absolute_document, iterations);
        let width_height_median = measure(&width_height_document, iterations);
        let min_max_median = measure(&min_max_document, iterations);
        let calc_median = measure(&calc_document, iterations);
        println!(
            "{element_count},{iterations},{absolute_median:.3},{width_height_median:.3},{min_max_median:.3},{calc_median:.3}"
        );
    }
}

fn fixture(element_count: usize, width: &str, height: &str) -> Document {
    let mut source = String::from("<main>");
    for _ in 0..element_count {
        source.push_str("<div style='width:");
        source.push_str(width);
        source.push_str(";height:");
        source.push_str(height);
        source.push_str("'></div>");
    }
    source.push_str("</main>");
    parse(&source).expect("generated viewport sizing fixture parses")
}

fn measure(document: &Document, iterations: usize) -> f64 {
    let viewport = MediaViewport::new(800.0, 600.0);
    black_box(
        compute_styles_with_linked_stylesheets_for_viewport(document, &[], viewport)
            .expect("empty linked stylesheet source list is valid"),
    );
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for _ in 0..SAMPLE_COUNT {
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(
                compute_styles_with_linked_stylesheets_for_viewport(document, &[], viewport)
                    .expect("empty linked stylesheet source list is valid"),
            );
        }
        samples.push(start.elapsed().as_nanos() as f64 / iterations as f64 / 1_000.0);
    }
    samples.sort_by(f64::total_cmp);
    samples[SAMPLE_COUNT / 2]
}
