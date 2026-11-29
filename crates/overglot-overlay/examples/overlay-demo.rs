//! Manual KDE overlay check: show one-slot, two-slot, and maximum-height
//! panels, then hide and destroy.
//!
//! cargo run -p overglot-overlay --example overlay-demo

use std::{thread, time::Duration};

use overglot_core::{
    OutputInfo, OverlayBackend, OverlayPosition, OverlayRequest, OverlayStyle, PanelContent,
    PanelEntry, PixelRect,
};

use overglot_overlay::backend::LayerShellOverlayBackend;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output_name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "HDMI-A-1".to_owned());
    let output = OutputInfo::new(output_name, 2560, 1440, 1.0)?;
    let avoid = PixelRect::new(384, 1123, 1792, 230)?;
    let history_slots = std::env::args()
        .nth(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(OverlayStyle::default().history_slots);
    let style = OverlayStyle {
        history_slots,
        ..OverlayStyle::default()
    };
    let request = OverlayRequest::new(output, avoid, style.clone(), OverlayPosition::default())?;
    let mut backend = LayerShellOverlayBackend::new();
    let mut handle = backend.create(request)?;

    println!("showing a one-slot panel for 3 seconds");
    let one = PanelContent::new(vec![PanelEntry::current(
        "Привет, мир! Это проверка оверлея.",
    )]);
    handle.show(&one)?;
    thread::sleep(Duration::from_secs(3));

    println!("showing a two-slot panel for 3 seconds");
    let two = PanelContent::new(vec![
        PanelEntry::previous("Предыдущая строка перевода."),
        PanelEntry::current("Привет, мир! Это проверка оверлея."),
    ]);
    handle.show(&two)?;
    thread::sleep(Duration::from_secs(3));

    println!("showing the maximum-height panel for 10 seconds");
    let max_slots = style.history_slots + 1;
    let mut entries = (0..max_slots - 1)
        .map(|index| PanelEntry::previous(format!("Строка истории {}", index + 1)))
        .collect::<Vec<_>>();
    entries.push(PanelEntry::current("Текущая строка поверх истории."));
    let maximum = PanelContent::new(entries);
    handle.show(&maximum)?;
    thread::sleep(Duration::from_secs(10));

    println!("hiding overlay");
    handle.hide()?;
    thread::sleep(Duration::from_secs(1));

    println!("destroying overlay");
    handle.destroy();
    println!("done");
    Ok(())
}
