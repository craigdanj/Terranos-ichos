//! Factory and user presets. A preset is a set of parameter-ID → value pairs
//! applied on top of the defaults, so presets stay valid when parameters are added.

use crate::params::*;
use crate::wavetables::Bank;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Preset {
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub values: BTreeMap<String, f32>,
    /// Imported wavetables by name (`"eng1"` → table name), so a preset finds
    /// its table even if the imported tables were added in a different order.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tables: BTreeMap<String, String>,
    /// Descriptive words for searching ("warm", "evolving", "fm"…), lower case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Tags of the factory presets.
fn factory_tags(name: &str) -> &'static [&'static str] {
    match name {
        "Init" => &["basic", "saw"],
        "Prism Pad" => &["wide", "evolving", "bright", "wavetable"],
        "Hyper Lead" => &["bright", "unison", "aggressive", "wavetable"],
        "Vox Morph" => &["vocal", "evolving", "soft", "wavetable"],
        "FM Glass Keys" => &["fm", "bell", "bright", "glassy"],
        "Sync Growl" => &["aggressive", "dark", "warp", "movement"],
        "Digital Pluck" => &["short", "bright", "digital"],
        "Drawbar Drift" => &["organ", "warm", "vintage"],
        "Fold Bass" => &["warp", "gritty", "dark"],
        "Chaos Atmos" => &["noisy", "evolving", "dark", "texture"],
        "Comb Strings" => &["strings", "warm", "soft"],
        "Pulse Arp Bass" => &["analog", "short", "punchy"],
        "Analog Brass" => &["analog", "brass", "vintage", "warm"],
        "FM Tine Piano" => &["fm", "electric piano", "vintage", "soft"],
        "Synced Wobble" => &["tempo sync", "movement", "dark", "lfo"],
        "Arp Sequence" => &["arpeggio", "tempo sync", "analog", "movement"],
        "Granular Choir" => &["granular", "vocal", "evolving", "wide"],
        "Bell Sampler" => &["sampler", "bell", "acoustic"],
        "Deep Earth" => &["drone", "dark", "sub", "evolving"],
        "Tidal Drone" => &["drone", "fm", "slow", "evolving", "mseg"],
        "Monolith" => &["drone", "gritty", "dark", "warp", "tempo sync"],
        "Singing Bowls" => &["drone", "granular", "bell", "meditative", "ambient"],
        "Choir of Ghosts" => &["drone", "granular", "vocal", "dark", "ambient"],
        "Solar Hum" => &["drone", "analog", "warm", "beating"],
        "Aurora" => &["ambient", "evolving", "wide", "bright", "mseg"],
        "Glass Cathedral" => &["ambient", "fm", "glassy", "shimmer", "wide"],
        "Slow Bloom" => &["ambient", "evolving", "soft", "swell"],
        "Frozen Lake" => &["ambient", "granular", "cold", "glassy", "texture"],
        "Velvet Dusk" => &["ambient", "analog", "warm", "soft", "vintage"],
        "Night Sky" => &["ambient", "dark", "evolving", "texture", "random"],
        "Windswept" => &["ambient", "noisy", "texture", "granular", "movement"],
        "Underwater" => &["ambient", "dark", "movement", "filtered", "lfo"],
        _ => &[],
    }
}

/// Every tag in `presets`, sorted, without repeats (categories not included).
pub fn all_tags(presets: &[Preset]) -> Vec<String> {
    let mut t: Vec<String> = presets.iter().flat_map(|p| p.tags.iter().cloned()).collect();
    t.sort();
    t.dedup();
    t
}

/// Split "warm, Bass ,  fm" into clean lower-case tags.
pub fn parse_tags(text: &str) -> Vec<String> {
    let mut t: Vec<String> = text.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    t.dedup();
    t
}

/// Whether `p` matches a search: every word of `query` appears in its name,
/// category or tags, and it carries every tag in `tags`.
pub fn matches(p: &Preset, query: &str, tags: &[String]) -> bool {
    let hay = format!("{} {} {}", p.name, p.category, p.tags.join(" ")).to_lowercase();
    query.split_whitespace().all(|w| hay.contains(&w.to_lowercase())) && tags.iter().all(|t| p.tags.iter().any(|x| x == t))
}

/// A preset's key for favourites: "Category/Name".
pub fn key(p: &Preset) -> String {
    format!("{}/{}", p.category, p.name)
}

/// Favourite presets, kept in `~/.terranos/favourites.json` (shared by the
/// app and the plugin).
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Favourites(pub std::collections::BTreeSet<String>);

impl Favourites {
    pub fn path() -> PathBuf {
        user_dir().parent().map(Path::to_path_buf).unwrap_or_default().join("favourites.json")
    }

    pub fn load_from(path: &Path) -> Self {
        Favourites(std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&self.0).map_err(std::io::Error::other)?)
    }

    pub fn contains(&self, p: &Preset) -> bool {
        self.0.contains(&key(p))
    }

    /// Add or remove `p`; returns whether it is now a favourite.
    pub fn toggle(&mut self, p: &Preset) -> bool {
        let k = key(p);
        if !self.0.remove(&k) {
            self.0.insert(k);
            true
        } else {
            false
        }
    }
}

/// Macro routes shared by every factory sound so the four macros always do something.
fn macro_routes(v: &mut Vec<(String, f32)>) {
    let r = |s: usize, d: usize| format!("mod.{s}.{d}");
    v.push((r(SRC_MACRO, D_CUT[0]), 0.5)); // M1 TONE
    v.push((r(SRC_MACRO + 1, D_POS[0]), 0.6)); // M2 MORPH
    v.push((r(SRC_MACRO + 1, D_POS[1]), 0.6));
    v.push((r(SRC_MACRO + 2, D_WARP[0]), 0.8)); // M3 WARP
    v.push((r(SRC_MACRO + 3, D_DETUNE), 0.8)); // M4 WIDTH
}

pub(crate) fn route(s: usize, d: usize, a: f32) -> (String, f32) {
    (format!("mod.{s}.{d}"), a)
}

/// Settings for MSEG `n` (1 or 2): mode (0 ENV, 1 LOOP), length in seconds
/// and its points (x, y, curve).
pub(crate) fn mseg(n: usize, mode: f32, time: f32, pts: &[(f32, f32, f32)]) -> Vec<(String, f32)> {
    let mut v = vec![
        (format!("mseg{n}.mode"), mode),
        (format!("mseg{n}.time"), time),
        (format!("mseg{n}.points"), pts.len() as f32),
    ];
    for (i, &(x, y, c)) in pts.iter().enumerate() {
        v.push((format!("mseg{n}.p{}.x", i + 1), x));
        v.push((format!("mseg{n}.p{}.y", i + 1), y));
        v.push((format!("mseg{n}.p{}.curve", i + 1), c));
    }
    v
}

