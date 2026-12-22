//! The SYNTH, MOD, ARP and FX pages, and the keyboard under them.

use super::menu::{Kind, Open};
use super::widgets::{
    Row, analog_view, div_knob, envelope, hint, knob, labelled_switch, pointer_in, power,
    right_clicked, sample_view, segmented, source_chip, standing, step_bars, step_toggles,
};
use super::{KEYS, PAGE, Panel};
use crate::dsp::shared::Shared;
use crate::params::*;
use crate::ui::{App, col};
use ichos::vello::layout::columns;
use ichos::vello::paint::alpha;
use ichos::vello::skin::SurfaceKind;
use ichos::vello::{
    Align2, Analyzer, Choice, Color32, EqBand, EqEditor, FilterKind, Goniometer, Icon, IconButton,
    Id, Keyboard, Led, LfoDisplay, LfoShape, Meter, ModMatrix, Module, ModuleRects, MouseCursor,
    NoteEvent, NumberBox, PillButton, Pos2, Rect, Response, Selector, Stroke, Ui, Vec2,
    WavetableView, Wheel, paint_surface,
};

const GAP: f32 = 12.0;

/// Each macro's colour: its knob's ring and its chip.
const MACRO_COLOURS: [Color32; 4] = [
    col::E2,
    Color32::from_rgb(240, 100, 96),
    Color32::from_rgb(246, 160, 64),
    Color32::from_rgb(168, 124, 255),
];
const GREY: Color32 = Color32::from_gray(110);
const F2: Color32 = Color32::from_rgb(240, 130, 200);

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
}

fn caption(ui: &mut Ui<'_>, at: Pos2, text: &str) -> Rect {
    super::widgets::caption(ui, at, text)
}

/// A pill button with its right edge at `right`, centred on `cy`. Returns
/// its response; its left edge is `response.rect.left()`.
fn pill_right(ui: &mut Ui<'_>, text: &str, accent: Color32, right: f32, cy: f32) -> Response {
    let b = PillButton::new(text).accent(accent);
    let size = b.measure(ui);
    let size = Vec2::new(size.x - 10.0, 24.0);
    b.size(size)
        .show(ui, Pos2::new(right - size.x, cy - size.y * 0.5))
}

fn pill_at(ui: &mut Ui<'_>, text: &str, accent: Color32, left: f32, cy: f32) -> Response {
    let b = PillButton::new(text).accent(accent);
    let size = b.measure(ui);
    let size = Vec2::new(size.x - 10.0, 24.0);
    b.size(size).show(ui, Pos2::new(left, cy - size.y * 0.5))
}

/// The knobs spread evenly across `left..right`, labels on `base`.
#[allow(clippy::too_many_arguments)]
fn spread(
    ui: &mut Ui<'_>,
    panel: &mut Panel,
    params: &Params,
    shared: &Shared,
    (left, right): (f32, f32),
    base: f32,
    slots: usize,
    knobs: Vec<super::widgets::PKnob<'_>>,
) {
    let w = (right - left) / slots.max(1) as f32;
    for (i, k) in knobs.into_iter().enumerate() {
        let c = left + w * (i as f32 + 0.5);
        k.show(ui, standing(Pos2::new(c, base)), params, shared, panel);
    }
}

/// A dark box showing `text` with a ▾, that opens a menu. Returns whether it
/// was clicked.
fn dropdown(ui: &mut Ui<'_>, id: impl std::hash::Hash, r: Rect, text: &str) -> bool {
    let drag = super::widgets::hit(ui, ("dropdown", id), r);
    if drag.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    paint_surface(ui, r, 6.0, SurfaceKind::Well);
    let theme = ui.theme().clone();
    let style = theme
        .typography
        .label()
        .size(11.0)
        .weight(450.0)
        .color(theme.palette.text);
    ui.painter().clipped(r.shrink2(Vec2::new(8.0, 0.0)), |p| {
        p.text(
            Pos2::new(r.left() + 9.0, r.center().y),
            Align2::LEFT_CENTER,
            text,
            &style,
        );
    });
    let c = Pos2::new(r.right() - 10.0, r.center().y);
    let colour = if drag.hovered {
        theme.palette.text
    } else {
        theme.palette.text_dim
    };
    ui.painter().polygon(
        &[
            c + Vec2::new(-4.0, -2.0),
            c + Vec2::new(4.0, -2.0),
            c + Vec2::new(0.0, 3.0),
        ],
        colour,
    );
    drag.started
}

/// LFO frequency in Hz (free rate or tempo-synced division).
fn lfo_hz(lp: &LfoParams, bpm: f32) -> f32 {
    if lp.sync.get() > 0.5 {
        1.0 / div_seconds(idx(&lp.div), bpm)
    } else {
        lp.rate.get()
    }
}

/// Playhead of MSEG `i` for the last-played voice, when a note is sounding.
fn mseg_playhead(shared: &Shared, i: usize) -> Option<f32> {
    shared.is_live().then(|| shared.mseg_pos(i))
}

/// The MSEG's TIME knob, or its division when synced.
fn mseg_time<'a>(m: &'a MsegParams, d: f32) -> super::widgets::PKnob<'a> {
    if m.sync.get() > 0.5 {
        div_knob(&m.div, "TIME", d, col::MOD)
    } else {
        knob(&m.time, "TIME", d, col::MOD).log().fmt(|v| {
            if v < 1.0 {
                format!("{:.0} ms", v * 1000.0)
            } else {
                format!("{v:.2} s")
            }
        })
    }
}

/// The MSEG's mode, sync and shapes, in a row from `at`.
fn mseg_options(ui: &mut Ui<'_>, panel: &mut Panel, m: &MsegParams, which: usize, at: Pos2) {
    let seg = Rect::from_min_size(at, Vec2::new(110.0, 24.0));
    segmented(ui, &m.mode, &MSEG_MODES, col::MOD, seg);
    panel.tip(
        ui,
        seg,
        "ENV: play once per note and hold the last point · LOOP: repeat like an LFO",
    );
    let sw = labelled_switch(
        ui,
        &m.sync,
        col::MOD,
        Pos2::new(seg.right() + 14.0, at.y + 2.0),
        "SYNC",
    );
    panel.tip(ui, sw, "Lock the length to the tempo");
    let r = pill_at(ui, "SHAPES", col::MOD, sw.right() + 14.0, seg.center().y);
    if r.clicked {
        panel.menu = Some(Open::new(
            r.rect.left_bottom(),
            Kind::Shapes { mseg: which },
        ));
    }
    panel.tip(ui, r.rect, "Start from a ready-made shape");
}

// ===========================================================================
// SYNTH
// ===========================================================================

pub(crate) fn synth_page(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let (top, mid) = (PAGE.top(), 480.0);
    let w = 452.0;
    let x = PAGE.left();
    engine_module(ui, app, panel, 0, rect(x, top, x + w, mid));
    engine_module(
        ui,
        app,
        panel,
        1,
        rect(x + w + GAP, top, x + 2.0 * w + GAP, mid),
    );
    filter_module(
        ui,
        app,
        panel,
        rect(x + 2.0 * (w + GAP), top, PAGE.right(), mid),
    );
    let (y0, y1) = (mid + GAP, PAGE.bottom());
    amp_module(ui, app, panel, rect(x, y0, x + 330.0, y1));
    modulators_module(ui, app, panel, rect(x + 342.0, y0, x + 762.0, y1));
    macros_module(ui, app, panel, rect(x + 774.0, y0, x + 1064.0, y1));
    voice_module(ui, app, panel, rect(x + 1076.0, y0, PAGE.right(), y1));
}

