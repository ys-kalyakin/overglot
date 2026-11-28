//! Render-only overlay benchmark. It does not open a Wayland connection, so it
//! can run in CI and on machines without a compositor.
//!
//!   cargo run --release -p overglot-overlay --example overlay-bench
//!   cargo run --release -p overglot-overlay --example overlay-bench -- --full
//!
//! The `--full` mode uses a fresh `PanelScratch` for every update and therefore
//! measures the full-redraw baseline. The default mode reuses the scratch and
//! measures the incremental path.

use std::time::Instant;

use overglot_core::{OverlayStyle, PanelContent, PanelEntry};
use overglot_overlay::backend::copy_argb;
use overglot_overlay::layout::{PanelScratch, TextRenderer};

const ITERATIONS: usize = 20;
const OUTPUT_WIDTH: u32 = 1920;

fn main() {
    let full = std::env::args().any(|argument| argument == "--full");
    println!("mode={}", if full { "full" } else { "incremental" });
    println!("scale slots first_ms steady_ms copy_ms");

    for scale in [1.0f32, 2.0] {
        for slots in [1usize, 2, 5] {
            let (first_ms, steady_ms, copy_ms) = bench(scale, slots, full);
            println!("{scale:.0} {slots} {first_ms:.3} {steady_ms:.3} {copy_ms:.3}");
        }
    }
}

fn bench(scale: f32, slots: usize, full: bool) -> (f64, f64, f64) {
    let style = scaled_style(scale, slots);
    let output_width = (OUTPUT_WIDTH as f32 * scale).round() as u32;
    let mut renderer = TextRenderer::new();
    let mut scratch = PanelScratch::default();
    let mut canvas = Vec::new();

    let warmup = streaming_panel(slots, 0);
    let mut warm_scratch = PanelScratch::default();
    renderer
        .render_panel_into(&warmup, &style, output_width, &mut warm_scratch)
        .expect("warmup render");

    let mut first = 0.0;
    let mut steady_total = 0.0;
    let mut copy_total = 0.0;
    for step in 1..=ITERATIONS {
        let panel = streaming_panel(slots, step);
        let target = if full {
            &mut warm_scratch
        } else {
            &mut scratch
        };
        if full {
            *target = PanelScratch::default();
        }
        let started = Instant::now();
        let render = renderer
            .render_panel_into(&panel, &style, output_width, target)
            .expect("render");
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        std::hint::black_box(&render);

        let copy_started = Instant::now();
        let pixels = target.pixels().expect("rendered pixels");
        if canvas.len() != pixels.len() {
            canvas.resize(pixels.len(), 0);
        }
        copy_argb(pixels, &mut canvas);
        let copy_elapsed = copy_started.elapsed().as_secs_f64() * 1_000.0;
        std::hint::black_box(&canvas);

        if step == 1 {
            first = elapsed;
        } else {
            steady_total += elapsed;
        }
        copy_total += copy_elapsed;
    }

    (
        first,
        steady_total / (ITERATIONS - 1) as f64,
        copy_total / ITERATIONS as f64,
    )
}

fn scaled_style(scale: f32, slots: usize) -> OverlayStyle {
    let mut style = OverlayStyle {
        font_size: 28.0,
        max_width_px: 900,
        history_slots: (slots - 1) as u32,
        slot_lines: 2,
        ..OverlayStyle::default()
    };
    style.font_size *= scale;
    style.padding *= scale;
    style.corner_radius *= scale;
    style.max_width_px = (style.max_width_px as f32 * scale).round() as u32;
    style
}

fn streaming_panel(slots: usize, step: usize) -> PanelContent {
    let text = format!("Стриминг {}шаг {step}", "слово ".repeat(step + 1));
    let mut entries = Vec::with_capacity(slots);
    for index in 0..slots {
        if index + 1 == slots {
            entries.push(PanelEntry::current(text.clone()));
        } else {
            entries.push(PanelEntry::previous(format!(
                "Предыдущая строка {}",
                index + 1
            )));
        }
    }
    PanelContent::new(entries)
}
