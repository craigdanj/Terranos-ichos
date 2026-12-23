//! Menus opened over the panel: a knob's modulation and MIDI learn, the
//! wavetable and sample menus, MSEG shapes, and the FX slot targets.

use super::SIZE;
use super::widgets::hit;
use crate::params::*;
use super::themes::colours;
use crate::ui::App;
use ichos::vello::paint::{alpha, mix};
use ichos::vello::{Align2, Color32, MouseCursor, Pos2, Rect, Stroke, Ui, Vec2};

const WIDTH: f32 = 270.0;
const ROW: f32 = 24.0;
const SLIDER_ROW: f32 = 21.0;
const PAD: f32 = 8.0;

/// A menu open at a point.
#[derive(Debug, Clone)]
pub(crate) struct Open {
    at: Pos2,
    kind: Kind,
    /// Opened this frame: the click that opened it doesn't close it.
    fresh: bool,
}

/// What the menu is for.
#[derive(Debug, Clone)]
pub(crate) enum Kind {
    /// A knob: modulation (for modulatable ones) and MIDI learn.
    Knob {
        dest: Option<usize>,
        fx: Option<(usize, usize)>,
        index: Option<usize>,
        log: bool,
        name: String,
    },
    /// Modulation only, for a destination without a knob.
    Mod { dest: usize, name: String },
    /// An engine's wavetable: import, edit, new, from audio, remove.
    Table { engine: usize, table: usize },
    /// An engine's sample: load, remove.
    Sample { engine: usize, sample: usize },
    /// Ready-made MSEG shapes.
    Shapes { mseg: usize },
    /// Which effect setting an FX modulation slot moves.
    FxSlot { slot: usize },
    /// The audio output, or (`midi`) the MIDI input.
    Devices { midi: bool },
}

/// A row of a menu.
enum Row {
    Title(String),
    Note(String),
    Separator,
    /// A modulation amount: source `s` to destination `d`.
    Slider(usize, usize),
    Item(String, bool, Action),
    /// Items laid out in columns (long lists).
    Grid(Vec<(String, bool, Action)>, usize),
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Learn(usize, bool),
    CancelLearn,
    Forget(u8),
    ClearMod(usize),
    StopFx(usize),
    AssignFx(usize, usize),
    Import(usize),
    Edit(usize, Option<usize>, bool),
    RemoveTable(usize),
    PickSample(usize),
    RemoveSample(usize),
    Shape(usize, usize),
    FxTarget(usize, usize),
    /// An audio output (index into the list), or the system default.
    Output(Option<usize>),
    MidiInput(Option<usize>),
}

const GRID_ROW: f32 = 20.0;

impl Open {
    pub(crate) fn new(at: Pos2, kind: Kind) -> Self {
        Self {
            at,
            kind,
            fresh: true,
        }
    }