/// Slow drones and ambient pads: long envelopes, wide engines, deep space.
fn drones_and_pads() -> Vec<Preset> {
    // a big, soft room shared by most of them
    let space = |mix: f32, decay: f32| {
        vec![
            kv("fx.reverb.on", 1.0),
            kv("fx.reverb.mix", mix),
            kv("fx.reverb.rt60", decay),
            kv("fx.reverb.damping_hz", 4500.0),
            kv("fx.reverb.predelay_ms", 40.0),
            kv("fx.reverb.diffusion", 0.85),
            kv("fx.reverb.modulation", 0.6),
        ]
    };
    let with = |mut a: Vec<(String, f32)>, b: Vec<(String, f32)>| {
        a.extend(b);
        a
    };
    vec![
        // ---- drones: hold a key (or two) and let them breathe
        make(
            "Deep Earth",
            "Drone",
            with(
                vec![
                    kv("eng1.table", t::HARM),
                    kv("eng1.pos", 0.15),
                    kv("eng1.unison", 5.0),
                    kv("eng1.detune", 0.12),
                    kv("eng1.spread", 0.9),
                    kv("eng2.on", 1.0),
                    kv("eng2.type", ENG_ANALOG as f32),
                    kv("eng2.pos", 0.0),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.level", 0.55),
                    kv("f1.type", 5.0),
                    kv("f1.cutoff", 380.0),
                    kv("f1.res", 0.35),
                    kv("f1.drive", 0.3),
                    kv("amp.a", 3.0),
                    kv("amp.d", 1.0),
                    kv("amp.s", 1.0),
                    kv("amp.r", 6.0),
                    kv("lfo1.rate", 0.04),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo2.rate", 0.11),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_CUT[0], 0.18),
                    route(SRC_LFO2, D_POS[0], 0.25),
                    route(SRC_LFO1, D_PAN, 0.2),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.35, 9.0),
            ),
        ),
        make(
            "Tidal Drone",
            "Drone",
            with(
                with(
                    vec![
                        kv("eng1.type", ENG_FM as f32),
                        kv("eng1.table", t::BASIC),
                        kv("eng1.pos", 0.0),
                        kv("eng1.fm_ratio", 1.0),
                        kv("eng1.warp", 0.15),
                        kv("eng1.unison", 3.0),
                        kv("eng1.detune", 0.1),
                        kv("eng1.spread", 0.8),
                        kv("eng2.on", 1.0),
                        kv("eng2.table", t::VOWELS),
                        kv("eng2.pos", 0.3),
                        kv("eng2.coarse", 7.0),
                        kv("eng2.level", 0.3),
                        kv("eng2.unison", 3.0),
                        kv("f1.cutoff", 1400.0),
                        kv("f1.res", 0.2),
                        kv("amp.a", 2.5),
                        kv("amp.s", 1.0),
                        kv("amp.r", 7.0),
                        // the tide: MSEG 2 rises and falls over 16 seconds
                        route(SRC_MSEG + 1, D_WARP[0], 0.45),
                        route(SRC_MSEG + 1, D_CUT[0], 0.3),
                        route(SRC_MSEG + 1, D_POS[1], 0.5),
                        kv("fx.chorus.on", 1.0),
                        kv("fx.chorus.rate_hz", 0.15),
                        kv("fx.chorus.mix", 0.35),
                        kv("fx.delay.on", 0.0),
                    ],
                    mseg(2, 1.0, 16.0, &[(0.0, 0.0, -0.4), (0.45, 1.0, 0.3), (0.6, 0.85, 0.4), (1.0, 0.0, 0.0)]),
                ),
                space(0.4, 10.0),
            ),
        ),
        make(
            "Monolith",
            "Drone",
            with(
                vec![
                    kv("eng1.table", t::COMB),
                    kv("eng1.pos", 0.4),
                    kv("eng1.warp_mode", 3.0),
                    kv("eng1.warp", 0.25),
                    kv("eng1.unison", 3.0),
                    kv("eng1.detune", 0.08),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::FOLD),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.level", 0.5),
                    kv("f1.type", 0.0),
                    kv("f1.cutoff", 900.0),
                    kv("f1.res", 0.4),
                    kv("amp.a", 1.5),
                    kv("amp.s", 1.0),
                    kv("amp.r", 5.0),
                    kv("lfo1.rate", 0.06),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo1.shape", 1.0),
                    kv("lfo2.sync", 1.0),
                    kv("lfo2.div", 0.0),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_WARP[0], 0.35),
                    route(SRC_LFO2, D_POS[1], 0.4),
                    route(SRC_LFO1, D_CUT[0], 0.15),
                    kv("fx.drive.on", 1.0),
                    kv("fx.drive.type", 2.0),
                    kv("fx.drive.drive", 3.0),
                    kv("fx.drive.mix", 0.4),
                    kv("fx.drive.tone", 0.5),
                    kv("fx.delay.on", 1.0),
                    kv("fx.delay.sync", 1.0),
                    kv("fx.delay.feedback", 0.6),
                    kv("fx.delay.tone", 0.3),
                    kv("fx.delay.mix", 0.25),
                ],
                space(0.3, 7.0),
            ),
        ),
        make(
            "Singing Bowls",
            "Drone",
            with(
                vec![
                    kv("eng1.type", ENG_SAMPLE as f32),
                    kv("eng1.sample", 1.0),
                    kv("eng1.root", 60.0),
                    kv("eng1.smp_mode", 1.0),
                    kv("eng1.pos", 0.08),
                    kv("eng1.warp", 0.8),
                    kv("eng1.density", 45.0),
                    kv("eng1.spray", 0.06),
                    kv("eng1.scan", 0.0),
                    kv("eng1.jitter", 0.08),
                    kv("eng1.level", 1.0),
                    kv("eng1.spread", 0.9),
                    kv("eng2.on", 1.0),
                    kv("eng2.type", ENG_SAMPLE as f32),
                    kv("eng2.sample", 1.0),
                    kv("eng2.root", 60.0),
                    kv("eng2.smp_mode", 1.0),
                    kv("eng2.pos", 0.2),
                    kv("eng2.warp", 0.7),
                    kv("eng2.density", 25.0),
                    kv("eng2.spray", 0.1),
                    kv("eng2.scan", 0.0),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.fine", 4.0),
                    kv("eng2.level", 0.55),
                    kv("f1.cutoff", 7000.0),
                    kv("f1.res", 0.1),
                    kv("amp.a", 2.0),
                    kv("amp.s", 1.0),
                    kv("amp.r", 7.0),
                    kv("lfo1.rate", 0.07),
                    kv("lfo1.retrig", 0.0),
                    route(SRC_LFO1, D_POS[0], 0.06),
                    route(SRC_LFO1, D_LEVEL[1], 0.2),
                    // gentle compression with make-up gain: grains and noise are airy and quiet
                    kv("fx.comp.on", 1.0),
                    kv("fx.comp.threshold_db", -26.0),
                    kv("fx.comp.ratio", 2.5),
                    kv("fx.comp.attack_ms", 25.0),
                    kv("fx.comp.release_ms", 300.0),
                    kv("fx.comp.makeup_db", 11.0),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.5, 12.0),
            ),
        ),
        make(
            "Choir of Ghosts",
            "Drone",
            with(
                vec![
                    kv("eng1.type", ENG_SAMPLE as f32),
                    kv("eng1.sample", 0.0),
                    kv("eng1.root", 48.0),
                    kv("eng1.smp_mode", 1.0),
                    kv("eng1.pos", 0.5),
                    kv("eng1.warp", 0.72),
                    kv("eng1.density", 60.0),
                    kv("eng1.spray", 0.25),
                    kv("eng1.scan", 0.05),
                    kv("eng1.jitter", 0.25),
                    kv("eng1.level", 1.0),
                    kv("eng1.spread", 1.0),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::VOWELS),
                    kv("eng2.pos", 0.6),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.unison", 5.0),
                    kv("eng2.detune", 0.2),
                    kv("eng2.level", 0.3),
                    kv("f1.type", 0.0),
                    kv("f1.cutoff", 2200.0),
                    kv("f1.res", 0.2),
                    kv("amp.a", 3.5),
                    kv("amp.s", 1.0),
                    kv("amp.r", 8.0),
                    kv("lfo1.rate", 0.05),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo2.rate", 0.13),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_POS[0], 0.25),
                    route(SRC_LFO2, D_POS[1], 0.4),
                    route(SRC_LFO2, D_CUT[0], -0.12),
                    kv("fx.chorus.on", 1.0),
                    kv("fx.chorus.mix", 0.25),
                    // gentle compression with make-up gain: grains and noise are airy and quiet
                    kv("fx.comp.on", 1.0),
                    kv("fx.comp.threshold_db", -26.0),
                    kv("fx.comp.ratio", 2.5),
                    kv("fx.comp.attack_ms", 25.0),
                    kv("fx.comp.release_ms", 300.0),
                    kv("fx.comp.makeup_db", 12.0),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.55, 11.0),
            ),
        ),
        make(
            "Solar Hum",
            "Drone",
            with(
                vec![
                    kv("eng1.type", ENG_ANALOG as f32),
                    kv("eng1.pos", 0.55),
                    kv("eng1.unison", 7.0),
                    kv("eng1.detune", 0.06),
                    kv("eng1.spread", 1.0),
                    kv("eng2.on", 1.0),
                    kv("eng2.type", ENG_ANALOG as f32),
                    kv("eng2.pos", 0.3),
                    kv("eng2.coarse", 7.0),
                    kv("eng2.fine", -3.0),
                    kv("eng2.level", 0.35),
                    kv("noise.level", 0.03),
                    kv("f1.type", 5.0),
                    kv("f1.cutoff", 650.0),
                    kv("f1.res", 0.55),
                    kv("f1.key", 0.4),
                    kv("amp.a", 2.0),
                    kv("amp.s", 1.0),
                    kv("amp.r", 4.5),
                    kv("lfo1.rate", 0.09),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo2.rate", 0.31),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_CUT[0], 0.22),
                    route(SRC_LFO2, D_POS[0], 0.15),
                    route(SRC_LFO2, D_PAN, 0.25),
                    kv("fx.phaser.on", 1.0),
                    kv("fx.phaser.rate_hz", 0.07),
                    kv("fx.phaser.mix", 0.4),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.35, 6.0),
            ),
        ),
        // ---- ambient pads
        make(
            "Aurora",
            "Pad",
            with(
                with(
                    vec![
                        kv("eng1.table", t::VOWELS),
                        kv("eng1.pos", 0.2),
                        kv("eng1.unison", 7.0),
                        kv("eng1.detune", 0.25),
                        kv("eng1.spread", 1.0),
                        kv("eng2.on", 1.0),
                        kv("eng2.table", t::HARM),
                        kv("eng2.pos", 0.6),
                        kv("eng2.coarse", 12.0),
                        kv("eng2.unison", 5.0),
                        kv("eng2.detune", 0.3),
                        kv("eng2.level", 0.35),
                        kv("f1.cutoff", 2600.0),
                        kv("f1.res", 0.15),
                        kv("amp.a", 1.8),
                        kv("amp.d", 2.0),
                        kv("amp.s", 0.9),
                        kv("amp.r", 4.0),
                        // the curtain: MSEG 2 drifts both tables over 12 seconds
                        route(SRC_MSEG + 1, D_POS[0], 0.6),
                        route(SRC_MSEG + 1, D_POS[1], -0.4),
                        route(SRC_LFO2, D_PAN, 0.35),
                        kv("lfo2.rate", 0.2),
                        kv("lfo2.retrig", 0.0),
                        kv("fx.chorus.on", 1.0),
                        kv("fx.chorus.mix", 0.3),
                        kv("fx.delay.on", 1.0),
                        kv("fx.delay.time_ms", 620.0),
                        kv("fx.delay.feedback", 0.45),
                        kv("fx.delay.tone", 0.4),
                        kv("fx.delay.mix", 0.2),
                    ],
                    mseg(2, 1.0, 12.0, &[(0.0, 0.0, -0.3), (0.3, 0.8, 0.2), (0.55, 0.4, -0.2), (0.8, 1.0, 0.3), (1.0, 0.0, 0.0)]),
                ),
                space(0.45, 8.0),
            ),
        ),
        make(
            "Glass Cathedral",
            "Pad",
            with(
                vec![
                    kv("eng1.type", ENG_FM as f32),
                    kv("eng1.table", t::BASIC),
                    kv("eng1.pos", 0.0),
                    kv("eng1.fm_ratio", 6.0),
                    kv("eng1.warp", 0.22),
                    kv("eng1.unison", 3.0),
                    kv("eng1.detune", 0.12),
                    kv("eng1.spread", 1.0),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::HARM),
                    kv("eng2.pos", 0.8),
                    kv("eng2.coarse", 19.0),
                    kv("eng2.level", 0.2),
                    kv("f1.type", 3.0),
                    kv("f1.cutoff", 180.0),
                    kv("f1.res", 0.1),
                    kv("amp.a", 1.2),
                    kv("amp.d", 3.0),
                    kv("amp.s", 0.75),
                    kv("amp.r", 5.0),
                    kv("env2.a", 2.0),
                    kv("env2.d", 4.0),
                    kv("env2.s", 0.3),
                    route(SRC_ENV2, D_WARP[0], 0.25),
                    route(SRC_LFO1, D_PITCH[1], 0.004),
                    kv("lfo1.rate", 4.5),
                    kv("fx.delay.on", 1.0),
                    kv("fx.delay.time_ms", 450.0),
                    kv("fx.delay.feedback", 0.55),
                    kv("fx.delay.tone", 0.8),
                    kv("fx.delay.spread", 1.0),
                    kv("fx.delay.mix", 0.3),
                ],
                space(0.55, 13.0),
            ),
        ),
        make(
            "Slow Bloom",
            "Pad",
            with(
                vec![
                    kv("eng1.table", t::DIGITAL),
                    kv("eng1.pos", 0.1),
                    kv("eng1.unison", 5.0),
                    kv("eng1.detune", 0.2),
                    kv("eng1.spread", 0.9),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::DRAWBARS),
                    kv("eng2.pos", 0.3),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.level", 0.45),
                    kv("f1.type", 0.0),
                    kv("f1.cutoff", 350.0),
                    kv("f1.res", 0.3),
                    kv("amp.a", 2.5),
                    kv("amp.s", 1.0),
                    kv("amp.r", 4.0),
                    // the bloom: ENV 3 opens the filter and the table over 6 seconds
                    kv("env3.a", 6.0),
                    kv("env3.d", 2.0),
                    kv("env3.s", 0.8),
                    kv("env3.r", 4.0),
                    route(SRC_ENV3, D_CUT[0], 0.55),
                    route(SRC_ENV3, D_POS[0], 0.6),
                    route(SRC_VEL, D_CUT[0], 0.1),
                    kv("fx.chorus.on", 1.0),
                    kv("fx.chorus.mix", 0.25),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.4, 7.0),
            ),
        ),
        make(
            "Frozen Lake",
            "Pad",
            with(
                vec![
                    kv("eng1.type", ENG_SAMPLE as f32),
                    kv("eng1.sample", 1.0),
                    kv("eng1.root", 60.0),
                    kv("eng1.smp_mode", 1.0),
                    kv("eng1.pos", 0.02),
                    kv("eng1.warp", 0.45),
                    kv("eng1.density", 90.0),
                    kv("eng1.spray", 0.35),
                    kv("eng1.scan", 0.0),
                    kv("eng1.jitter", 0.35),
                    kv("eng1.spread", 1.0),
                    kv("eng1.level", 1.0),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::COMB),
                    kv("eng2.pos", 0.7),
                    kv("eng2.unison", 3.0),
                    kv("eng2.level", 0.35),
                    kv("f1.type", 3.0),
                    kv("f1.cutoff", 120.0),
                    kv("f1.res", 0.2),
                    kv("amp.a", 1.5),
                    kv("amp.s", 1.0),
                    kv("amp.r", 6.0),
                    kv("lfo1.rate", 0.12),
                    kv("lfo1.retrig", 0.0),
                    route(SRC_LFO1, D_POS[0], 0.08),
                    route(SRC_LFO1, D_POS[1], 0.3),
                    kv("fx.eq.on", 1.0),
                    kv("fx.eq.low_db", -6.0),
                    kv("fx.eq.high_db", 3.0),
                    // gentle compression with make-up gain: grains and noise are airy and quiet
                    kv("fx.comp.on", 1.0),
                    kv("fx.comp.threshold_db", -26.0),
                    kv("fx.comp.ratio", 2.5),
                    kv("fx.comp.attack_ms", 25.0),
                    kv("fx.comp.release_ms", 300.0),
                    kv("fx.comp.makeup_db", 12.0),
                    kv("fx.delay.on", 1.0),
                    kv("fx.delay.time_ms", 800.0),
                    kv("fx.delay.feedback", 0.5),
                    kv("fx.delay.mix", 0.2),
                ],
                space(0.5, 11.0),
            ),
        ),
        make(
            "Velvet Dusk",
            "Pad",
            with(
                vec![
                    kv("eng1.type", ENG_ANALOG as f32),
                    kv("eng1.pos", 0.66),
                    kv("eng1.unison", 5.0),
                    kv("eng1.detune", 0.22),
                    kv("eng1.spread", 0.9),
                    kv("eng2.on", 1.0),
                    kv("eng2.type", ENG_ANALOG as f32),
                    kv("eng2.pos", 0.85),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.warp", 0.4),
                    kv("eng2.level", 0.35),
                    kv("f1.type", 0.0),
                    kv("f1.cutoff", 1700.0),
                    kv("f1.res", 0.2),
                    kv("f1.key", 0.5),
                    kv("amp.a", 0.9),
                    kv("amp.d", 1.5),
                    kv("amp.s", 0.85),
                    kv("amp.r", 2.8),
                    kv("env2.a", 1.2),
                    kv("env2.d", 2.0),
                    kv("env2.s", 0.4),
                    route(SRC_ENV2, D_CUT[0], 0.25),
                    route(SRC_LFO1, D_PITCH[0], 0.003),
                    kv("lfo1.rate", 0.4),
                    kv("lfo1.retrig", 0.0),
                    kv("fx.chorus.on", 1.0),
                    kv("fx.chorus.rate_hz", 0.4),
                    kv("fx.chorus.depth_ms", 5.0),
                    kv("fx.chorus.mix", 0.4),
                    kv("fx.delay.on", 0.0),
                    kv("master.volume", 0.86),
                ],
                space(0.3, 5.0),
            ),
        ),
        make(
            "Night Sky",
            "Pad",
            with(
                vec![
                    kv("eng1.table", t::CHAOS),
                    kv("eng1.pos", 0.3),
                    kv("eng1.unison", 3.0),
                    kv("eng1.detune", 0.15),
                    kv("eng1.spread", 1.0),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::PD),
                    kv("eng2.pos", 0.2),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.unison", 3.0),
                    kv("eng2.level", 0.45),
                    kv("f1.type", 0.0),
                    kv("f1.cutoff", 1200.0),
                    kv("f1.res", 0.35),
                    kv("amp.a", 2.0),
                    kv("amp.s", 1.0),
                    kv("amp.r", 5.0),
                    // stars: slow random steps move the chaos table and the filter
                    kv("lfo1.shape", 5.0),
                    kv("lfo1.rate", 0.6),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo2.rate", 0.03),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_POS[0], 0.3),
                    route(SRC_LFO1, D_CUT[0], 0.08),
                    route(SRC_LFO2, D_POS[1], 0.4),
                    route(SRC_RAND, D_PAN, 0.5),
                    kv("fx.delay.on", 1.0),
                    kv("fx.delay.time_ms", 700.0),
                    kv("fx.delay.feedback", 0.6),
                    kv("fx.delay.tone", 0.35),
                    kv("fx.delay.spread", 1.0),
                    kv("fx.delay.mix", 0.3),
                ],
                space(0.5, 12.0),
            ),
        ),
        make(
            "Windswept",
            "Texture",
            with(
                vec![
                    kv("eng1.type", ENG_SAMPLE as f32),
                    kv("eng1.sample", 3.0),
                    kv("eng1.root", 60.0),
                    kv("eng1.smp_mode", 1.0),
                    kv("eng1.pos", 0.3),
                    kv("eng1.warp", 0.85),
                    kv("eng1.density", 30.0),
                    kv("eng1.spray", 0.5),
                    kv("eng1.scan", 0.3),
                    kv("eng1.spread", 1.0),
                    kv("eng2.on", 1.0),
                    kv("eng2.table", t::VOWELS),
                    kv("eng2.pos", 0.5),
                    kv("eng2.level", 0.25),
                    kv("eng2.unison", 5.0),
                    kv("eng2.detune", 0.3),
                    kv("f1.type", 2.0),
                    kv("f1.cutoff", 1200.0),
                    kv("f1.res", 0.45),
                    kv("amp.a", 2.5),
                    kv("amp.s", 1.0),
                    kv("amp.r", 5.0),
                    // gusts: the band-pass sweeps on two slow, unrelated LFOs
                    kv("lfo1.rate", 0.08),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo2.rate", 0.23),
                    kv("lfo2.shape", 1.0),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_CUT[0], 0.35),
                    route(SRC_LFO2, D_CUT[0], 0.15),
                    route(SRC_LFO2, D_PAN, 0.5),
                    route(SRC_LFO1, D_POS[1], 0.4),
                    // gentle compression with make-up gain: grains and noise are airy and quiet
                    kv("fx.comp.on", 1.0),
                    kv("fx.comp.threshold_db", -26.0),
                    kv("fx.comp.ratio", 2.5),
                    kv("fx.comp.attack_ms", 25.0),
                    kv("fx.comp.release_ms", 300.0),
                    kv("fx.comp.makeup_db", 16.0),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.45, 9.0),
            ),
        ),
        make(
            "Underwater",
            "Texture",
            with(
                vec![
                // output trim: the compressor at 1:1 is a clean gain stage
                kv("fx.comp.on", 1.0),
                kv("fx.comp.threshold_db", 0.0),
                kv("fx.comp.ratio", 1.0),
                kv("fx.comp.makeup_db", 5.5),
                    kv("eng1.table", t::SYNC),
                    kv("eng1.pos", 0.2),
                    kv("eng1.unison", 3.0),
                    kv("eng1.detune", 0.1),
                    kv("eng2.on", 1.0),
                    kv("eng2.type", ENG_ANALOG as f32),
                    kv("eng2.pos", 0.0),
                    kv("eng2.coarse", -12.0),
                    kv("eng2.level", 0.5),
                    kv("f1.type", 5.0),
                    kv("f1.cutoff", 500.0),
                    kv("f1.res", 0.6),
                    kv("amp.a", 1.0),
                    kv("amp.s", 1.0),
                    kv("amp.r", 4.0),
                    kv("lfo1.rate", 0.25),
                    kv("lfo1.retrig", 0.0),
                    kv("lfo2.rate", 0.07),
                    kv("lfo2.retrig", 0.0),
                    route(SRC_LFO1, D_CUT[0], 0.2),
                    route(SRC_LFO2, D_POS[0], 0.5),
                    route(SRC_LFO1, D_PITCH[0], 0.006),
                    kv("fx.filter.on", 1.0),
                    kv("fx.filter.type", 0.0),
                    kv("fx.filter.cutoff", 1800.0),
                    kv("fx.filter.res", 0.3),
                    kv("fx.chorus.on", 1.0),
                    kv("fx.chorus.rate_hz", 0.2),
                    kv("fx.chorus.depth_ms", 9.0),
                    kv("fx.chorus.mix", 0.5),
                    kv("fx.phaser.on", 1.0),
                    kv("fx.phaser.rate_hz", 0.1),
                    kv("fx.phaser.mix", 0.35),
                    kv("fx.delay.on", 0.0),
                ],
                space(0.4, 8.0),
            ),
        ),
    ]
}