fn engine_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, e: usize, r: Rect) {
    let accent = if e == 0 { col::E1 } else { col::E2 };
    let (params, shared, bank) = (app.params.clone(), app.shared.clone(), app.bank.clone());
    let ep = &params.eng[e];
    let kind = idx(&ep.kind).min(3);
    let m = Module::new(if e == 0 { "ENGINE 1" } else { "ENGINE 2" }).show(ui, r);
    panel.engine_rects[e] = r;
    let cy = m.header.center().y;

    // header, from the right: power, type, import, edit
    let right = m.header.right();
    power(ui, &ep.on, accent, Pos2::new(right - 13.0, cy));
    let seg = rect(right - 236.0, cy - 12.0, right - 32.0, cy + 12.0);
    segmented(ui, &ep.kind, &ENGINE_TYPES, accent, seg);
    panel.tip(ui, seg, "WAVE: wavetable · ANALOG: virtual-analog shapes · FM: wavetable carrier, sine modulator · SAMPLE: sampler and granular");
    if kind != ENG_ANALOG {
        let at = Pos2::new(seg.left() - 16.0, cy);
        if IconButton::new(Icon::Download)
            .ghost()
            .diameter(26.0)
            .show_at(ui, at)
            .clicked
        {
            if kind == ENG_SAMPLE {
                app.pick_samples(e);
            } else {
                app.pick_wavetables(e);
            }
        }
        let what = if kind == ENG_SAMPLE {
            "Load a sample (.wav)…"
        } else {
            "Import wavetable (.wav)…"
        };
        panel.tip(
            ui,
            Rect::from_center_size(at, Vec2::splat(26.0)),
            format!("{what} — or drop a file on this engine"),
        );
        if matches!(kind, ENG_WAVE | ENG_FM) {
            let b = pill_right(ui, "EDIT", accent, at.x - 16.0, cy);
            if b.clicked {
                app.open_wt_editor(e, Some(idx(&ep.table)), false);
            }
            panel.tip(
                ui,
                b.rect,
                "Open the wavetable editor with this table (right-click the table name for more)",
            );
        }
    }

    let body = m.body;
    if kind == ENG_SAMPLE {
        sample_body(ui, app, panel, e, accent, body);
        return;
    }
    let on = ep.on.get() > 0.5;
    let live = shared.is_live() && on;
    let tint = if on { accent } else { GREY };
    let screen = Rect::from_min_size(body.min, Vec2::new(226.0, 150.0));
    if kind == ENG_ANALOG {
        let lp = live.then(|| shared.live_pos(e));
        let pw = 0.5 - ep.warp.get() * 0.45;
        analog_view(
            ui,
            Rect::from_min_size(body.min, Vec2::new(body.width(), 150.0)),
            ep.pos.get(),
            pw,
            lp,
            tint,
        );
    } else {
        let t = idx(&ep.table).min(bank.tables.len() - 1);
        let mut pos = ep.pos.get();
        let mut view = WavetableView::value(&bank.tables[t].display, &mut pos)
            .accent(tint)
            .label(&bank.tables[t].name);
        if live {
            view = view.live(shared.live_pos(e));
        }
        if view.show(ui, screen).changed {
            let _ = ep.pos.set(pos);
        }
        if right_clicked(ui, screen) {
            let at = ui.input().secondary_pressed.unwrap_or(screen.center());
            panel.menu = Some(Open::new(
                at,
                Kind::Mod {
                    dest: D_POS[e],
                    name: "Position".into(),
                },
            ));
        }
        panel.tip(
            ui,
            screen,
            "Drag to scan the table · right-click to modulate the position",
        );
        let side = rect(
            screen.right() + 12.0,
            body.top(),
            body.right(),
            body.top() + 74.0,
        );
        let mut ti = t;
        let names: Vec<&str> = app.table_names.iter().map(|s| s.as_str()).collect();
        let cap = if bank.tables[t].user {
            "TABLE · IMPORTED"
        } else {
            "TABLE"
        };
        if Selector::new(Choice::index(&mut ti, &names))
            .caption(cap)
            .tint(accent)
            .show(ui, side)
            .changed
        {
            let _ = ep.table.set(ti as f32);
        }
        if right_clicked(ui, side) {
            let at = ui.input().secondary_pressed.unwrap_or(side.center());
            panel.menu = Some(Open::new(
                at,
                Kind::Table {
                    engine: e,
                    table: t,
                },
            ));
        }
        panel.tip(
            ui,
            side,
            "Click the arrows or scroll to change table · right-click to import, edit or make one",
        );
        if kind == ENG_FM {
            let fm = rect(
                side.left(),
                side.bottom() + 8.0,
                side.right(),
                screen.bottom(),
            );
            let mut ri = idx(&ep.ratio).min(FM_RATIO_NAMES.len() - 1);
            if Selector::new(Choice::index(&mut ri, &FM_RATIO_NAMES))
                .caption("FM RATIO")
                .tint(accent)
                .show(ui, fm)
                .changed
            {
                let _ = ep.ratio.set(ri as f32);
            }
            panel.tip(ui, fm, "Modulator frequency as a multiple of the note");
        } else {
            caption(
                ui,
                Pos2::new(side.left() + 2.0, side.bottom() + 20.0),
                "WARP MODE",
            );
            let wm = rect(
                side.left(),
                screen.bottom() - 26.0,
                side.right(),
                screen.bottom(),
            );
            segmented(ui, &ep.warp_mode, &WARP_MODES, accent, wm);
        }
    }
    let (pos_l, warp_l) = match kind {
        ENG_ANALOG => ("SHAPE", "PWM"),
        ENG_FM => ("POSITION", "FM AMT"),
        _ => ("POSITION", "WARP"),
    };
    let base1 = screen.bottom() + 96.0;
    spread(
        ui,
        panel,
        &params,
        &shared,
        (body.left(), body.right()),
        base1,
        6,
        vec![
            knob(&ep.pos, pos_l, 54.0, accent).dest(D_POS[e]),
            knob(&ep.warp, warp_l, 42.0, accent).dest(D_WARP[e]),
            knob(&ep.coarse, "COARSE", 42.0, accent)
                .bipolar()
                .step(1.0)
                .dest(D_PITCH[e]),
            knob(&ep.fine, "FINE", 42.0, accent).bipolar(),
            knob(&ep.level, "LEVEL", 42.0, accent).dest(D_LEVEL[e]),
            knob(&ep.pan, "PAN", 42.0, accent).bipolar(),
        ],
    );
    let mut row2 = vec![
        knob(&ep.unison, "UNISON", 34.0, accent)
            .step(1.0)
            .ticks(7)
            .fmt(|v| format!("{} voice{}", v as u32, if v as u32 == 1 { "" } else { "s" })),
        knob(&ep.detune, "DETUNE", 34.0, accent).dest(D_DETUNE),
        knob(&ep.spread, "SPREAD", 34.0, accent),
    ];
    if e == 1 {
        row2.push(knob(&params.noise, "NOISE", 34.0, Color32::from_gray(200)));
    }
    spread(
        ui,
        panel,
        &params,
        &shared,
        (body.left(), body.right()),
        base1 + 104.0,
        6,
        row2,
    );
}