    fn rows(&self, app: &App) -> Vec<Row> {
        let params = &app.params;
        let shared = &app.shared;
        let mut rows = Vec::new();
        let mod_rows = |rows: &mut Vec<Row>, d: usize, name: &str| {
            rows.push(Row::Title(format!("Modulate {name}  ({})", DESTS[d])));
            for s in 0..NS {
                rows.push(Row::Slider(s, d));
            }
            rows.push(Row::Item("Clear all".into(), true, Action::ClearMod(d)));
        };
        let learn_rows = |rows: &mut Vec<Row>, index: Option<usize>, log: bool| {
            let Some(i) = index else { return };
            if shared.learning() == Some(i) {
                rows.push(Row::Note(
                    "Waiting for a controller… move a knob or fader".into(),
                ));
                rows.push(Row::Item(
                    "Cancel MIDI learn".into(),
                    true,
                    Action::CancelLearn,
                ));
            } else {
                let label = match shared.cc_for_param(i) {
                    Some(cc) => format!("MIDI learn (now CC {cc})…"),
                    None => "MIDI learn…".to_string(),
                };
                rows.push(Row::Item(label, true, Action::Learn(i, log)));
            }
            if let Some(cc) = shared.cc_for_param(i) {
                rows.push(Row::Item(
                    format!("Forget CC {cc}"),
                    true,
                    Action::Forget(cc),
                ));
            }
        };
        match &self.kind {
            Kind::Knob {
                dest,
                fx,
                index,
                log,
                name,
            } => {
                if let Some((u, j)) = *fx {
                    match params.fx_mod_slot_for(u, j) {
                        Some(s) => {
                            mod_rows(&mut rows, D_FX[s], name);
                            rows.push(Row::Item(
                                format!("Stop modulating (frees {})", DESTS[D_FX[s]]),
                                true,
                                Action::StopFx(s),
                            ));
                        }
                        None => {
                            let free = (0..FX_MOD_SLOTS).any(|s| params.fx_mod_target(s).is_none());
                            rows.push(Row::Item(
                                if free {
                                    "Modulate this…".into()
                                } else {
                                    "Modulate this… (all FX slots in use)".into()
                                },
                                free,
                                Action::AssignFx(u, j),
                            ));
                        }
                    }
                    rows.push(Row::Separator);
                } else if let Some(d) = *dest {
                    mod_rows(&mut rows, d, name);
                    rows.push(Row::Separator);
                }
                learn_rows(&mut rows, *index, *log);
            }
            Kind::Mod { dest, name } => mod_rows(&mut rows, *dest, name),
            Kind::Table { engine, table } => {
                let t = &app.bank.tables[(*table).min(app.bank.tables.len() - 1)];
                rows.push(Row::Item(
                    "Import wavetable…".into(),
                    true,
                    Action::Import(*engine),
                ));
                rows.push(Row::Item(
                    format!("Edit a copy of \"{}\"…", t.name),
                    true,
                    Action::Edit(*engine, Some(*table), false),
                ));
                rows.push(Row::Item(
                    "New wavetable…".into(),
                    true,
                    Action::Edit(*engine, None, false),
                ));
                rows.push(Row::Item(
                    "Wavetable from audio…".into(),
                    true,
                    Action::Edit(*engine, None, true),
                ));
                if t.user {
                    rows.push(Row::Separator);
                    rows.push(Row::Item(
                        format!("Remove \"{}\"", t.name),
                        true,
                        Action::RemoveTable(*table),
                    ));
                }
            }
            Kind::Sample { engine, sample } => {
                rows.push(Row::Item(
                    "Load sample…".into(),
                    true,
                    Action::PickSample(*engine),
                ));
                if let Some(s) = app.bank.samples.get(*sample).filter(|s| s.user) {
                    rows.push(Row::Item(
                        format!("Remove \"{}\"", s.name),
                        true,
                        Action::RemoveSample(*sample),
                    ));
                }
            }
            Kind::Shapes { mseg } => {
                rows.push(Row::Title("Start from a shape".into()));
                for (i, (name, _)) in crate::mseg::presets().iter().enumerate() {
                    rows.push(Row::Item(name.to_string(), true, Action::Shape(*mseg, i)));
                }
            }
            Kind::FxSlot { slot } => {
                rows.push(Row::Title(format!("{} moves…", DESTS[D_FX[*slot]])));
                let cur = idx(&params.fx_mod[*slot]);
                let mut items = vec![("—".to_string(), cur != 0, Action::FxTarget(*slot, 0))];
                for (t, &(u, j)) in params.fx_targets.iter().enumerate() {
                    items.push((
                        params.fx_target_name(u, j),
                        cur != t + 1,
                        Action::FxTarget(*slot, t + 1),
                    ));
                }
                let cols = items.len().div_ceil(18).max(1);
                rows.push(Row::Grid(items, cols));
            }
            Kind::Devices { midi } => {
                let Some(d) = app.host.devices() else {
                    return rows;
                };
                if *midi {
                    rows.push(Row::Item(
                        "None".into(),
                        d.midi_input.is_some(),
                        Action::MidiInput(None),
                    ));
                    for (i, m) in d.midi_inputs.iter().enumerate() {
                        rows.push(Row::Item(
                            m.clone(),
                            d.midi_input.as_ref() != Some(m),
                            Action::MidiInput(Some(i)),
                        ));
                    }
                } else {
                    rows.push(Row::Item(
                        "System default".into(),
                        d.output.is_some(),
                        Action::Output(None),
                    ));
                    for (i, o) in d.outputs.iter().enumerate() {
                        rows.push(Row::Item(
                            o.clone(),
                            d.output.as_ref() != Some(o),
                            Action::Output(Some(i)),
                        ));
                    }
                }
            }
        }
        rows
    }

    fn width(rows: &[Row]) -> f32 {
        rows.iter()
            .map(|r| match r {
                Row::Grid(_, cols) => *cols as f32 * 150.0 + 2.0 * PAD,
                _ => WIDTH,
            })
            .fold(WIDTH, f32::max)
    }

    fn row_height(row: &Row) -> f32 {
        match row {
            Row::Title(_) | Row::Note(_) => 22.0,
            Row::Separator => 9.0,
            Row::Slider(..) => SLIDER_ROW,
            Row::Item(..) => ROW,
            Row::Grid(items, cols) => items.len().div_ceil(*cols) as f32 * GRID_ROW,
        }
    }

    fn rect_of(&self, rows: &[Row]) -> Rect {
        let h: f32 = rows.iter().map(Self::row_height).sum::<f32>() + 2.0 * PAD;
        let w = Self::width(rows);
        let (sw, sh) = (SIZE.0 as f32, SIZE.1 as f32);
        let x = self.at.x.min(sw - w - 6.0).max(6.0);
        let y = if self.at.y + h > sh - 6.0 {
            (self.at.y - h).max(6.0)
        } else {
            self.at.y
        };
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }

    /// Where the menu is, given the app as it is.
    pub(crate) fn rect(&self, app: &App) -> Rect {
        self.rect_of(&self.rows(app))
    }
}

/// Draws the menu and does what's picked. Returns it if it stays open.
pub(crate) fn show(ui: &mut Ui<'_>, app: &mut App, mut open: Open) -> Option<Open> {
    let rows = open.rows(app);
    let rect = open.rect_of(&rows);
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    {
        let mut p = ui.painter();
        p.soft_rect(
            rect.translate(Vec2::new(0.0, 6.0)),
            8.0,
            Color32::from_black_alpha(170),
            18.0,
        );
        p.rrect_gradient(rect, 8.0, mix(pal.module, pal.highlight, 0.25), pal.module);
        p.rect_stroke(rect.shrink(0.5), 8.0, Stroke::new(1.0, pal.highlight));
    }
    let text = theme
        .typography
        .label()
        .size(12.0)
        .weight(450.0)
        .color(pal.text);
    let dim = theme
        .typography
        .label()
        .size(11.0)
        .weight(450.0)
        .color(pal.text_dim);
    let title = theme
        .typography
        .label()
        .size(12.0)
        .weight(650.0)
        .color(pal.text);
    let mut y = rect.top() + PAD;
    let mut picked: Option<Action> = None;
    let inner_w = rect.width() - 2.0 * PAD;
    for (n, row) in rows.iter().enumerate() {
        let h = Open::row_height(row);
        let r = Rect::from_min_size(Pos2::new(rect.left() + PAD, y), Vec2::new(inner_w, h));
        match row {
            Row::Title(t) => {
                ui.text_in(
                    r.shrink2(Vec2::new(6.0, 0.0)),
                    Align2::LEFT_CENTER,
                    t,
                    &title,
                );
            }
            Row::Note(t) => {
                ui.text_in(r.shrink2(Vec2::new(6.0, 0.0)), Align2::LEFT_CENTER, t, &dim);
            }
            Row::Separator => {
                ui.painter().line_segment(
                    [
                        Pos2::new(r.left() + 4.0, r.center().y),
                        Pos2::new(r.right() - 4.0, r.center().y),
                    ],
                    Stroke::new(1.0, alpha(pal.highlight, 0.7)),
                );
            }
            Row::Slider(s, d) => {
                mod_slider(ui, app, r, *s, *d);
            }
            Row::Item(label, enabled, action) => {
                if item(ui, ("menu-item", n), r, label, *enabled, false, &text, &dim) {
                    picked = Some(*action);
                }
            }
            Row::Grid(items, cols) => {
                let w = inner_w / *cols as f32;
                let per = items.len().div_ceil(*cols);
                for (i, (label, enabled, action)) in items.iter().enumerate() {
                    let cell = Rect::from_min_size(
                        Pos2::new(
                            r.left() + (i / per) as f32 * w,
                            r.top() + (i % per) as f32 * GRID_ROW,
                        ),
                        Vec2::new(w - 2.0, GRID_ROW),
                    );
                    let style = text.size(11.0);
                    if item(
                        ui,
                        ("menu-grid", i),
                        cell,
                        label,
                        true,
                        !*enabled,
                        &style,
                        &dim,
                    ) {
                        picked = Some(*action);
                    }
                }
            }
        }
        y += h;
    }
    if let Some(a) = picked {
        act(app, a);
        return None;
    }
    // a click elsewhere closes it
    let input = ui.input();
    let outside = |p: Option<Pos2>| p.is_some_and(|p| !rect.contains(p));
    if !open.fresh && (outside(input.pressed) || outside(input.secondary_pressed)) {
        return None;
    }
    open.fresh = false;
    Some(open)
}

/// One clickable row. Returns whether it was clicked.
#[allow(clippy::too_many_arguments)]
fn item(
    ui: &mut Ui<'_>,
    id: impl std::hash::Hash,
    r: Rect,
    label: &str,
    enabled: bool,
    selected: bool,
    text: &ichos::vello::TextStyle,
    dim: &ichos::vello::TextStyle,
) -> bool {
    let drag = hit(ui, id, r);
    let hot = enabled && drag.hovered;
    if hot || selected {
        let fill = if selected {
            alpha(colours().modulation, 0.35)
        } else {
            alpha(colours().fx, 0.28)
        };
        ui.painter()
            .rect_filled(r.shrink2(Vec2::new(0.0, 1.0)), 5.0, fill);
    }
    if hot {
        ui.set_cursor(MouseCursor::Hand);
    }
    let style = if enabled { text } else { dim };
    ui.text_in(
        r.shrink2(Vec2::new(6.0, 0.0)),
        Align2::LEFT_CENTER,
        label,
        style,
    );
    enabled && drag.started
}