pub(crate) fn kv(id: &str, v: f32) -> (String, f32) {
    (id.to_string(), v)
}

/// A preset with its tags given here (the library's way; the older factory
/// sounds look theirs up in `factory_tags`).
pub(crate) fn make_tagged(name: &str, category: &str, tags: &[&str], v: Vec<(String, f32)>) -> Preset {
    let mut p = make(name, category, v);
    p.tags = tags.iter().map(|t| t.to_string()).collect();
    p
}

fn make(name: &str, category: &str, mut v: Vec<(String, f32)>) -> Preset {
    if name != "Init" {
        macro_routes(&mut v);
    }
    Preset {
        name: name.into(),
        category: category.into(),
        values: v.into_iter().collect(),
        tables: BTreeMap::new(),
        tags: factory_tags(name).iter().map(|t| t.to_string()).collect(),
    }
}

/// Table indices (see `wavetables::FACTORY`).
pub(crate) mod t {
    pub const BASIC: f32 = 0.0;
    pub const HARM: f32 = 1.0;
    pub const PULSE: f32 = 2.0;
    pub const VOWELS: f32 = 3.0;
    pub const FM: f32 = 4.0;
    pub const SYNC: f32 = 5.0;
    pub const FOLD: f32 = 6.0;
    pub const PD: f32 = 7.0;
    pub const DIGITAL: f32 = 8.0;
    pub const DRAWBARS: f32 = 9.0;
    pub const COMB: f32 = 10.0;
    pub const CHAOS: f32 = 11.0;
}