/// Body of an engine in SAMPLE mode.
fn sample_body(
    ui: &mut Ui<'_>,
    app: &mut App,
    panel: &mut Panel,
    e: usize,
    accent: Color32,
    body: Rect,
) {
    let (params, shared, bank) = (app.params.clone(), app.shared.clone(), app.bank.clone());
    let ep = &params.eng[e];
    let on = ep.on.get() > 0.5;
    let granular = idx(&ep.smp_mode) == 1;
    let tint = if on { accent } else { GREY };
    if bank.samples.is_empty() {
        hint(
            ui,
            Rect::from_min_size(body.min, Vec2::new(body.width(), 20.0)),
            "No samples",
        );
        return;
    }
    let si = idx(&ep.sample).min(bank.samples.len() - 1);
    let smp = &bank.samples[si];
    let screen = Rect::from_min_size(body.min, Vec2::new(226.0, 150.0));
    let mut pos = ep.pos.get();
    let live = (shared.is_live() && on).then(|| shared.live_pos(e));
    let size = 0.01 * 50f32.powf(ep.warp.get());
    let g = granular.then(|| (ep.spray.get(), size / smp.seconds().max(0.01)));
    if sample_view(ui, screen, smp, &mut pos, live, g, tint) {
        let _ = ep.pos.set(pos);
    }
    if right_clicked(ui, screen) {
        let at = ui.input().secondary_pressed.unwrap_or(screen.center());
        panel.menu = Some(Open::new(
            at,
            Kind::Mod {
                dest: D_POS[e],
                name: "Position".into(),
            },
        ));
    }
    let side = rect(
        screen.right() + 12.0,
        body.top(),
        body.right(),
        body.top() + 74.0,
    );
    let names = bank.sample_names();
    let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let mut i = si;
    let cap = if smp.user {
        "SAMPLE · YOURS"
    } else {
        "SAMPLE"
    };
    if Selector::new(Choice::index(&mut i, &names))
        .caption(cap)
        .tint(accent)
        .show(ui, side)
        .changed
    {
        let _ = ep.sample.set(i as f32);
        let _ = ep.root.set(bank.samples[i].root);
    }
    if right_clicked(ui, side) {
        let at = ui.input().secondary_pressed.unwrap_or(side.center());
        panel.menu = Some(Open::new(
            at,
            Kind::Sample {
                engine: e,
                sample: si,
            },
        ));
    }
    panel.tip(ui, side, "Right-click to load or remove a sample");
    caption(
        ui,
        Pos2::new(side.left() + 2.0, side.bottom() + 20.0),
        "MODE",
    );
    let mode = rect(
        side.left(),
        screen.bottom() - 26.0,
        side.right(),
        screen.bottom(),
    );
    segmented(ui, &ep.smp_mode, &SAMPLE_MODES, accent, mode);
    panel.tip(ui, mode, "SAMPLER: plays the recording from POSITION · GRANULAR: a cloud of short grains you can freeze, stretch and scatter");

    let base1 = screen.bottom() + 96.0;
    let mut row1 = vec![
        knob(
            &ep.pos,
            if granular { "POSITION" } else { "START" },
            54.0,
            accent,
        )
        .dest(D_POS[e]),
    ];
    if granular {
        row1.push(
            knob(&ep.warp, "SIZE", 42.0, accent)
                .dest(D_WARP[e])
                .fmt(|v| format!("{:.0} ms", 10.0 * 50f32.powf(v))),
        );
    }
    row1.extend([
        knob(&ep.coarse, "COARSE", 42.0, accent)
            .bipolar()
            .step(1.0)
            .dest(D_PITCH[e]),
        knob(&ep.fine, "FINE", 42.0, accent).bipolar(),
        knob(&ep.level, "LEVEL", 42.0, accent).dest(D_LEVEL[e]),
        knob(&ep.pan, "PAN", 42.0, accent).bipolar(),
    ]);
    let n1 = row1.len();
    spread(
        ui,
        panel,
        &params,
        &shared,
        (body.left(), body.right()),
        base1,
        n1,
        row1,
    );
    let base2 = base1 + 84.0;
    let mut row2 = Vec::new();
    let mut left = body.left();
    if granular {
        row2.extend([
            knob(&ep.density, "DENSITY", 34.0, accent)
                .log()
                .fmt(|v| format!("{v:.0} /s")),
            knob(&ep.spray, "SPRAY", 34.0, accent),
            knob(&ep.scan, "SCAN", 34.0, accent).fmt(|v| format!("{v:+.2}×")),
            knob(&ep.jitter, "JITTER", 34.0, accent),
            knob(&ep.spread, "WIDTH", 34.0, accent),
        ]);
    } else {
        let sw = labelled_switch(
            ui,
            &ep.smp_loop,
            accent,
            Pos2::new(left + 6.0, base2 - 44.0),
            "LOOP",
        );
        panel.tip(ui, sw, "Repeat from START to the end while the key is held");
        left = sw.right() + 10.0;
    }
    row2.push(
        knob(&ep.root, "ROOT", 34.0, accent)
            .step(1.0)
            .fmt(crate::ui::note_name)
            .help(
                "The note at which the sample plays at its own speed (detected when you load it)",
            ),
    );
    if e == 1 {
        row2.push(knob(&params.noise, "NOISE", 34.0, Color32::from_gray(200)));
    }
    let slots = if granular { 7 } else { 4 };
    spread(
        ui,
        panel,
        &params,
        &shared,
        (left, body.right()),
        base2,
        slots,
        row2,
    );
}

fn filter_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let accent = col::FILTER;
    let m = Module::new("FILTERS").show(ui, r);
    let cy = m.header.center().y;
    segmented(
        ui,
        &params.routing,
        &ROUTINGS,
        accent,
        rect(
            m.header.right() - 250.0,
            cy - 12.0,
            m.header.right(),
            cy + 12.0,
        ),
    );
    let body = m.body;

    // response display: drag a node to set cutoff, scroll to set resonance
    let routing = idx(&params.routing);
    let mut bands: Vec<EqBand> = (0..2)
        .map(|i| {
            let f = &params.filt[i];
            let res = f.res.get();
            let (kind, gain, q) = match idx(&f.kind) {
                0 | 1 | 5 => (FilterKind::HighCut, 0.0, 0.5 + res * 6.0),
                2 => (FilterKind::Bell, 12.0, 0.6 + res * 6.0),
                3 => (FilterKind::LowCut, 0.0, 0.5 + res * 6.0),
                _ => (FilterKind::Notch, 0.0, 0.4 + res * 4.0),
            };
            EqBand {
                kind,
                freq: f.cutoff.get(),
                gain_db: gain,
                q,
                enabled: i == 0 || routing != 2,
                color: if i == 0 { accent } else { F2 },
            }
        })
        .collect();
    let before = bands.clone();
    let eq = Rect::from_min_size(body.min, Vec2::new(body.width(), 96.0));
    EqEditor::new(&mut bands)
        .db_range(24.0)
        .accent(Color32::from_gray(235))
        .show(ui, eq);
    panel.tip(
        ui,
        eq,
        "Drag a point to set the cutoff · scroll on it for resonance",
    );
    for i in 0..2 {
        let f = &params.filt[i];
        if (bands[i].freq - before[i].freq).abs() > 1e-3 {
            let _ = f.cutoff.set(bands[i].freq.clamp(20.0, 20_000.0));
        }
        if (bands[i].q - before[i].q).abs() > 1e-4 {
            let notch = matches!(bands[i].kind, FilterKind::Notch);
            let (base, span) = if notch { (0.4, 4.0) } else { (0.5, 6.0) };
            let _ = f.res.set(((bands[i].q - base) / span).clamp(0.0, 1.0));
        }
    }
    let mut y = eq.bottom() + 10.0;
    for i in 0..2 {
        let f = &params.filt[i];
        let c = if i == 0 { accent } else { F2 };
        caption(
            ui,
            Pos2::new(body.left(), y + 12.0),
            if i == 0 { "FILTER 1" } else { "FILTER 2" },
        );
        let seg = rect(body.left() + 74.0, y, body.right(), y + 24.0);
        segmented(ui, &f.kind, &FILTER_TYPES, c, seg);
        panel.tip(ui, seg, "LP24/LP12: low-pass · BP: band-pass · HP: high-pass · NOTCH · LADDER: 4-pole ladder low-pass with saturating resonance");
        let res = knob(&f.res, "RESO", 38.0, c);
        let res = if i == 0 { res.dest(D_RES) } else { res };
        spread(
            ui,
            panel,
            &params,
            &shared,
            (body.left(), body.left() + 360.0),
            y + 110.0,
            4,
            vec![
                knob(&f.cutoff, "CUTOFF", 44.0, c).log().dest(D_CUT[i]),
                res,
                knob(&f.drive, "DRIVE", 38.0, c),
                knob(&f.key, "KEYTRACK", 38.0, c),
            ],
        );
        y += 126.0;
    }
}

fn amp_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let m = Module::new("AMP").show(ui, r);
    Led::new(shared.amp_level())
        .color(col::AMP)
        .radius(4.5)
        .show_at(ui, Pos2::new(m.header.right() - 8.0, m.header.center().y));
    let body = m.body;
    let env = Rect::from_min_size(body.min, Vec2::new(body.width() - 76.0, body.height()));
    envelope(ui, &params.amp, env, col::AMP, "amp");
    knob(&params.velocity, "VELOCITY", 40.0, col::AMP).show(
        ui,
        standing(Pos2::new(body.right() - 34.0, body.top() + 76.0)),
        &params,
        &shared,
        panel,
    );
}

