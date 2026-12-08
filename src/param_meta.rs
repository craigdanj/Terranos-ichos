//! How parameters are presented to hosts: grouped names and stepped values.

pub fn group(id: &str) -> &'static str {
    let head = id.split('.').next().unwrap_or("");
    match head {
        "eng1" => "Engine 1",
        "eng2" => "Engine 2",
        "noise" => "Engine 2",
        "f1" => "Filter 1",
        "f2" => "Filter 2",
        "filter" => "Filters",
        "amp" => "Amp",
        "env2" => "Envelope 2",
        "env3" => "Envelope 3",
        "lfo1" => "LFO 1",
        "lfo2" => "LFO 2",
        "macro1" | "macro2" | "macro3" | "macro4" => "Macros",
        "mod" => "Mod Matrix",
        "voice" => "Voice",
        "master" => "Master",
        "perf" => "Performance",
        "clock" => "Clock",
        "arp" => "Arpeggiator",
        "fx" => "Effects",
        _ => "Terranos",
    }
}

/// A full display name: "Engine 1 Position", "ENV 2 > E1 POS", "Arp Step 3 Velocity".
pub fn display_name(id: &str, name: &str) -> String {
    use crate::params::{DESTS, SOURCES};
    let parts: Vec<&str> = id.split('.').collect();
    if parts.first() == Some(&"mod")
        && parts.len() == 3
        && let (Ok(s), Ok(d)) = (parts[1].parse::<usize>(), parts[2].parse::<usize>())
        && let (Some(s), Some(d)) = (SOURCES.get(s), DESTS.get(d))
    {
        return format!("Mod {s} > {d}");
    }
    if parts.first() == Some(&"arp")
        && parts.len() == 3
        && let Some(n) = parts[1].strip_prefix("step")
    {
        let what = name.trim_start_matches("Step ");
        let mut c = what.chars();
        let what = c
            .next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default();
        return format!("Arp Step {n} {what}");
    }
    if parts.first() == Some(&"fx") && parts.len() >= 2 {
        let fx = parts[1];
        let mut c = fx.chars();
        let fx = c
            .next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default();
        if name.eq_ignore_ascii_case(&fx) {
            return format!("{fx} On");
        }
        return format!("{fx} {name}");
    }
    if id.ends_with(".on") && parts.len() == 2 {
        return format!("{} On", group(id));
    }
    match group(id) {
        "Terranos" | "Macros" | "Master" | "Performance" | "Clock" => name.to_string(),
        g => format!("{g} {name}"),
    }
}

/// Parameters that only take whole-number values.
pub fn stepped(id: &str) -> bool {
    const SUFFIX: [&str; 20] = [
        ".type",
        ".table",
        ".warp_mode",
        ".unison",
        ".fm_ratio",
        ".shape",
        ".retrig",
        ".sync",
        ".div",
        ".mode",
        ".rate",
        ".octaves",
        ".latch",
        ".length",
        ".on",
        ".routing",
        ".coarse",
        ".trans",
        ".voices",
        ".stages",
    ];
    if id == "arp.rate" {
        return true;
    }
    if id.ends_with(".rate") {
        return false; // LFO rates are continuous
    }
    SUFFIX.iter().any(|s| id.ends_with(s))
}