pub fn factory() -> Vec<Preset> {
    let mut all = classic();
    all.extend(drones_and_pads());
    all.extend(crate::library::library());
    all
}

fn classic() -> Vec<Preset> {
    vec![
        make("Init", "Init", vec![]),
        make(
            "Prism Pad",
            "Pad",
            vec![
                kv("eng1.table", t::HARM),
                kv("eng1.pos", 0.3),
                kv("eng1.unison", 5.0),
                kv("eng1.detune", 0.35),
                kv("eng1.spread", 0.8),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::VOWELS),
                kv("eng2.pos", 0.45),
                kv("eng2.level", 0.5),
                kv("eng2.unison", 3.0),
                kv("eng2.coarse", 12.0),
                kv("amp.a", 0.9),
                kv("amp.d", 1.0),
                kv("amp.s", 0.85),
                kv("amp.r", 2.2),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 1900.0),
                kv("f1.res", 0.25),
                kv("env3.a", 2.5),
                kv("env3.d", 3.0),
                kv("env3.s", 0.6),
                route(SRC_ENV3, D_POS[0], 0.5),
                route(SRC_LFO1, D_POS[1], 0.35),
                route(SRC_LFO2, D_PAN, 0.3),
                route(SRC_ENV3, D_CUT[0], 0.25),
                kv("lfo1.rate", 0.18),
                kv("lfo1.retrig", 0.0),
                kv("lfo2.rate", 0.4),
                kv("lfo2.shape", 0.0),
                kv("fx.chorus.on", 1.0),
                kv("fx.reverb.on", 1.0),
                kv("fx.reverb.mix", 0.4),
                kv("fx.reverb.rt60", 5.0),
                kv("fx.delay.on", 0.0),
            ],
        ),
        make(
            "Hyper Lead",
            "Lead",
            vec![
                kv("eng1.table", t::BASIC),
                kv("eng1.pos", 0.67),
                kv("eng1.unison", 7.0),
                kv("eng1.detune", 0.42),
                kv("eng1.spread", 0.85),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::BASIC),
                kv("eng2.pos", 0.67),
                kv("eng2.coarse", 12.0),
                kv("eng2.level", 0.35),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 4200.0),
                kv("f1.res", 0.2),
                kv("f1.key", 0.4),
                kv("env2.a", 0.005),
                kv("env2.d", 0.35),
                kv("env2.s", 0.25),
                route(SRC_ENV2, D_CUT[0], 0.3),
                route(SRC_WHEEL, D_POS[0], -0.4),
                route(SRC_LFO1, D_PITCH[0], 0.012),
                route(SRC_LFO1, D_PITCH[1], 0.012),
                kv("lfo1.rate", 5.5),
                kv("lfo1.retrig", 0.0),
                kv("voice.mode", 2.0),
                kv("voice.glide", 0.08),
                kv("fx.delay.on", 1.0),
                kv("fx.delay.time_ms", 375.0),
                kv("fx.delay.mix", 0.25),
                kv("fx.reverb.mix", 0.18),
            ],
        ),
        make(
            "Vox Morph",
            "Pad",
            vec![
                kv("eng1.table", t::VOWELS),
                kv("eng1.unison", 3.0),
                kv("eng1.detune", 0.2),
                kv("f1.type", 1.0),
                kv("f1.cutoff", 5200.0),
                kv("f1.res", 0.15),
                route(SRC_LFO1, D_POS[0], 0.8),
                route(SRC_WHEEL, D_POS[0], 0.5),
                kv("eng1.pos", 0.1),
                kv("lfo1.shape", 1.0),
                kv("lfo1.rate", 0.35),
                kv("lfo1.retrig", 0.0),
                kv("amp.a", 0.3),
                kv("amp.r", 1.2),
                kv("fx.chorus.on", 1.0),
                kv("fx.reverb.mix", 0.35),
            ],
        ),
        make(
            "FM Glass Keys",
            "Keys",
            vec![
                kv("eng1.table", t::FM),
                kv("eng1.pos", 0.25),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::HARM),
                kv("eng2.pos", 0.05),
                kv("eng2.level", 0.45),
                kv("env2.a", 0.001),
                kv("env2.d", 0.9),
                kv("env2.s", 0.0),
                kv("env2.r", 0.5),
                route(SRC_ENV2, D_POS[0], 0.5),
                route(SRC_VEL, D_POS[0], 0.2),
                kv("amp.a", 0.002),
                kv("amp.d", 1.6),
                kv("amp.s", 0.0),
                kv("amp.r", 1.4),
                kv("amp.velocity", 0.8),
                kv("f1.cutoff", 9000.0),
                kv("f1.type", 1.0),
                kv("fx.reverb.mix", 0.32),
                kv("fx.reverb.rt60", 3.0),
                kv("fx.delay.on", 0.0),
                kv("fx.chorus.on", 1.0),
            ],
        ),
        make(
            "Sync Growl",
            "Bass",
            vec![
                kv("eng1.table", t::SYNC),
                kv("eng1.pos", 0.25),
                kv("eng1.warp_mode", 2.0),
                kv("eng1.warp", 0.15),
                kv("eng1.coarse", -12.0),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::BASIC),
                kv("eng2.pos", 0.0),
                kv("eng2.coarse", -24.0),
                kv("eng2.level", 0.6),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 700.0),
                kv("f1.res", 0.45),
                kv("f1.drive", 0.45),
                kv("env2.a", 0.002),
                kv("env2.d", 0.4),
                kv("env2.s", 0.15),
                route(SRC_ENV2, D_CUT[0], 0.5),
                route(SRC_ENV2, D_WARP[0], 0.55),
                kv("voice.mode", 1.0),
                kv("voice.glide", 0.04),
                kv("amp.r", 0.15),
                kv("fx.drive.on", 1.0),
                kv("fx.drive.drive", 3.0),
                kv("fx.drive.mix", 0.35),
                kv("fx.delay.on", 0.0),
                kv("fx.reverb.on", 0.0),
            ],
        ),
        make(
            "Digital Pluck",
            "Pluck",
            vec![
                kv("eng1.table", t::DIGITAL),
                kv("eng1.pos", 0.35),
                kv("eng1.unison", 2.0),
                kv("eng1.detune", 0.15),
                kv("amp.a", 0.001),
                kv("amp.d", 0.45),
                kv("amp.s", 0.0),
                kv("amp.r", 0.35),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 500.0),
                kv("f1.res", 0.5),
                kv("env2.a", 0.001),
                kv("env2.d", 0.25),
                kv("env2.s", 0.0),
                route(SRC_ENV2, D_CUT[0], 0.6),
                route(SRC_RAND, D_POS[0], 0.15),
                kv("fx.delay.on", 1.0),
                kv("fx.delay.time_ms", 280.0),
                kv("fx.delay.feedback", 0.45),
                kv("fx.delay.mix", 0.3),
            ],
        ),
        make(
            "Drawbar Drift",
            "Keys",
            vec![
                kv("eng1.table", t::DRAWBARS),
                kv("eng1.pos", 0.35),
                route(SRC_LFO1, D_PITCH[0], 0.006),
                kv("lfo1.rate", 6.2),
                kv("lfo1.retrig", 0.0),
                route(SRC_WHEEL, D_POS[0], 0.6),
                kv("amp.a", 0.01),
                kv("amp.r", 0.12),
                kv("f1.cutoff", 12000.0),
                kv("f1.type", 1.0),
                kv("fx.chorus.on", 1.0),
                kv("fx.chorus.depth_ms", 4.0),
                kv("fx.drive.on", 1.0),
                kv("fx.drive.drive", 1.5),
                kv("fx.drive.mix", 0.3),
            ],
        ),
        make(
            "Fold Bass",
            "Bass",
            vec![
                kv("eng1.table", t::FOLD),
                kv("eng1.pos", 0.1),
                kv("eng1.coarse", -12.0),
                kv("voice.mode", 1.0),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 1200.0),
                kv("f1.res", 0.3),
                kv("env2.d", 0.3),
                kv("env2.s", 0.2),
                route(SRC_ENV2, D_POS[0], 0.45),
                route(SRC_VEL, D_POS[0], 0.2),
                kv("amp.r", 0.12),
                kv("fx.reverb.on", 0.0),
                kv("fx.delay.on", 0.0),
            ],
        ),
        make(
            "Chaos Atmos",
            "Atmos",
            vec![
                // output trim: the compressor at 1:1 is a clean gain stage
                kv("fx.comp.on", 1.0),
                kv("fx.comp.threshold_db", 0.0),
                kv("fx.comp.ratio", 1.0),
                kv("fx.comp.makeup_db", 7.5),
                kv("eng1.table", t::CHAOS),
                kv("eng1.unison", 4.0),
                kv("eng1.detune", 0.3),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::COMB),
                kv("eng2.level", 0.4),
                kv("eng2.coarse", 7.0),
                route(SRC_LFO1, D_POS[0], 0.7),
                kv("lfo1.shape", 5.0),
                kv("lfo1.rate", 1.5),
                kv("lfo1.retrig", 0.0),
                route(SRC_LFO2, D_POS[1], 0.5),
                kv("lfo2.rate", 0.07),
                kv("lfo2.retrig", 0.0),
                kv("noise.level", 0.08),
                kv("amp.a", 1.8),
                kv("amp.r", 4.0),
                kv("filter.routing", 0.0),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 3000.0),
                kv("f2.type", 3.0),
                kv("f2.cutoff", 180.0),
                route(SRC_ENV3, D_CUT[0], 0.35),
                kv("env3.a", 4.0),
                kv("env3.d", 4.0),
                kv("fx.reverb.mix", 0.5),
                kv("fx.reverb.rt60", 9.0),
                kv("fx.phaser.on", 1.0),
                kv("fx.delay.mix", 0.2),
            ],
        ),
        make(
            "Comb Strings",
            "Pad",
            vec![
                kv("eng1.table", t::COMB),
                kv("eng1.pos", 0.2),
                kv("eng1.unison", 4.0),
                kv("eng1.detune", 0.25),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::PD),
                kv("eng2.pos", 0.4),
                kv("eng2.level", 0.35),
                kv("amp.a", 0.45),
                kv("amp.r", 1.4),
                route(SRC_LFO2, D_POS[0], 0.2),
                kv("lfo2.rate", 0.3),
                kv("f1.cutoff", 4000.0),
                kv("f1.type", 1.0),
                kv("fx.chorus.on", 1.0),
                kv("fx.reverb.mix", 0.3),
            ],
        ),
        make(
            "Pulse Arp Bass",
            "Bass",
            vec![
                kv("eng1.table", t::PULSE),
                kv("eng1.pos", 0.2),
                kv("eng1.coarse", -12.0),
                route(SRC_LFO1, D_POS[0], 0.5),
                kv("lfo1.rate", 0.5),
                kv("lfo1.retrig", 0.0),
                kv("amp.a", 0.001),
                kv("amp.d", 0.3),
                kv("amp.s", 0.5),
                kv("amp.r", 0.1),
                kv("f1.cutoff", 1500.0),
                kv("f1.res", 0.35),
                route(SRC_ENV2, D_CUT[0], 0.35),
                kv("env2.d", 0.2),
                kv("env2.s", 0.0),
                kv("fx.delay.time_ms", 187.5),
                kv("fx.delay.mix", 0.2),
            ],
        ),
        make(
            "Analog Brass",
            "Lead",
            vec![
                kv("eng1.type", ENG_ANALOG as f32),
                kv("eng1.pos", 0.5),
                kv("eng1.unison", 3.0),
                kv("eng1.detune", 0.25),
                kv("eng1.spread", 0.7),
                kv("eng2.on", 1.0),
                kv("eng2.type", ENG_ANALOG as f32),
                kv("eng2.pos", 0.85),
                kv("eng2.warp", 0.3),
                kv("eng2.coarse", -12.0),
                kv("eng2.level", 0.4),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 700.0),
                kv("f1.res", 0.15),
                kv("f1.key", 0.5),
                kv("env2.a", 0.06),
                kv("env2.d", 0.5),
                kv("env2.s", 0.45),
                route(SRC_ENV2, D_CUT[0], 0.42),
                route(SRC_VEL, D_CUT[0], 0.15),
                kv("amp.a", 0.03),
                kv("amp.d", 0.6),
                kv("amp.s", 0.85),
                kv("amp.r", 0.3),
                route(SRC_LFO1, D_PITCH[0], 0.008),
                kv("lfo1.rate", 5.0),
                kv("lfo1.retrig", 0.0),
                route(SRC_WHEEL, D_LEVEL[0], 0.0),
                kv("fx.chorus.on", 1.0),
                kv("fx.chorus.mix", 0.2),
                kv("fx.delay.on", 0.0),
                kv("fx.reverb.mix", 0.22),
            ],
        ),
        make(
            "FM Tine Piano",
            "Keys",
            vec![
                kv("eng1.type", ENG_FM as f32),
                kv("eng1.table", t::BASIC),
                kv("eng1.pos", 0.0),
                kv("eng1.fm_ratio", 2.0),
                kv("eng1.warp", 0.12),
                kv("eng2.on", 1.0),
                kv("eng2.type", ENG_FM as f32),
                kv("eng2.table", t::BASIC),
                kv("eng2.pos", 0.0),
                kv("eng2.fm_ratio", 15.0),
                kv("eng2.warp", 0.05),
                kv("eng2.level", 0.25),
                kv("env2.a", 0.001),
                kv("env2.d", 0.9),
                kv("env2.s", 0.05),
                kv("env2.r", 0.4),
                route(SRC_ENV2, D_WARP[0], 0.35),
                route(SRC_ENV2, D_WARP[1], 0.3),
                route(SRC_VEL, D_WARP[0], 0.25),
                route(SRC_ENV2, D_LEVEL[1], 0.6),
                kv("amp.a", 0.001),
                kv("amp.d", 2.5),
                kv("amp.s", 0.25),
                kv("amp.r", 0.5),
                kv("amp.velocity", 0.75),
                kv("f1.cutoff", 9000.0),
                kv("f1.res", 0.0),
                route(SRC_LFO2, D_PAN, 0.25),
                kv("lfo2.shape", 0.0),
                kv("lfo2.rate", 4.5),
                kv("lfo2.retrig", 0.0),
                kv("fx.chorus.on", 1.0),
                kv("fx.chorus.mix", 0.25),
                kv("fx.delay.on", 0.0),
                kv("fx.reverb.mix", 0.2),
            ],
        ),
        make(
            "Synced Wobble",
            "Bass",
            vec![
                kv("eng1.type", ENG_ANALOG as f32),
                kv("eng1.pos", 0.5),
                kv("eng1.coarse", -12.0),
                kv("eng1.unison", 2.0),
                kv("eng1.detune", 0.15),
                kv("eng2.on", 1.0),
                kv("eng2.type", ENG_ANALOG as f32),
                kv("eng2.pos", 1.0),
                kv("eng2.coarse", -24.0),
                kv("eng2.level", 0.5),
                kv("f1.type", 0.0),
                kv("f1.cutoff", 260.0),
                kv("f1.res", 0.55),
                kv("f1.drive", 0.4),
                kv("lfo1.sync", 1.0),
                kv("lfo1.div", 9.0),
                kv("lfo1.shape", 0.0),
                kv("lfo1.retrig", 1.0),
                route(SRC_LFO1, D_CUT[0], 0.45),
                kv("voice.mode", 2.0),
                kv("voice.glide", 0.05),
                kv("amp.a", 0.002),
                kv("amp.s", 1.0),
                kv("amp.r", 0.08),
                kv("fx.drive.on", 1.0),
                kv("fx.drive.drive", 3.0),
                kv("fx.delay.on", 0.0),
                kv("fx.reverb.on", 0.0),
            ],
        ),
        make(
            "Arp Sequence",
            "Sequence",
            vec![
                // output trim: the compressor at 1:1 is a clean gain stage
                kv("fx.comp.on", 1.0),
                kv("fx.comp.threshold_db", 0.0),
                kv("fx.comp.ratio", 1.0),
                kv("fx.comp.makeup_db", 9.0),
                kv("arp.on", 1.0),
                kv("arp.mode", 2.0),
                kv("arp.rate", 12.0),
                kv("arp.octaves", 2.0),
                kv("arp.gate", 0.45),
                kv("arp.swing", 0.2),
                kv("arp.step3.on", 0.0),
                kv("arp.step7.on", 0.0),
                kv("arp.step11.on", 0.0),
                kv("arp.step14.on", 0.0),
                kv("arp.step2.vel", 0.55),
                kv("arp.step4.vel", 0.6),
                kv("arp.step6.vel", 0.5),
                kv("arp.step8.vel", 0.7),
                kv("arp.step10.vel", 0.55),
                kv("arp.step12.vel", 0.6),
                kv("arp.step16.vel", 0.5),
                kv("arp.step13.trans", 12.0),
                kv("arp.step15.trans", 7.0),
                kv("eng1.type", ENG_ANALOG as f32),
                kv("eng1.pos", 0.7),
                kv("eng1.warp", 0.4),
                kv("eng1.unison", 2.0),
                kv("eng1.detune", 0.12),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::DIGITAL),
                kv("eng2.pos", 0.3),
                kv("eng2.coarse", 12.0),
                kv("eng2.level", 0.3),
                kv("amp.a", 0.001),
                kv("amp.d", 0.28),
                kv("amp.s", 0.0),
                kv("amp.r", 0.18),
                kv("amp.velocity", 0.8),
                kv("f1.cutoff", 900.0),
                kv("f1.res", 0.45),
                kv("env2.a", 0.001),
                kv("env2.d", 0.22),
                kv("env2.s", 0.0),
                route(SRC_ENV2, D_CUT[0], 0.45),
                route(SRC_VEL, D_CUT[0], 0.2),
                kv("fx.delay.on", 1.0),
                kv("fx.delay.sync", 1.0),
                kv("fx.delay.div", 10.0),
                kv("fx.delay.mix", 0.25),
                kv("fx.delay.feedback", 0.4),
                kv("fx.reverb.mix", 0.2),
            ],
        ),
        make(
            "Granular Choir",
            "Pad",
            vec![
                // output trim: the compressor at 1:1 is a clean gain stage
                kv("fx.comp.on", 1.0),
                kv("fx.comp.threshold_db", 0.0),
                kv("fx.comp.ratio", 1.0),
                kv("fx.comp.makeup_db", 9.0),
                kv("eng1.type", ENG_SAMPLE as f32),
                kv("eng1.sample", 0.0),
                kv("eng1.smp_mode", 1.0),
                kv("eng1.root", 48.0),
                kv("eng1.pos", 0.25),
                kv("eng1.warp", 0.62),
                kv("eng1.density", 40.0),
                kv("eng1.spray", 0.15),
                kv("eng1.scan", 0.15),
                kv("eng1.jitter", 0.15),
                kv("eng1.spread", 0.8),
                kv("eng2.on", 1.0),
                kv("eng2.table", t::VOWELS),
                kv("eng2.level", 0.25),
                kv("eng2.unison", 3.0),
                kv("amp.a", 0.6),
                kv("amp.s", 1.0),
                kv("amp.r", 1.6),
                kv("f1.cutoff", 5200.0),
                kv("f1.res", 0.15),
                kv("lfo1.rate", 0.15),
                route(SRC_LFO1, D_POS[0], 0.2),
                route(SRC_MSEG + 1, D_CUT[0], 0.15),
                kv("mseg2.time", 6.0),
                kv("fx.chorus.on", 1.0),
                kv("fx.reverb.mix", 0.4),
            ],
        ),
        make(
            "Bell Sampler",
            "Keys",
            vec![
                kv("eng1.type", ENG_SAMPLE as f32),
                kv("eng1.sample", 1.0),
                kv("eng1.smp_mode", 0.0),
                kv("eng1.root", 60.0),
                kv("eng2.on", 1.0),
                kv("eng2.type", ENG_SAMPLE as f32),
                kv("eng2.sample", 2.0),
                kv("eng2.smp_mode", 0.0),
                kv("eng2.root", 45.0),
                kv("eng2.coarse", -12.0),
                kv("eng2.level", 0.45),
                kv("amp.a", 0.001),
                kv("amp.d", 2.5),
                kv("amp.s", 0.0),
                kv("amp.r", 0.6),
                kv("amp.velocity", 0.7),
                kv("f1.cutoff", 9000.0),
                kv("f1.key", 0.5),
                kv("fx.reverb.mix", 0.3),
            ],
        ),
    ]
}