pub(crate) fn modulators_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let m = Module::new("MODULATORS").show(ui, r);
    let tab = app.mod_tab.min(5);
    let src = match tab {
        0 | 1 => SRC_ENV2 + tab,
        2 | 3 => SRC_LFO1 + tab - 2,
        _ => SRC_MSEG + tab - 4,
    };
    let chip_w = super::widgets::chip_size(ui, src).x;
    source_chip(
        ui,
        panel,
        src,
        col::MOD,
        Pos2::new(m.header.right() - chip_w, m.header.center().y - 9.0),
    );
    let body = m.body;
    let mut t = tab;
    let tabs = Rect::from_min_size(body.min, Vec2::new(body.width(), 26.0));
    let labels = ["ENV 2", "ENV 3", "LFO 1", "LFO 2", "MSEG 1", "MSEG 2"];
    if ichos::vello::Segmented::new(Choice::index(&mut t, &labels))
        .accent(col::MOD)
        .show(ui, tabs)
        .changed
    {
        app.mod_tab = t;
    }
    let top = tabs.bottom() + 8.0;
    let row_h = 26.0;
    let content = rect(body.left(), top, body.right(), body.bottom() - row_h - 6.0);
    let live = shared.is_live();
    match tab {
        0 | 1 => {
            let env = rect(content.left(), top, content.right() - 18.0, body.bottom());
            envelope(
                ui,
                &params.env[tab],
                env,
                col::MOD,
                if tab == 0 { "env2" } else { "env3" },
            );
            let v = if live {
                shared.source(SRC_ENV2 + tab)
            } else {
                0.0
            };
            Meter::new(v)
                .colors([(0.0, col::MOD), (0.7, col::MOD), (1.0, Color32::WHITE)])
                .show(
                    ui,
                    rect(content.right() - 10.0, top, content.right(), body.bottom()),
                );
        }
        4 | 5 => {
            let mp = &params.mseg[tab - 4];
            let ed = rect(
                content.left(),
                top,
                content.right() - 70.0,
                content.bottom(),
            );
            super::mseg::mseg_editor(
                ui,
                panel,
                mp,
                ed,
                col::MOD,
                mseg_playhead(&shared, tab - 4),
                &format!("small{tab}"),
            );
            mseg_time(mp, 40.0).show(
                ui,
                standing(Pos2::new(content.right() - 32.0, top + 80.0)),
                &params,
                &shared,
                panel,
            );
            mseg_options(
                ui,
                panel,
                mp,
                tab - 4,
                Pos2::new(body.left(), body.bottom() - 24.0),
            );
        }
        _ => {
            let l = tab - 2;
            let lp = &params.lfo[l];
            let shape = idx(&lp.shape).min(5);
            let phase = app.time * lfo_hz(lp, shared.tempo());
            let disp = rect(
                content.left(),
                top,
                content.right() - 160.0,
                content.bottom(),
            );
            LfoDisplay::new(LfoShape::ALL[shape], phase)
                .cycles(2.0)
                .accent(col::MOD)
                .show(ui, disp);
            let rate = if lp.sync.get() > 0.5 {
                div_knob(&lp.div, "RATE", 40.0, col::MOD)
            } else {
                knob(&lp.rate, "RATE", 40.0, col::MOD).log()
            };
            rate.show(
                ui,
                standing(Pos2::new(disp.right() + 38.0, top + 80.0)),
                &params,
                &shared,
                panel,
            );
            let x = disp.right() + 78.0;
            labelled_switch(ui, &lp.retrig, col::MOD, Pos2::new(x, top + 12.0), "RETRIG");
            let s = labelled_switch(ui, &lp.sync, col::MOD, Pos2::new(x, top + 44.0), "SYNC");
            panel.tip(ui, s, "Lock the rate to the tempo");
            segmented(
                ui,
                &lp.shape,
                &LFO_SHAPES,
                col::MOD,
                rect(
                    body.left(),
                    body.bottom() - 24.0,
                    body.right(),
                    body.bottom(),
                ),
            );
        }
    }
}

fn macros_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let m = Module::new("MACROS").show(ui, r);
    let body = m.body;
    let knobs = ["TONE", "MORPH", "WARP", "WIDTH"]
        .iter()
        .enumerate()
        .map(|(i, name)| knob(&params.macros[i], name, 46.0, MACRO_COLOURS[i]))
        .collect();
    spread(
        ui,
        panel,
        &params,
        &shared,
        (body.left(), body.right()),
        body.top() + 96.0,
        4,
        knobs,
    );
    let w = body.width() / 4.0;
    for i in 0..4 {
        let cw = super::widgets::chip_size(ui, SRC_MACRO + i).x;
        let c = body.left() + w * (i as f32 + 0.5);
        source_chip(
            ui,
            panel,
            SRC_MACRO + i,
            MACRO_COLOURS[i],
            Pos2::new(c - cw * 0.5, body.top() + 122.0),
        );
    }
}

fn voice_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let m = Module::new("VOICE").show(ui, r);
    let cy = m.header.center().y;
    let q = rect(
        m.header.right() - 110.0,
        cy - 12.0,
        m.header.right(),
        cy + 12.0,
    );
    segmented(ui, &params.quality, &QUALITY, col::E2, q);
    panel.tip(ui, q, "Oversampling for warp modes and FM: removes the harsh aliasing on high notes. 2× is a good default; 4× is cleaner but uses more CPU");
    let body = m.body;
    segmented(
        ui,
        &params.mode,
        &VOICE_MODES,
        col::E2,
        Rect::from_min_size(body.min, Vec2::new(body.width(), 26.0)),
    );
    let base = body.top() + 34.0 + 88.0;
    let mut row = Row::new(Pos2::new(body.left(), base), 6.0, &params, &shared);
    row.add(
        ui,
        panel,
        knob(&params.glide, "GLIDE", 40.0, col::E2).fmt(|v| {
            if v <= 0.0005 {
                "Off".into()
            } else {
                format!("{:.0} ms", v * 1000.0)
            }
        }),
    );
    row.add(
        ui,
        panel,
        knob(&params.bend, "BEND", 40.0, col::E2)
            .step(1.0)
            .fmt(|v| format!("±{v:.0} st")),
    );
    let x = row.space(50.0);
    let sw = super::widgets::switch(ui, &params.mpe, col::E2, Pos2::new(x + 4.0, base - 62.0));
    caption(ui, Pos2::new(x + 10.0, base - 10.0), "MPE");
    panel.tip(
        ui,
        sw.rect,
        "MPE: each note on MIDI channels 2–16 gets its own pitch bend, pressure (AFTER) and slide (CC 74). Channel 1 stays global",
    );
    if params.mpe.get() > 0.5 {
        row.add(
            ui,
            panel,
            knob(&params.mpe_bend, "MPE BEND", 40.0, col::E2)
                .step(1.0)
                .fmt(|v| format!("±{v:.0} st"))
                .help("Pitch-bend range of each note (48 is the MPE standard)"),
        );
    }
}

/// The wheels, the keyboard, the performance sources and the output scope.
pub(crate) fn keys_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    debug_assert!(r == KEYS);
    let held = app.shared.held_notes();
    let params = app.params.clone();
    let mut bend = app.pitch_wheel;
    let mut wheel = params.wheel.get();
    let scope = app.analysis.scope(400);
    let m = Module::new("").show(ui, r);
    let body = m.body;
    let (top, bottom) = (body.top(), body.bottom());
    Wheel::pitch(&mut bend)
        .accent(col::E1)
        .show(ui, rect(body.left(), top, body.left() + 30.0, bottom));
    if Wheel::modulation(&mut wheel)
        .accent(col::MOD)
        .show(
            ui,
            rect(body.left() + 40.0, top, body.left() + 70.0, bottom),
        )
        .changed
    {
        let _ = params.wheel.set(wheel);
    }
    let kx = body.left() + 82.0;
    let (_, events) = Keyboard::new(36..=96)
        .held(&held)
        .highlight_color(col::E1)
        .show(ui, rect(kx, top, kx + 36.0 * 24.0, bottom));
    let cx = kx + 36.0 * 24.0 + 14.0;
    let step = (body.height() - 18.0) / 5.0;
    for (i, s) in [SRC_VEL, SRC_KEY, SRC_WHEEL, SRC_AFTER, SRC_SLIDE, SRC_RAND]
        .into_iter()
        .enumerate()
    {
        source_chip(ui, panel, s, col::MOD, Pos2::new(cx, top + i as f32 * step));
    }
    // The output: level meters over the waveform, and the volume beside.
    let out = rect(cx + 90.0, top, body.right() - 76.0, bottom);
    paint_surface(ui, out, 8.0, SurfaceKind::Screen);
    let a = &app.analysis;
    let dim = ui
        .theme()
        .typography
        .scale()
        .size(9.0)
        .color(ui.theme().palette.text_dim);
    for (i, side) in ["L", "R"].into_iter().enumerate() {
        let y = out.top() + 12.0 + i as f32 * 12.0;
        ui.text(
            Pos2::new(out.left() + 10.0, y),
            Align2::CENTER_CENTER,
            side,
            &dim,
        );
        let row = rect(out.left() + 18.0, y - 3.5, out.right() - 10.0, y + 3.5);
        Meter::new(a.peak[i])
            .peak(a.hold[i])
            .segments(48)
            .show(ui, row);
    }
    let wave = rect(
        out.left() + 10.0,
        out.top() + 34.0,
        out.right() - 10.0,
        out.bottom() - 8.0,
    );
    let n = scope.len();
    if n > 1 {
        let (cy, half) = (wave.center().y, wave.height() * 0.5);
        let pts: Vec<Pos2> = scope
            .iter()
            .enumerate()
            .map(|(i, v)| {
                Pos2::new(
                    wave.left() + wave.width() * i as f32 / (n - 1) as f32,
                    cy - v.clamp(-1.0, 1.0) * half,
                )
            })
            .collect();
        let mut p = ui.painter();
        p.clipped(wave, |p| p.glow_curve(&pts, 1.5, col::E2, 4.0));
    }
    let kc = Pos2::new(body.right() - 34.0, body.center().y - 6.0);
    knob(&params.volume, "OUTPUT", 42.0, col::E2).show(
        ui,
        |size| Rect::from_center_size(kc, size),
        &params,
        &app.shared.clone(),
        panel,
    );
    for e in events {
        match e {
            NoteEvent::On { note, velocity } => app
                .host
                .note_on(note, (velocity * 127.0).round().clamp(1.0, 127.0) as u8),
            NoteEvent::Off { note } => app.host.note_off(note),
        }
    }
    if (bend - app.pitch_wheel).abs() > 1e-4 {
        app.pitch_wheel = bend;
        app.host.pitch_bend(bend);
    }
}

