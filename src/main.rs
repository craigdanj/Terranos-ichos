//! Terranos — a polyphonic wavetable synthesizer.
//! Audio: Ichos. UI: crug.

use std::sync::Arc;
use ichos::standalone::Session;
use terranos::plugin::Terranos;
use terranos::{params, render, ui};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1).cloned())
    };
    if args.iter().any(|a| a == "--list-devices") {
        for (i, n) in Session::<Terranos>::output_devices().iter().enumerate() {
            println!("Audio {i}: {n}");
        }
        for (i, n) in Session::<Terranos>::midi_inputs().iter().enumerate() {
            println!("MIDI {i}: {n}");
        }
        return Ok(());
    }
    let (bank, notes) = ui::load_bank()?;
    let params = Arc::new(params::Params::new(bank.factory_count())?);
    if let Some(path) = arg("--render") {
        return render::render_to_file(&path, arg("--preset").as_deref(), &params, &bank);
    }
    ui::standalone::run(ui::standalone::Options {
        params,
        bank,
        device: arg("--device").and_then(|s| s.parse().ok()),
        midi: arg("--midi").and_then(|s| s.parse().ok()),
        no_audio: args.iter().any(|a| a == "--no-audio"),
        screenshot: arg("--screenshot"),
        page: arg("--page"),
        preset: arg("--preset"),
        demo: args.iter().any(|a| a == "--demo"),
        notes,
    })
}