pub fn apply(params: &Params, preset: &Preset) {
    params.reset();
    for (id, v) in &preset.values {
        if let Some(p) = params.by_id(id) {
            let info = p.info();
            let _ = p.set(v.clamp(info.min, info.max));
        }
    }
}

/// Apply a preset, resolving imported tables by name in `bank`.
pub fn apply_with_bank(params: &Params, bank: &Bank, preset: &Preset) {
    apply(params, preset);
    for e in 0..2 {
        if let Some(name) = preset.tables.get(&format!("eng{}", e + 1)) {
            // a missing imported table falls back to the first factory table
            let i = bank.find(name).unwrap_or(0);
            let _ = params.eng[e].table.set(i as f32);
        }
        if let Some(name) = preset.tables.get(&format!("eng{}.sample", e + 1)) {
            let i = bank.find_sample(name).unwrap_or(0);
            let _ = params.eng[e].sample.set(i as f32);
        }
    }
}

pub fn capture(params: &Params, bank: &Bank, name: &str) -> Preset {
    let values = params
        .all
        .iter()
        .filter(|p| (p.get() - p.info().default).abs() > 1e-6)
        .map(|p| (p.info().id.to_string(), p.get()))
        .collect();
    let mut tables = BTreeMap::new();
    for e in 0..2 {
        if let Some(t) = bank.tables.get(idx(&params.eng[e].table)) {
            if t.user {
                tables.insert(format!("eng{}", e + 1), t.name.clone());
            }
        }
        if let Some(smp) = bank.samples.get(idx(&params.eng[e].sample)) {
            if smp.user {
                tables.insert(format!("eng{}.sample", e + 1), smp.name.clone());
            }
        }
    }
    Preset {
        name: name.into(),
        category: "User".into(),
        values,
        tables,
        tags: vec![],
    }
}