// ===========================================================================
// MOD
// ===========================================================================

pub(crate) fn mod_page(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let (top, mid) = (PAGE.top(), 512.0);
    let split = PAGE.right() - 320.0;
    let m = Module::new("MODULATION MATRIX").show(ui, rect(PAGE.left(), top, split - GAP, mid));
    let body = m.body;
    let grid = rect(body.left(), body.top(), body.right(), body.bottom() - 36.0);
    let mut mx: Vec<Vec<f32>> = (0..NS)
        .map(|s| (0..ND).map(|d| params.amount(s, d).get()).collect())
        .collect();
    let before = mx.clone();
    let rows: Vec<Color32> = (0..NS)
        .map(|s| match s.checked_sub(SRC_MACRO) {
            Some(i) if i < 4 => MACRO_COLOURS[i],
            _ => col::MOD,
        })
        .collect();
    ModMatrix::new(&mut mx, &SOURCES, &DESTS)
        .accent(col::MOD)
        .row_colors(&rows)
        .ticks(true)
        .show(ui, grid);
    for s in 0..NS {
        for d in 0..ND {
            if mx[s][d] != before[s][d] {
                let _ = params.amount(s, d).set(mx[s][d]);
            }
        }
    }
    matrix_drop(ui, panel, &params, grid);
    let row_y = body.bottom() - 13.0;
    hint(
        ui,
        rect(body.left(), row_y - 10.0, body.left() + 280.0, row_y + 10.0),
        "Drag a cell up/down · Shift: fine · double-click: clear",
    );
    let mut x = body.right() - FX_MOD_SLOTS as f32 * 196.0 + 10.0;
    for s in 0..FX_MOD_SLOTS {
        let cap = caption(ui, Pos2::new(x, row_y), DESTS[D_FX[s]]);
        let cur = idx(&params.fx_mod[s]);
        let name = if cur == 0 {
            "—".to_string()
        } else {
            let (u, j) = params.fx_targets[cur - 1];
            params.fx_target_name(u, j)
        };
        let dd = rect(cap.right() + 8.0, row_y - 12.0, x + 186.0, row_y + 12.0);
        if dropdown(ui, ("fxslot", s), dd, &name) {
            panel.menu = Some(Open::new(dd.left_bottom(), Kind::FxSlot { slot: s }));
        }
        panel.tip(ui, dd, "FX A–D modulate effect settings: pick a setting here, or drag a source chip onto any knob on the FX page");
        x += 196.0;
    }

    // the sources and what they're doing now
    let sm = Module::new("SOURCES").show(ui, rect(split, top, PAGE.right(), mid));
    let body = sm.body;
    let live = shared.is_live();
    let row_h = body.height() / NS as f32;
    for s in 0..NS {
        let cy = body.top() + row_h * (s as f32 + 0.5);
        let c = if (SRC_MACRO..SRC_MACRO + 4).contains(&s) {
            MACRO_COLOURS[s - SRC_MACRO]
        } else {
            col::MOD
        };
        source_chip(ui, panel, s, c, Pos2::new(body.left(), cy - 9.0));
        let v = if live { shared.source(s) } else { 0.0 };
        let bip = matches!(s, SRC_LFO1 | SRC_LFO2 | SRC_KEY | SRC_RAND);
        let level = if bip { (v + 1.0) * 0.5 } else { v };
        Meter::new(level)
            .colors([(0.0, c), (0.8, c), (1.0, Color32::WHITE)])
            .show(
                ui,
                rect(body.left() + 76.0, cy - 4.5, body.right(), cy + 4.5),
            );
    }

    let y0 = mid + GAP;
    mseg_module(
        ui,
        app,
        panel,
        rect(PAGE.left(), y0, PAGE.left() + 950.0, PAGE.bottom()),
    );
    modulators_module(
        ui,
        app,
        panel,
        rect(PAGE.left() + 962.0, y0, PAGE.right(), PAGE.bottom()),
    );
}

/// A source chip dragged over the matrix routes to the column it's dropped on.
fn matrix_drop(ui: &mut Ui<'_>, panel: &Panel, params: &Params, grid: Rect) {
    let (Some((src, _)), Some(pos)) = (panel.chip, ui.input().pointer) else {
        return;
    };
    if !grid.contains(pos) {
        return;
    }
    // the matrix's own layout: source labels, then ND columns
    let theme = ui.theme().clone();
    let label = theme.typography.label();
    let src_w = SOURCES
        .iter()
        .map(|s| ui.text_size(s, &label).x)
        .fold(0.0, f32::max)
        + 14.0;
    let (head_h, gap) = (22.0, 4.0);
    let cell = Vec2::new(
        (grid.width() - src_w) / ND as f32 - gap,
        (grid.height() - head_h) / NS as f32 - gap,
    );
    let x0 = grid.left() + src_w;
    if pos.x < x0 {
        return;
    }
    let d = (((pos.x - x0) / (cell.x + gap)) as usize).min(ND - 1);
    let cx = x0 + d as f32 * (cell.x + gap);
    let column = rect(cx - 2.0, grid.top(), cx + cell.x + 2.0, grid.bottom());
    let cell_r = Rect::from_min_size(
        Pos2::new(cx, grid.top() + head_h + src as f32 * (cell.y + gap)),
        cell,
    );
    let mut p = ui.painter();
    p.rect_stroke(column, 6.0, Stroke::new(2.0, col::MOD));
    p.rect_stroke(cell_r.expand(1.0), 4.0, Stroke::new(2.0, Color32::WHITE));
    if ui.input().released {
        super::super::controls::drop_source(params, src, d, ui.input().shift);
    }
}

/// The large MSEG module on the MOD page.
fn mseg_module(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel, r: Rect) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let m = Module::new("MSEG").show(ui, r);
    let cy = m.header.center().y;
    let mut t = app.mseg_tab.min(1);
    let tabs = rect(
        m.header.right() - 140.0,
        cy - 12.0,
        m.header.right(),
        cy + 12.0,
    );
    if ichos::vello::Segmented::new(Choice::index(&mut t, &["MSEG 1", "MSEG 2"]))
        .accent(col::MOD)
        .show(ui, tabs)
        .changed
    {
        app.mseg_tab = t;
    }
    let cw = super::widgets::chip_size(ui, SRC_MSEG + t).x;
    source_chip(
        ui,
        panel,
        SRC_MSEG + t,
        col::MOD,
        Pos2::new(tabs.left() - 12.0 - cw, cy - 9.0),
    );
    let body = m.body;
    let mp = &params.mseg[t];
    mseg_options(ui, panel, mp, t, body.min);
    let ed = rect(
        body.left(),
        body.top() + 32.0,
        body.right() - 80.0,
        body.bottom(),
    );
    super::mseg::mseg_editor(
        ui,
        panel,
        mp,
        ed,
        col::MOD,
        mseg_playhead(&shared, t),
        &format!("big{t}"),
    );
    mseg_time(mp, 46.0).show(
        ui,
        standing(Pos2::new(body.right() - 38.0, body.top() + 32.0 + 92.0)),
        &params,
        &shared,
        panel,
    );
}