/// A modulation amount from −100 % to +100 %: drag across it; double-click
/// clears it.
fn mod_slider(ui: &mut Ui<'_>, app: &App, r: Rect, s: usize, d: usize) {
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let label = theme.typography.label().size(11.0).color(pal.text_dim);
    let value = theme.typography.value(11.0).color(pal.text);
    let p = app.params.amount(s, d);
    let mut a = p.get();
    let track = Rect::from_min_max(
        Pos2::new(r.left() + 62.0, r.center().y - 4.0),
        Pos2::new(r.right() - 52.0, r.center().y + 4.0),
    );
    let drag = hit(ui, ("mod-slider", s, d), track.expand2(Vec2::new(4.0, 6.0)));
    if drag.started && drag.double_clicked {
        a = 0.0;
        let _ = p.set(a);
    } else if drag.dragging
        && let Some(pt) = drag.pos
    {
        let v = (((pt.x - track.left()) / track.width()) * 2.0 - 1.0).clamp(-1.0, 1.0);
        let v = if (v.abs()) < 0.02 { 0.0 } else { v };
        if v != a {
            a = v;
            let _ = p.set(a);
        }
    }
    if drag.hovered || drag.dragging {
        ui.set_cursor(MouseCursor::EwResize);
    }
    let accent = if (SRC_MACRO..SRC_MACRO + 4).contains(&s) {
        colours().macros
    } else {
        colours().modulation
    };
    ui.text_in(
        Rect::from_min_max(
            r.min + Vec2::new(6.0, 0.0),
            Pos2::new(track.left(), r.bottom()),
        ),
        Align2::LEFT_CENTER,
        SOURCES[s],
        &label,
    );
    let mut pt = ui.painter();
    pt.rect_filled(track, 4.0, pal.well);
    let mid = track.center().x;
    let x = mid + a * track.width() * 0.5;
    if a != 0.0 {
        let bar = Rect::from_min_max(
            Pos2::new(mid.min(x), track.top() + 1.0),
            Pos2::new(mid.max(x), track.bottom() - 1.0),
        );
        pt.rect_filled(bar, 3.0, accent);
    }
    pt.line_segment(
        [
            Pos2::new(mid, track.top() - 2.0),
            Pos2::new(mid, track.bottom() + 2.0),
        ],
        Stroke::new(1.0, pal.text_dim),
    );
    pt.circle_filled(
        Pos2::new(x, track.center().y),
        5.0,
        if a != 0.0 {
            Color32::WHITE
        } else {
            pal.text_dim
        },
    );
    let shown = if a == 0.0 {
        "—".to_string()
    } else {
        format!("{:+.0}%", a * 100.0)
    };
    ui.text(
        Pos2::new(r.right() - 6.0, r.center().y),
        Align2::RIGHT_CENTER,
        &shown,
        &value,
    );
}

fn act(app: &mut App, a: Action) {
    let params = app.params.clone();
    let shared = app.shared.clone();
    match a {
        Action::Learn(i, log) => shared.start_learn(i, log),
        Action::CancelLearn => shared.cancel_learn(),
        Action::Forget(cc) => shared.clear_cc(cc),
        Action::ClearMod(d) => {
            for s in 0..NS {
                let _ = params.amount(s, d).set(0.0);
            }
        }
        Action::StopFx(s) => {
            for src in 0..NS {
                let _ = params.amount(src, D_FX[s]).set(0.0);
            }
            let _ = params.fx_mod[s].set(0.0);
        }
        Action::AssignFx(u, j) => {
            params.fx_mod_assign(u, j);
        }
        Action::Import(e) => app.pick_wavetables(e),
        Action::Edit(e, from, audio) => app.open_wt_editor(e, from, audio),
        Action::RemoveTable(t) => app.remove_wavetable(t),
        Action::PickSample(e) => app.pick_samples(e),
        Action::RemoveSample(s) => app.remove_sample(s),
        Action::Shape(m, i) => {
            if let Some((_, shape)) = crate::mseg::presets().get(i) {
                shape.store(&params.mseg[m]);
            }
        }
        Action::FxTarget(slot, t) => {
            let _ = params.fx_mod[slot].set(t as f32);
        }
        Action::Output(i) => {
            let name = i.and_then(|i| app.host.devices().and_then(|d| d.outputs.get(i).cloned()));
            app.device_action(crate::ui::DeviceAction::Output(name));
        }
        Action::MidiInput(i) => {
            let name = i.and_then(|i| {
                app.host
                    .devices()
                    .and_then(|d| d.midi_inputs.get(i).cloned())
            });
            app.device_action(crate::ui::DeviceAction::MidiInput(name));
        }
    }
}