// ---------------------------------------------------------------------------
// Randomise
// ---------------------------------------------------------------------------

/// Small xorshift generator for the randomiser (deterministic per seed).
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
    /// Log-uniform between `lo` and `hi`.
    fn log(&mut self, lo: f32, hi: f32) -> f32 {
        lo * (hi / lo).powf(self.next())
    }
    fn chance(&mut self, p: f32) -> bool {
        self.next() < p
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[((self.next() * xs.len() as f32) as usize).min(xs.len() - 1)]
    }
}

/// Settings a "random sound" leaves alone: level, tempo, arpeggiator,
/// performance and playing setup.
fn keeps(id: &str) -> bool {
    ["master.", "clock.", "arp.", "mpe.", "perf.", "voice.quality", "voice.mode", "voice.bend", "macro"].iter().any(|k| id.starts_with(k))
}

/// Build a new, random but playable sound. Deterministic for a given `seed`.
pub fn randomise(params: &Params, bank: &Bank, seed: u32) {
    let kept: Vec<(usize, f32)> = params.all.iter().enumerate().filter(|(_, p)| keeps(p.info().id)).map(|(i, p)| (i, p.get())).collect();
    params.reset();
    for (i, v) in kept {
        let _ = params.all[i].set(v);
    }
    let mut d = Dice(seed.wrapping_mul(0x9E37_79B9) | 1);
    for _ in 0..4 {
        d.next();
    }
    let set = |id: &str, v: f32| {
        if let Some(p) = params.by_id(id) {
            let i = p.info();
            let _ = p.set(v.clamp(i.min, i.max));
        }
    };
    let ntables = bank.factory_count() as f32;
    for e in 1..=2 {
        let k = |s: &str| format!("eng{e}.{s}");
        if e == 2 && !d.chance(0.6) {
            set(&k("on"), 0.0);
            continue;
        }
        set(&k("on"), 1.0);
        let kind = d.pick(&[ENG_WAVE, ENG_WAVE, ENG_WAVE, ENG_ANALOG, ENG_FM, ENG_FM, ENG_SAMPLE]);
        set(&k("type"), kind as f32);
        set(&k("table"), (d.next() * ntables).floor());
        set(&k("pos"), d.next());
        if kind == ENG_SAMPLE {
            let n = crate::samples::FACTORY_SAMPLES.len();
            let si = ((d.next() * n as f32) as usize).min(n - 1);
            set(&k("sample"), si as f32);
            set(&k("root"), bank.samples.get(si).map_or(60.0, |s| s.root));
            set(&k("smp_mode"), if d.chance(0.6) { 1.0 } else { 0.0 });
            set(&k("warp"), d.range(0.3, 0.8));
            set(&k("spray"), d.range(0.0, 0.3));
            set(&k("scan"), d.pick(&[0.0, 0.1, 0.25, 0.5, 1.0]));
        } else {
            if d.chance(0.45) {
                set(&k("warp_mode"), d.pick(&[1.0, 2.0, 3.0]));
                set(&k("warp"), d.range(0.0, 0.6));
            } else if kind == ENG_FM {
                set(&k("warp"), d.range(0.1, 0.6));
                set(&k("fm_ratio"), (d.next() * 8.0).floor());
            }
            set(&k("unison"), d.pick(&[1.0, 1.0, 2.0, 3.0, 5.0, 7.0]));
            set(&k("detune"), d.range(0.05, 0.4));
            set(&k("spread"), d.range(0.3, 1.0));
        }
        if e == 2 {
            set(&k("coarse"), d.pick(&[0.0, 0.0, 12.0, -12.0, 7.0, -5.0]));
            set(&k("fine"), d.range(-8.0, 8.0));
            set(&k("level"), d.range(0.35, 0.7));
        } else {
            set(&k("level"), 0.8);
        }
    }
    if d.chance(0.2) {
        set("noise.level", d.range(0.02, 0.15));
    }
    // filter: mostly low-pass, opened by ENV 2
    set("f1.type", d.pick(&[0.0, 0.0, 1.0, 5.0, 5.0]));
    set("f1.cutoff", d.log(250.0, 6000.0));
    set("f1.res", d.range(0.0, 0.6));
    set("f1.drive", d.range(0.0, 0.4));
    set("f1.key", d.range(0.0, 0.6));
    // envelopes: a pluck, a pad or something between
    let pad = d.chance(0.4);
    set("amp.a", if pad { d.log(0.1, 1.5) } else { d.log(0.001, 0.02) });
    set("amp.d", d.log(0.1, 1.5));
    set("amp.s", if pad { d.range(0.6, 1.0) } else { d.range(0.0, 0.8) });
    set("amp.r", if pad { d.log(0.6, 3.0) } else { d.log(0.05, 0.8) });
    set("env2.a", d.log(0.001, 0.8));
    set("env2.d", d.log(0.05, 2.0));
    set("env2.s", d.range(0.0, 0.6));
    set("env2.r", d.log(0.05, 2.0));
    set("env3.a", d.log(0.01, 2.0));
    set("env3.d", d.log(0.1, 3.0));
    set("lfo1.rate", d.log(0.05, 6.0));
    set("lfo2.rate", d.log(0.1, 8.0));
    set("lfo1.shape", (d.next() * 6.0).floor());
    let r = |s: usize, dd: usize| format!("mod.{s}.{dd}");
    set(&r(SRC_ENV2, D_CUT[0]), d.range(0.2, 0.7));
    // a few more routes for movement
    let srcs = [SRC_ENV2, SRC_ENV2 + 1, SRC_LFO1, SRC_LFO1 + 1, SRC_VEL, SRC_MSEG, SRC_MSEG + 1];
    let dests = [D_CUT[0], D_POS[0], D_POS[1], D_WARP[0], D_LEVEL[1], D_PAN];
    for _ in 0..(d.next() * 4.0) as usize {
        let (s, dd) = (d.pick(&srcs), d.pick(&dests));
        let a = d.range(0.1, 0.5) * if d.chance(0.25) { -1.0 } else { 1.0 };
        set(&r(s, dd), a);
    }
    if d.chance(0.15) {
        set(&r(SRC_LFO1, D_PITCH[0]), d.range(0.005, 0.02)); // a touch of vibrato
    }
    // the factory macro routes, so the macro knobs still do something
    let mut m = vec![];
    macro_routes(&mut m);
    for (id, v) in m {
        set(&id, v);
    }
    // effects
    set("fx.reverb.on", if d.chance(0.75) { 1.0 } else { 0.0 });
    set("fx.reverb.mix", d.range(0.1, 0.35));
    set("fx.delay.on", if d.chance(0.4) { 1.0 } else { 0.0 });
    set("fx.delay.mix", d.range(0.1, 0.3));
    set("fx.chorus.on", if d.chance(0.3) { 1.0 } else { 0.0 });
    if d.chance(0.2) {
        set("fx.drive.on", 1.0);
        set("fx.drive.type", (d.next() * 4.0).floor());
        set("fx.drive.drive", d.range(1.0, 6.0));
        set("fx.drive.mix", d.range(0.2, 0.6));
    }
}