// ===========================================================================
// ARP
// ===========================================================================

pub(crate) fn arp_page(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let ap = &params.arp;
    let accent = col::ARP;
    let hosted = app.host.host_clock();
    let (top, mid) = (PAGE.top(), 290.0);

    // --- ARPEGGIATOR
    let m = Module::new("ARPEGGIATOR").show(ui, rect(PAGE.left(), top, 640.0, mid));
    let at = Pos2::new(m.header.right() - 13.0, m.header.center().y);
    power(ui, &ap.on, accent, at);
    panel.tip(
        ui,
        Rect::from_center_size(at, Vec2::splat(26.0)),
        "Arpeggiator on/off",
    );
    let body = m.body;
    caption(ui, Pos2::new(body.left(), body.top() + 12.0), "MODE");
    segmented(
        ui,
        &ap.mode,
        &ARP_MODES,
        accent,
        rect(
            body.left() + 50.0,
            body.top(),
            body.right(),
            body.top() + 24.0,
        ),
    );
    let base = body.top() + 34.0 + 96.0;
    let mut row = Row::new(Pos2::new(body.left(), base), 10.0, &params, &shared);
    row.add(ui, panel, div_knob(&ap.rate, "RATE", 54.0, accent));
    row.add(
        ui,
        panel,
        knob(&ap.octaves, "OCTAVES", 46.0, accent)
            .step(1.0)
            .ticks(4)
            .fmt(|v| format!("{v:.0} oct")),
    );
    row.add(
        ui,
        panel,
        knob(&ap.gate, "GATE", 46.0, accent).fmt(|v| {
            if v >= 0.999 {
                "Tie".into()
            } else {
                format!("{:.0}%", v * 100.0)
            }
        }),
    );
    row.add(
        ui,
        panel,
        knob(&ap.swing, "SWING", 46.0, accent).fmt(|v| format!("{:.0}%", 50.0 + v * 25.0)),
    );
    row.add(
        ui,
        panel,
        knob(&ap.length, "STEPS", 46.0, accent)
            .step(1.0)
            .fmt(|v| format!("{v:.0} steps")),
    );
    let x = row.space(0.0) + 6.0;
    let sw = labelled_switch(ui, &ap.latch, accent, Pos2::new(x, base - 60.0), "LATCH");
    panel.tip(
        ui,
        sw,
        "Keep playing after you let go; a new chord replaces the old one",
    );
    hint(
        ui,
        rect(body.left(), base + 22.0, body.right(), base + 40.0),
        "Hold a chord: the arp plays its notes in time. Modes run across OCTAVES; CHORD plays them all together.",
    );

    // --- KEY & CHORD
    let m = Module::new("KEY & CHORD").show(ui, rect(652.0, top, 1012.0, mid));
    let body = m.body;
    let mut sc = idx(&ap.scale).min(ARP_SCALES.len() - 1);
    let names: Vec<&str> = ARP_SCALES.iter().map(|s| s.0).collect();
    let scale = Rect::from_min_size(body.min, Vec2::new(196.0, 64.0));
    if Selector::new(Choice::index(&mut sc, &names))
        .caption("SCALE")
        .tint(accent)
        .show(ui, scale)
        .changed
    {
        let _ = ap.scale.set(sc as f32);
    }
    panel.tip(ui, scale, "Keep the arp in key: notes outside the scale move to the nearest scale note, and step transposes count scale degrees");
    let mut rt = idx(&ap.root).min(11);
    let root = rect(
        scale.right() + 10.0,
        body.top(),
        body.right(),
        scale.bottom(),
    );
    if Selector::new(Choice::index(&mut rt, &NOTE_NAMES))
        .caption("ROOT")
        .tint(accent)
        .show(ui, root)
        .changed
    {
        let _ = ap.root.set(rt as f32);
    }
    let y = scale.bottom() + 16.0;
    let sw = labelled_switch(
        ui,
        &ap.chord_mem,
        accent,
        Pos2::new(body.left(), y),
        "CHORD MEMORY",
    );
    panel.tip(
        ui,
        sw,
        "Each key plays the stored chord built on it (with the arp on or off)",
    );
    let learning = shared.chord_learning();
    let b = pill_right(
        ui,
        if learning { "PLAY A CHORD…" } else { "LEARN" },
        accent,
        body.right(),
        y + 10.0,
    );
    if b.clicked {
        shared.start_chord_learn(!learning);
    }
    panel.tip(
        ui,
        b.rect,
        "Click, then play a chord and let go: it becomes the stored chord",
    );
    let mask = ap.chord.get().round().max(1.0) as u32;
    let notes: Vec<&str> = (0..24)
        .filter(|b| mask >> b & 1 == 1)
        .map(|b| NOTE_NAMES[b % 12])
        .collect();
    hint(
        ui,
        rect(body.left(), y + 34.0, body.right(), y + 52.0),
        &format!("Chord on C: {}", notes.join(" ")),
    );

    // --- CLOCK
    let m = Module::new("CLOCK").show(ui, rect(1024.0, top, PAGE.right(), mid));
    let body = m.body;
    if hosted {
        let theme = ui.theme().clone();
        let big = theme.typography.value(30.0).color(accent);
        ui.text(
            Pos2::new(body.left(), body.top() + 24.0),
            Align2::LEFT_CENTER,
            &format!("{:.1} BPM", shared.tempo()),
            &big,
        );
        caption(
            ui,
            Pos2::new(body.left(), body.top() + 60.0),
            "FOLLOWING THE HOST",
        );
        hint(
            ui,
            rect(
                body.left(),
                body.top() + 76.0,
                body.right(),
                body.top() + 94.0,
            ),
            "Steps line up with the host's bars while it plays.",
        );
    } else {
        let base = body.top() + 100.0;
        let mut row = Row::new(Pos2::new(body.left(), base), 18.0, &params, &shared);
        row.add(
            ui,
            panel,
            knob(&params.bpm, "TEMPO", 58.0, accent)
                .step(0.5)
                .fmt(|v| format!("{v:.1} BPM")),
        );
        let x = row.space(0.0);
        let b = pill_at(ui, "TAP", accent, x, base - 52.0);
        if b.clicked {
            app.tap_tempo();
        }
        panel.tip(ui, b.rect, "Tap four times in time to set the tempo");
        caption(ui, Pos2::new(x, base - 10.0), "TAP TEMPO");
        hint(
            ui,
            rect(body.left(), base + 22.0, body.right(), base + 40.0),
            "Also sets synced LFOs and the delay.",
        );
    }

    // --- PATTERN
    let m = Module::new("PATTERN").show(
        ui,
        rect(PAGE.left(), mid + GAP, PAGE.right(), PAGE.bottom()),
    );
    let cy = m.header.center().y;
    let reset = pill_right(ui, "RESET", accent, m.header.right(), cy);
    if reset.clicked {
        for st in &ap.steps {
            let _ = st.on.set(1.0);
            let _ = st.vel.set(1.0);
            let _ = st.trans.set(0.0);
        }
    }
    panel.tip(ui, reset.rect, "All steps on, full velocity, no transpose");
    let rnd = pill_right(ui, "RANDOMISE", accent, reset.rect.left() - 10.0, cy);
    if rnd.clicked {
        let seed = (app.started.elapsed().as_secs_f64() * 1e6) as u32 ^ 0x9E37_79B9;
        let pat = crate::dsp::arp::random_pattern(seed, idx(&ap.scale) > 0);
        for (st, (on, vel, tr)) in ap.steps.iter().zip(pat) {
            let _ = st.on.set(on as u8 as f32);
            let _ = st.vel.set(vel);
            let _ = st.trans.set(tr as f32);
        }
    }
    panel.tip(ui, rnd.rect, "A new random pattern: rests, accents and transposes (in scale degrees when a scale is set)");

    let body = m.body;
    let len = idx(&ap.length).clamp(1, ARP_STEPS);
    let playing = shared.arp_step();
    let playhead = (playing >= 0).then_some(playing as usize);
    let label_w = 92.0;
    let gap = 10.0;
    let x0 = body.left() + label_w;
    let theme = ui.theme().clone();
    let row_label = theme.typography.label().color(theme.palette.text_dim);
    let mut on: Vec<bool> = ap.steps.iter().map(|s| s.on.get() > 0.5).collect();
    let mut vel: Vec<f32> = ap.steps.iter().map(|s| s.vel.get()).collect();

    let steps = rect(x0, body.top(), body.right(), body.top() + 36.0);
    ui.text(
        Pos2::new(body.left(), steps.center().y),
        Align2::LEFT_CENTER,
        "STEP",
        &row_label,
    );
    if step_toggles(ui, steps, &mut on, len, playhead, gap, accent) {
        for (st, v) in ap.steps.iter().zip(&on) {
            let _ = st.on.set(*v as u8 as f32);
        }
    }
    let bars = rect(x0, steps.bottom() + 8.0, body.right(), body.bottom() - 70.0);
    ui.text(
        Pos2::new(body.left(), bars.center().y),
        Align2::LEFT_CENTER,
        "VELOCITY",
        &row_label,
    );
    let shown: Vec<bool> = on.iter().enumerate().map(|(i, o)| *o && i < len).collect();
    if step_bars(ui, bars, &mut vel, &shown, playhead, gap, accent) {
        for (st, v) in ap.steps.iter().zip(&vel) {
            let _ = st.vel.set(*v);
        }
    }
    let ty = bars.bottom() + 8.0;
    ui.text(
        Pos2::new(body.left(), ty + 14.0),
        Align2::LEFT_CENTER,
        "TRANSPOSE",
        &row_label,
    );
    let n = ap.steps.len();
    let cell_w = (bars.width() + gap) / n as f32 - gap;
    let unit = if idx(&ap.scale) > 0 { "deg" } else { "st" };
    for (i, st) in ap.steps.iter().enumerate() {
        let mut t = st.trans.get();
        let r = Rect::from_min_size(
            Pos2::new(x0 + i as f32 * (cell_w + gap), ty),
            Vec2::new(cell_w, 28.0),
        );
        let arrows = Rect::from_min_max(Pos2::new(r.right() - 14.0, r.top()), r.max);
        let field = Rect::from_min_max(r.min, Pos2::new(arrows.left() - 1.0, r.bottom()));
        if NumberBox::value(&mut t, -12.0..=12.0)
            .decimals(0)
            .unit(unit)
            .id(Id::new(("trans", i)))
            .show(ui, field)
            .changed
        {
            let _ = st.trans.set(t.round());
        }
        let step = super::widgets::stepper(ui, arrows);
        if step != 0 {
            let _ = st.trans.set((t.round() + step as f32).clamp(-12.0, 12.0));
        }
    }
    hint(
        ui,
        rect(
            body.left(),
            body.bottom() - 18.0,
            body.right(),
            body.bottom(),
        ),
        "Click a pad to rest a step · drag the bars to set velocity · drag a number for its transpose (±12 semitones, or scale degrees with a scale) · STEPS sets the pattern length",
    );
}

