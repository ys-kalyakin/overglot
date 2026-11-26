//! Opens the on-screen region picker on the first advertised output.
//!
//! Run this on a KDE Plasma Wayland session:
//! `cargo run -p overglot-overlay --example picker-demo`
//!
//! Drag over the game, then press Enter or double-click. Esc or a right-click
//! cancels. The selected rectangle is printed as normalized fractions.

use overglot_core::Region;
use overglot_overlay::{
    output::query_outputs,
    picker::{PickerRequest, PickerSession, physical_size},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let outputs = query_outputs()?;
    let output = outputs
        .into_iter()
        .next()
        .ok_or("the compositor advertised no outputs")?;
    let scale = output.scale_factor().round().clamp(1.0, 4.0) as u32;
    let (validation_width, validation_height) =
        physical_size(output.logical_width(), output.logical_height(), scale);
    let request = PickerRequest::new(
        output,
        Region::default(),
        validation_width,
        validation_height,
    )?;
    println!("region picker: drag the subtitle area, Enter to confirm, Esc to cancel");
    let outcome = PickerSession::start(request)?.wait()?;
    println!("{outcome:?}");
    Ok(())
}