/// Nudge the current sound: every continuous synth setting moves by up to
/// `amount` (0..1) of its range. Switches, tables and routings stay.
pub fn vary(params: &Params, seed: u32, amount: f32) {
    let mut d = Dice(seed.wrapping_mul(0x85EB_CA6B) | 1);
    for p in &params.all {
        let i = p.info();
        let id = i.id;
        let stepped = [".type", ".mode", "table", "sample", "unison", ".on", "sync", "div", "points", ".shape", "routing", "fm_ratio", "warp_mode", "smp_", "root", "coarse", "order", "target", "retrig"]
            .iter()
            .any(|k| id.contains(k));
        let synth = ["eng", "f1.", "f2.", "amp.", "env", "lfo", "noise", "fx."].iter().any(|k| id.starts_with(k));
        if stepped || !synth || keeps(id) || id.starts_with("mseg") || id.ends_with(".mix") && p.get() == 0.0 {
            continue;
        }
        let v = p.get();
        let nv = if i.min > 0.0 && i.max / i.min >= 20.0 {
            v * (i.max / i.min).powf(d.range(-1.0, 1.0) * amount * 0.25)
        } else {
            v + d.range(-1.0, 1.0) * amount * (i.max - i.min) * 0.25
        };
        let _ = p.set(nv.clamp(i.min, i.max));
    }
}