// ===========================================================================
// FX
// ===========================================================================

/// The chain as a row of chips in processing order: drag one to reorder,
/// click to switch it on or off.
fn fx_chain(ui: &mut Ui<'_>, panel: &mut Panel, params: &Params, cy: f32) {
    let order = params.fx_order();
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let cap = caption(ui, Pos2::new(PAGE.left() + 4.0, cy), "SIGNAL CHAIN");
    let mut x = cap.right() + 16.0;
    let name = theme.typography.label().size(11.0);
    for (pos, &u) in order.iter().enumerate() {
        let on = params.fx_on[u].get() > 0.5;
        let r = Rect::from_min_size(Pos2::new(x, cy - 13.0), Vec2::new(104.0, 26.0));
        let drag = super::widgets::hit(ui, ("fxchip", u), r);
        if drag.started {
            panel.fx_drag = Some(u);
        }
        if drag.stopped
            && drag
                .pos
                .zip(drag.origin)
                .is_some_and(|(a, b)| a.distance(b) < 4.0)
        {
            let _ = params.fx_on[u].set(if on { 0.0 } else { 1.0 });
        }
        let moving = panel.fx_drag.filter(|&m| m != u);
        let hot = moving.is_some() && pointer_in(ui, r);
        if hot
            && ui.input().released
            && let Some(m) = moving
        {
            params.move_fx(m, pos);
        }
        if drag.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        let mut p = ui.painter();
        if on {
            p.soft_rect(r, 13.0, alpha(col::FX, 0.18), 8.0);
        }
        p.rect_filled(r, 13.0, if on { alpha(col::FX, 0.2) } else { pal.well });
        let edge = if hot {
            Color32::WHITE
        } else {
            alpha(col::FX, if on { 0.9 } else { 0.35 })
        };
        p.rect_stroke(
            r.shrink(0.5),
            13.0,
            Stroke::new(if hot { 2.0 } else { 1.0 }, edge),
        );
        let ink = if on { Color32::WHITE } else { pal.text_dim };
        ichos::vello::paint_icon(
            &mut p,
            Icon::Power,
            Rect::from_center_size(Pos2::new(r.left() + 15.0, cy), Vec2::splat(12.0)),
            if on {
                col::FX
            } else {
                alpha(pal.text_dim, 0.6)
            },
        );
        p.text(
            Pos2::new(r.center().x + 8.0, cy),
            Align2::CENTER_CENTER,
            FX_NAMES[u],
            &name.color(ink),
        );
        panel.tip(ui, r, "Click: on/off · drag: move in the chain");
        x = r.right() + 6.0;
        if pos + 1 < NFX {
            let dim = theme.typography.label().size(13.0).color(pal.text_dim);
            ui.text(Pos2::new(x + 4.0, cy), Align2::CENTER_CENTER, "›", &dim);
            x += 14.0;
        }
    }
    // the chip being moved follows the pointer
    if let (Some(u), Some(at)) = (panel.fx_drag, ui.input().pointer) {
        let r = Rect::from_center_size(at, Vec2::new(104.0, 26.0));
        let mut p = ui.painter();
        p.rect_filled(r, 13.0, alpha(col::FX, 0.6));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            FX_NAMES[u],
            &name.color(Color32::WHITE),
        );
        ui.set_cursor(MouseCursor::HandGrabbing);
    }
}

/// Knobs for one effect: (setting key, label, log).
fn fx_knobs(u: usize) -> &'static [(&'static str, &'static str, bool)] {
    match u {
        FX_DRIVE => &[
            ("drive", "DRIVE", false),
            ("tone", "TONE", false),
            ("mix", "MIX", false),
        ],
        1 => &[
            ("rate_hz", "RATE", true),
            ("depth_ms", "DEPTH", false),
            ("mix", "MIX", false),
        ],
        2 => &[
            ("rate_hz", "RATE", true),
            ("depth", "DEPTH", false),
            ("feedback", "FEEDBACK", false),
            ("mix", "MIX", false),
        ],
        FX_DELAY => &[
            ("time_ms", "TIME", true),
            ("feedback", "FEEDBACK", false),
            ("tone", "TONE", false),
            ("spread", "PING-PONG", false),
            ("mix", "MIX", false),
        ],
        4 => &[
            ("rt60", "DECAY", true),
            ("damping_hz", "DAMPING", true),
            ("predelay_ms", "PREDELAY", false),
            ("diffusion", "DIFFUSION", false),
            ("modulation", "MOD", false),
            ("mix", "MIX", false),
        ],
        FX_EQ => &[
            ("low_db", "LOW", false),
            ("low_hz", "LOW FREQ", true),
            ("mid_db", "MID", false),
            ("mid_hz", "MID FREQ", true),
            ("mid_q", "MID Q", true),
            ("high_db", "HIGH", false),
            ("high_hz", "HIGH FREQ", true),
        ],
        FX_COMP => &[
            ("threshold_db", "THRESH", false),
            ("ratio", "RATIO", true),
            ("attack_ms", "ATTACK", true),
            ("release_ms", "RELEASE", true),
            ("makeup_db", "MAKEUP", false),
            ("mix", "MIX", false),
        ],
        _ => &[
            ("cutoff", "CUTOFF", true),
            ("res", "RESO", false),
            ("drive", "DRIVE", false),
            ("mix", "MIX", false),
        ],
    }
}

fn eq_curve(ui: &mut Ui<'_>, params: &Params, accent: Color32, r: Rect) {
    let g = |k: &str| params.fx_param(FX_EQ, k).map_or(0.0, |p| p.get());
    paint_surface(ui, r, 6.0, SurfaceKind::Screen);
    let theme = ui.theme().clone();
    let pts: Vec<Pos2> = (0..=120)
        .map(|i| {
            let f = 20.0 * 1000f32.powf(i as f32 / 120.0);
            let db = crate::dsp::fx::eq_response_db(
                g("low_db"),
                g("low_hz"),
                g("mid_db"),
                g("mid_hz"),
                g("mid_q"),
                g("high_db"),
                g("high_hz"),
                f,
            );
            Pos2::new(
                r.left() + r.width() * i as f32 / 120.0,
                r.center().y - (db / 18.0).clamp(-1.0, 1.0) * r.height() * 0.45,
            )
        })
        .collect();
    let mut p = ui.painter();
    p.line_segment(
        [
            Pos2::new(r.left(), r.center().y),
            Pos2::new(r.right(), r.center().y),
        ],
        Stroke::new(1.0, theme.palette.grid),
    );
    p.glow_curve(&pts, 1.5, accent, 0.4);
}

fn fx_module(
    ui: &mut Ui<'_>,
    panel: &mut Panel,
    params: &Params,
    shared: &Shared,
    u: usize,
    pos: usize,
    r: Rect,
) {
    let m: ModuleRects = Module::new(FX_NAMES[u]).show(ui, r);
    let cy = m.header.center().y;
    let mut x = m.header.right() - 13.0;
    power(ui, &params.fx_on[u], col::FX, Pos2::new(x, cy));
    x -= 30.0;
    if pos + 1 < NFX {
        let at = Pos2::new(x, cy);
        if IconButton::new(Icon::ChevronRight)
            .ghost()
            .diameter(22.0)
            .show_at(ui, at)
            .clicked
        {
            params.move_fx(u, pos + 1);
        }
        panel.tip(
            ui,
            Rect::from_center_size(at, Vec2::splat(22.0)),
            "Move later in the chain",
        );
    }
    x -= 24.0;
    if pos > 0 {
        let at = Pos2::new(x, cy);
        if IconButton::new(Icon::ChevronLeft)
            .ghost()
            .diameter(22.0)
            .show_at(ui, at)
            .clicked
        {
            params.move_fx(u, pos - 1);
        }
        panel.tip(
            ui,
            Rect::from_center_size(at, Vec2::splat(22.0)),
            "Move earlier in the chain",
        );
    }
    if u == FX_DELAY {
        let sw = labelled_switch(
            ui,
            &params.delay_sync,
            col::FX,
            Pos2::new(x - 86.0, cy - 10.0),
            "SYNC",
        );
        panel.tip(ui, sw, "Lock the delay time to the tempo");
    }

    let body = m.body;
    let on = params.fx_on[u].get() > 0.5;
    let accent = if on { col::FX } else { Color32::from_gray(120) };
    let synced = u == FX_DELAY && params.delay_sync.get() > 0.5;
    let mut top = body.top();
    match u {
        FX_DRIVE => {
            if let Some(t) = params.fx_param(u, "type") {
                let seg = Rect::from_min_size(body.min, Vec2::new(body.width(), 24.0));
                segmented(ui, t, &crate::dsp::fx::DRIVE_TYPES, accent, seg);
                panel.tip(ui, seg, "SOFT: smooth saturation · HARD: clipping · TUBE: warm, uneven · FOLD: wave folding · CRUSH: bit and sample-rate reduction · RECT: rectifier, adds an octave");
                top += 30.0;
            }
        }
        FX_FILTER => {
            if let Some(t) = params.fx_param(u, "type") {
                segmented(
                    ui,
                    t,
                    &FX_FILTER_TYPES,
                    accent,
                    Rect::from_min_size(body.min, Vec2::new(body.width(), 24.0)),
                );
                top += 30.0;
            }
        }
        FX_EQ => {
            eq_curve(
                ui,
                params,
                accent,
                Rect::from_min_size(body.min, Vec2::new(body.width(), 24.0)),
            );
            top += 28.0;
        }
        _ => {}
    }
    let knobs = fx_knobs(u);
    let cols = 4;
    let d = if u == FX_EQ { 28.0 } else { 40.0 };
    let right = if u == FX_COMP {
        body.right() - 24.0
    } else {
        body.right()
    };
    let slots = columns(rect(body.left(), top, right, body.bottom()), cols, 0.0);
    // room for each knob's label and its value under it
    let row_h = d + if u == FX_EQ { 54.0 } else { 56.0 };
    for (i, (key, label, log)) in knobs.iter().enumerate() {
        let slot = slots[i % cols];
        let base = Pos2::new(slot.center().x, top - 16.0 + row_h * (i / cols + 1) as f32);
        if *key == "time_ms" && synced {
            div_knob(&params.delay_div, "TIME", d, accent).show(
                ui,
                standing(base),
                params,
                shared,
                panel,
            );
        } else if let Some(p) = params.fx_param(u, key) {
            let j = params.fx[u]
                .iter()
                .position(|q| std::sync::Arc::ptr_eq(q, p))
                .unwrap_or(0);
            let mut k = knob(p, label, d, accent).fx_target(u, j);
            if *log {
                k = k.log();
            }
            k = match *key {
                "drive" if u == FX_DRIVE => k.fmt(|v| format!("{v:.1}x")),
                "rt60" => k.fmt(|v| format!("{v:.1} s")),
                "ratio" => k.fmt(|v| format!("{v:.1}:1")),
                "low_db" | "mid_db" | "high_db" | "threshold_db" | "makeup_db" => {
                    k.fmt(|v| format!("{v:+.1} dB"))
                }
                _ => k,
            };
            k.show(ui, standing(base), params, shared, panel);
        }
    }
    if u == FX_COMP {
        let gr = if on { shared.comp_gr() } else { 0.0 };
        let mr = rect(
            body.right() - 10.0,
            top + 4.0,
            body.right(),
            body.bottom() - 18.0,
        );
        Meter::new((gr / 24.0).clamp(0.0, 1.0))
            .colors([(0.0, col::FX), (0.6, col::FX), (1.0, Color32::WHITE)])
            .show(ui, mr);
        caption(ui, Pos2::new(mr.left() - 3.0, body.bottom() - 7.0), "GR");
        panel.tip(ui, mr, format!("Gain reduction {gr:.1} dB"));
    }
}

pub(crate) fn fx_page(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    fx_chain(ui, panel, &params, PAGE.top() + 13.0);
    let order = params.fx_order();
    let w = (PAGE.width() - 3.0 * GAP) / 4.0;
    let h = 240.0;
    for row in 0..2 {
        let y = PAGE.top() + 38.0 + row as f32 * (h + GAP);
        for c in 0..4 {
            let pos = row * 4 + c;
            let x = PAGE.left() + c as f32 * (w + GAP);
            fx_module(
                ui,
                panel,
                &params,
                &shared,
                order[pos],
                pos,
                rect(x, y, x + w, y + h),
            );
        }
    }
    let y = PAGE.top() + 38.0 + 2.0 * (h + GAP);
    let m = Module::new("").show(ui, rect(PAGE.left(), y, PAGE.right(), PAGE.bottom()));
    let body = m.body;
    let meters_w = 30.0;
    let gon = body.height();
    let spec_r = rect(
        body.left(),
        body.top(),
        body.right() - meters_w - gon - 2.0 * GAP,
        body.bottom(),
    );
    let spec = app.analysis.spectrum.clone();
    Analyzer::new()
        .freq_range(20.0, 20_000.0)
        .grid(&[50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0])
        .spectrum(&spec)
        .title("TERRANOS")
        .radius(14.0)
        .show(ui, spec_r);
    let pairs = app.analysis.pairs(1024);
    let g = Rect::from_min_size(
        Pos2::new(spec_r.right() + GAP, body.top()),
        Vec2::splat(gon),
    );
    Goniometer::new(&pairs).tint(col::E2).show(ui, g);
    let mx = g.right() + GAP;
    let a = &app.analysis;
    for i in 0..2 {
        let x = mx + i as f32 * 18.0;
        Meter::new(a.peak[i])
            .peak(a.hold[i])
            .segments(18)
            .show(ui, rect(x, body.top(), x + 12.0, body.bottom() - 16.0));
    }
    caption(ui, Pos2::new(mx, body.bottom() - 6.0), "L    R");
}