/// `~/.terranos/presets` (or `./presets` if HOME is unset).
pub fn user_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".terranos").join("presets"))
        .unwrap_or_else(|| PathBuf::from("presets"))
}

pub fn save(dir: &Path, preset: &Preset) -> Result<PathBuf, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let safe: String = preset
        .name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{}.json", safe.trim()));
    std::fs::write(&path, serde_json::to_string_pretty(preset)?)?;
    Ok(path)
}

pub fn load_dir(dir: &Path) -> Vec<Preset> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "json")
                && e.metadata().is_ok_and(|m| m.len() < 1 << 20)
            {
                if let Ok(s) = std::fs::read_to_string(&p) {
                    if let Ok(pr) = serde_json::from_str::<Preset>(&s) {
                        out.push(pr);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_ids_all_exist() {
        let p = Params::new(12).unwrap();
        for pr in factory() {
            for id in pr.values.keys() {
                assert!(p.by_id(id).is_some(), "{}: unknown id {id}", pr.name);
            }
        }
    }

    #[test]
    fn tags_search_and_favourites() {
        let all = factory();
        assert!(all.iter().all(|p| !p.tags.is_empty()), "every factory preset is tagged");
        let tags = all_tags(&all);
        assert!(tags.contains(&"fm".to_string()) && tags.windows(2).all(|w| w[0] < w[1]));
        let find = |q: &str, t: &[&str]| -> Vec<String> {
            let t: Vec<String> = t.iter().map(|s| s.to_string()).collect();
            all.iter().filter(|p| matches(p, q, &t)).map(|p| p.name.clone()).collect()
        };
        assert_eq!(find("tine", &[]), vec!["FM Tine Piano"]);
        assert_eq!(find("KEYS fm", &[]), vec!["FM Glass Keys", "FM Tine Piano", "Dream Electric", "Music Box"]);
        assert_eq!(find("", &["granular", "wide"]), vec!["Granular Choir"]);
        assert_eq!(find("", &["drone"]).len(), 6);
        assert_eq!(find("pad", &["vocal", "evolving"]), vec!["Vox Morph", "Granular Choir"]);
        assert!(find("zzz", &[]).is_empty());
        assert_eq!(parse_tags(" Warm, fm ,, big bass "), vec!["warm", "fm", "big bass"]);
        // favourites persist by category/name
        let path = std::env::temp_dir().join(format!("terranos-fav-{}.json", std::process::id()));
        let mut f = Favourites::default();
        assert!(f.toggle(&all[3]));
        assert!(f.contains(&all[3]) && !f.contains(&all[4]));
        f.save_to(&path).unwrap();
        let back = Favourites::load_from(&path);
        assert_eq!(back, f);
        assert!(!f.toggle(&all[3]));
        assert!(Favourites::load_from(&path.with_extension("missing")).0.is_empty());
        let _ = std::fs::remove_file(path);
        // old preset files without tags still load
        let old: Preset = serde_json::from_str(r#"{"name":"x","category":"User","values":{}}"#).unwrap();
        assert!(old.tags.is_empty());
    }

    #[test]
    fn randomise_is_repeatable_and_keeps_the_setup() {
        let bank = crate::wavetables::factory_bank().unwrap();
        let p = Params::new(12).unwrap();
        p.volume.set(0.3).unwrap();
        p.arp.on.set(1.0).unwrap();
        p.bpm.set(97.0).unwrap();
        randomise(&p, &bank, 7);
        let a = capture(&p, &bank, "a").values;
        assert_eq!((p.volume.get(), p.arp.on.get(), p.bpm.get()), (0.3, 1.0, 97.0));
        randomise(&p, &bank, 8);
        assert_ne!(capture(&p, &bank, "b").values, a);
        randomise(&p, &bank, 7);
        assert_eq!(capture(&p, &bank, "c").values, a);
        // vary moves some settings a little and leaves switches alone
        let kind = p.eng[0].kind.get();
        vary(&p, 3, 0.5);
        let b = capture(&p, &bank, "d").values;
        assert_ne!(b, a);
        assert_eq!(p.eng[0].kind.get(), kind);
        let moved = a.iter().filter(|(k, v)| (b[*k] - **v).abs() > 1e-6).count();
        assert!(moved >= 10, "{moved}");
    }

    #[test]
    fn capture_apply_round_trip() {
        let p = Params::new(12).unwrap();
        let bank = crate::wavetables::factory_bank().unwrap();
        apply(&p, &factory()[2]);
        let snap = capture(&p, &bank, "x");
        let json = serde_json::to_string(&snap).unwrap();
        assert!(!json.contains("tables"));
        let back: Preset = serde_json::from_str(&json).unwrap();
        p.reset();
        apply_with_bank(&p, &bank, &back);
        assert_eq!(capture(&p, &bank, "x").values, snap.values);
    }
}

/// A saved MIDI-learn link: controller number → parameter ID (stable across versions).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MidiMapEntry {
    pub cc: u8,
    pub param: String,
    #[serde(default)]
    pub log: bool,
}

/// The current MIDI-learn links, by parameter ID.
pub fn export_midi_map(params: &Params, shared: &crate::dsp::shared::Shared) -> Vec<MidiMapEntry> {
    shared
        .cc_mappings()
        .into_iter()
        .filter_map(|m| params.all.get(m.param).map(|p| MidiMapEntry { cc: m.cc, param: p.info().id.to_string(), log: m.log }))
        .collect()
}

/// Replace the MIDI-learn links with `map` (unknown parameter IDs are skipped).
pub fn import_midi_map(params: &Params, shared: &crate::dsp::shared::Shared, map: &[MidiMapEntry]) {
    shared.clear_all_cc();
    for e in map {
        if let Some(i) = params.all.iter().position(|p| p.info().id == e.param) {
            shared.set_cc(e.cc, i, e.log);
        }
    }
}
