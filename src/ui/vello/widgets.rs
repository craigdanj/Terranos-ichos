//! Vello widgets bound to Terranos parameters, and the panel's own small
//! widgets.
//!
//! Like the crug helpers they replace, these read the atomic parameter, show
//! the widget, and write back only what the user changed; the plugin editor
//! reports the changes to the host.

use super::Panel;
use super::menu::{Kind, Open};
use crate::dsp::shared::Shared;
use crate::params::*;
use super::themes::colours;
use crate::ui::controls::{drop_source, fmt_value};
use ichos::vello::paint::{alpha, mix, shade};
use ichos::vello::skin::SurfaceKind;
use ichos::vello::{
    Adsr, Align2, Choice, Color32, EnvelopeEditor, Icon, IconButton, Id, Knob, MouseCursor,
    NumberBox, PointerDrag, Pos2, Rect, Response, Segmented, Stroke, Switch, Ui, Vec2,
    paint_surface,
};

/// Sources whose output is 0..=1 (the rest are bipolar −1..=1).
fn unipolar(src: usize) -> bool {
    !matches!(src, SRC_LFO1 | SRC_LFO2 | SRC_KEY | SRC_RAND)
}

/// The pointer on `rect` as one pressable area.
pub(crate) fn hit(ui: &mut Ui<'_>, id: impl std::hash::Hash, rect: Rect) -> PointerDrag {
    ui.drag_area(Id::new(id), |p| rect.contains(p))
}

/// A right-click landed in `rect` this frame.
pub(crate) fn right_clicked(ui: &Ui<'_>, rect: Rect) -> bool {
    ui.input()
        .secondary_pressed
        .is_some_and(|p| rect.contains(p))
}

/// The pointer is over `rect` (even while something else is being dragged).
pub(crate) fn pointer_in(ui: &Ui<'_>, rect: Rect) -> bool {
    ui.input().pointer.is_some_and(|p| rect.contains(p))
}

/// Small caption text, left-aligned at `pos`.
pub(crate) fn caption(ui: &mut Ui<'_>, pos: Pos2, text: &str) -> Rect {
    ichos::vello::caption(ui, pos, Align2::LEFT_CENTER, text)
}

/// A line of dim help text in `rect`.
pub(crate) fn hint(ui: &mut Ui<'_>, rect: Rect, text: &str) {
    let theme = ui.theme().clone();
    let dim = theme.typography.scale().color(theme.palette.text_dim);
    ui.text_in(rect, Align2::LEFT_CENTER, text, &dim);
}

// ---------------------------------------------------------------------------
// Parameter knobs
// ---------------------------------------------------------------------------

/// Builder for a parameter knob.
pub(crate) struct PKnob<'a> {
    p: &'a P,
    label: &'a str,
    d: f32,
    accent: Color32,
    log: bool,
    bipolar: bool,
    dest: Option<usize>,
    /// An effect setting (unit, index) that FX modulation slots can move.
    fx: Option<(usize, usize)>,
    ticks: u16,
    step: Option<f32>,
    fmt: Option<Box<dyn Fn(f32) -> String + 'a>>,
    help: Option<&'a str>,
}

pub(crate) fn knob<'a>(p: &'a P, label: &'a str, d: f32, accent: Color32) -> PKnob<'a> {
    PKnob {
        p,
        label,
        d,
        accent,
        log: false,
        bipolar: false,
        dest: None,
        fx: None,
        ticks: 0,
        step: None,
        fmt: None,
        help: None,
    }
}

/// Knob for a tempo-division parameter (see `params::DIVS`).
pub(crate) fn div_knob<'a>(p: &'a P, label: &'a str, d: f32, accent: Color32) -> PKnob<'a> {
    knob(p, label, d, accent)
        .step(1.0)
        .fmt(|v| DIV_NAMES[(v.round().max(0.0) as usize).min(DIV_NAMES.len() - 1)].to_string())
}

/// Knobs laid left to right, their labels on one baseline.
pub(crate) struct Row<'p> {
    pub(crate) x: f32,
    /// The labels' bottom edge.
    pub(crate) base: f32,
    pub(crate) gap: f32,
    pub(crate) params: &'p Params,
    pub(crate) shared: &'p Shared,
}

impl<'p> Row<'p> {
    pub(crate) fn new(at: Pos2, gap: f32, params: &'p Params, shared: &'p Shared) -> Self {
        Self {
            x: at.x,
            base: at.y,
            gap,
            params,
            shared,
        }
    }

    /// Adds a knob at the end of the row.
    pub(crate) fn add(&mut self, ui: &mut Ui<'_>, panel: &mut Panel, k: PKnob<'_>) -> Response {
        let (x, base) = (self.x, self.base);
        let mut width = 0.0;
        let r = k.show(
            ui,
            |size| {
                width = size.x;
                Rect::from_min_size(Pos2::new(x, base - size.y), size)
            },
            self.params,
            self.shared,
            panel,
        );
        self.x += width + self.gap;
        r
    }

    /// Leaves `w` pixels of space.
    pub(crate) fn space(&mut self, w: f32) -> f32 {
        let x = self.x;
        self.x += w + self.gap;
        x
    }
}

/// The cell for a knob of `size` with its label's bottom centre at `at`.
pub(crate) fn standing(at: Pos2) -> impl FnOnce(Vec2) -> Rect {
    move |size| Rect::from_min_size(Pos2::new(at.x - size.x * 0.5, at.y - size.y), size)
}

impl<'a> PKnob<'a> {
    pub(crate) fn log(mut self) -> Self {
        self.log = true;
        self
    }
    pub(crate) fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self
    }
    /// An effect setting: modulatable through the FX A–D slots.
    pub(crate) fn fx_target(mut self, unit: usize, j: usize) -> Self {
        self.fx = Some((unit, j));
        self
    }
    /// Show modulation for this matrix destination and offer the modulation menu.
    pub(crate) fn dest(mut self, d: usize) -> Self {
        self.dest = Some(d);
        self
    }
    pub(crate) fn ticks(mut self, n: u16) -> Self {
        self.ticks = n;
        self
    }
    pub(crate) fn step(mut self, s: f32) -> Self {
        self.step = Some(s);
        self
    }
    pub(crate) fn fmt(mut self, f: impl Fn(f32) -> String + 'a) -> Self {
        self.fmt = Some(Box::new(f));
        self
    }
    /// Hover help, before the right-click hint.
    pub(crate) fn help(mut self, h: &'a str) -> Self {
        self.help = Some(h);
        self
    }

    /// Draws the knob, its label beneath, in the cell `place` gives for its
    /// size.
    pub(crate) fn show(
        mut self,
        ui: &mut Ui<'_>,
        place: impl FnOnce(Vec2) -> Rect,
        params: &Params,
        shared: &Shared,
        panel: &mut Panel,
    ) -> Response {
        // FX slots are in fractions of the knob's travel, not the knob's units
        let mut norm = false;
        if let Some((u, j)) = self.fx
            && let Some(s) = params.fx_mod_slot_for(u, j)
        {
            self.dest = Some(D_FX[s]);
            norm = true;
        }
        let info = self.p.info();
        let (min, max) = (info.min, info.max);
        let mut v = self.p.get();
        let v0 = v;
        let index = params.index_of(self.p);
        let mut k = Knob::value(&mut v, min..=max)
            .diameter(self.d)
            .label(self.label)
            .accent(self.accent)
            .arc(true)
            .show_value(false)
            .id(Id::new(("pknob", info.id)));
        if self.log {
            k = k.logarithmic();
        }
        k = k.default_value(info.default);
        if self.bipolar {
            k = k.bipolar();
        }
        if self.ticks > 0 {
            k = k.ticks(self.ticks);
        }
        if let Some(s) = self.step {
            k = k.step(s);
        }
        let unit = info.unit;
        if let Some(d) = self.dest {
            // normalised knob units per unit of the destination's scaled offset
            let per = if norm {
                1.0
            } else if self.log {
                1.0 / (max / min).log2()
            } else {
                1.0 / (max - min)
            };
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            for s in 0..NS {
                let a = params.amount(s, d).get() * DEST_SCALE[d] * per;
                if a == 0.0 {
                    continue;
                }
                if unipolar(s) {
                    lo += a.min(0.0);
                    hi += a.max(0.0);
                } else {
                    lo -= a.abs();
                    hi += a.abs();
                }
            }
            if lo != 0.0 || hi != 0.0 {
                k = k.modulation(lo, hi).mod_color(colours().modulation);
                if shared.is_live() {
                    let base = if self.log {
                        (v0 / min).ln() / (max / min).ln()
                    } else {
                        (v0 - min) / (max - min)
                    };
                    k = k.mod_live((base + shared.dest(d) * per).clamp(0.0, 1.0));
                }
            }
        }
        let size = k.labelled_size(ui);
        let cell = place(size);
        let r = k.show_labelled(ui, cell);
        // the value under the label, lit while the knob is hovered or turned
        {
            let reading = match &self.fmt {
                Some(f) => f(v),
                None => fmt_value(v, unit),
            };
            let lit = r.hovered || r.dragged;
            let theme = ui.theme().clone();
            let pal = &theme.palette;
            let style = theme.typography.scale().size(10.0).color(if lit {
                self.accent
            } else {
                alpha(pal.text_dim, 0.85)
            });
            let y = cell.center().y + size.y * 0.5 + 1.0;
            ui.text(
                Pos2::new(cell.center().x, y),
                Align2::CENTER_TOP,
                &reading,
                &style,
            );
        }
        // ignore float noise from the knob's own value mapping
        if r.changed && (v - v0).abs() > 1e-6 * v0.abs().max(1.0) {
            let _ = self.p.set(v);
        }
        let rect = r.rect;

        // a source chip dragged over a knob that can take it
        let target = self.dest.is_some() || self.fx.is_some();
        if target && let Some((src, _)) = panel.chip {
            let over = pointer_in(ui, rect);
            let ring = rect.expand(2.0);
            let mut p = ui.painter();
            if over {
                p.rect_filled(ring, 10.0, alpha(colours().modulation, 0.18));
            }
            p.rect_stroke(
                ring,
                10.0,
                Stroke::new(
                    if over { 2.0 } else { 1.0 },
                    alpha(colours().modulation, if over { 0.95 } else { 0.45 }),
                ),
            );
            if over {
                let amt = self.dest.map_or(0.0, |d| params.amount(src, d).get());
                let name = match (self.fx, self.dest) {
                    (Some((u, j)), _) => params.fx_target_name(u, j),
                    (None, Some(d)) => DESTS[d].to_string(),
                    _ => String::new(),
                };
                let full = self.fx.is_some()
                    && self.dest.is_none()
                    && (0..FX_MOD_SLOTS).all(|s| params.fx_mod_target(s).is_some());
                let tip = if full {
                    "All four FX slots are in use".to_string()
                } else if amt != 0.0 {
                    format!("{} > {} ({:+.0} %)", SOURCES[src], name, amt * 100.0)
                } else {
                    format!("{} > {}", SOURCES[src], name)
                };
                let theme = ui.theme().clone();
                let style = theme.typography.scale().color(Color32::WHITE);
                ui.text(
                    Pos2::new(rect.center().x, rect.top() - 4.0),
                    Align2::CENTER_BOTTOM,
                    &tip,
                    &style,
                );
                if ui.input().released {
                    let invert = ui.input().shift;
                    let d = self.dest.or_else(|| {
                        self.fx
                            .and_then(|(u, j)| params.fx_mod_assign(u, j))
                            .map(|s| D_FX[s])
                    });
                    if let Some(d) = d {
                        drop_source(params, src, d, invert);
                    }
                }
            }
        }

        // waiting for a controller: pulse an outline and say so
        if let Some(i) = index
            && shared.learning() == Some(i)
        {
            let a = 0.45 + 0.35 * (panel.time * 6.0).sin();
            ui.painter().rect_stroke(
                rect.expand(3.0),
                8.0,
                Stroke::new(2.0, alpha(self.accent, a)),
            );
            let theme = ui.theme().clone();
            let style = theme.typography.scale().color(self.accent);
            ui.text(
                Pos2::new(rect.center().x, rect.top() - 2.0),
                Align2::CENTER_BOTTOM,
                "MOVE A CONTROL",
                &style,
            );
        }

        if right_clicked(ui, rect) {
            let at = ui.input().secondary_pressed.unwrap_or(rect.center());
            panel.menu = Some(Open::new(
                at,
                Kind::Knob {
                    dest: self.dest,
                    fx: self.fx,
                    index,
                    log: self.log,
                    name: self.label.to_string(),
                },
            ));
        }
        let cc = index.and_then(|i| shared.cc_for_param(i));
        let menu = match (target, cc) {
            (true, Some(cc)) => {
                format!("MIDI CC {cc} · right-click to modulate or change MIDI learn")
            }
            (true, None) => "Right-click to modulate or MIDI learn".to_string(),
            (false, Some(cc)) => format!("MIDI CC {cc} · right-click to change"),
            (false, None) => "Right-click for MIDI learn".to_string(),
        };
        let text = match self.help {
            Some(h) => format!("{h}\n{menu}"),
            None => menu,
        };
        ui.tooltip(rect, text);
        r
    }
}

// ---------------------------------------------------------------------------
// Other parameter widgets
// ---------------------------------------------------------------------------

/// Segmented switch bound to an enum parameter.
pub(crate) fn segmented(
    ui: &mut Ui<'_>,
    p: &P,
    options: &[&str],
    accent: Color32,
    rect: Rect,
) -> Response {
    let mut i = idx(p).min(options.len() - 1);
    let r = Segmented::new(Choice::index(&mut i, options))
        .accent(accent)
        .show(ui, rect);
    if r.changed {
        let _ = p.set(i as f32);
    }
    r
}

/// Round power button bound to a 0/1 parameter, centred on `at`.
pub(crate) fn power(ui: &mut Ui<'_>, p: &P, accent: Color32, at: Pos2) -> Response {
    let mut on = p.get() > 0.5;
    let r = IconButton::toggle(&mut on, Icon::Power)
        .accent(accent)
        .diameter(26.0)
        .show_at(ui, at);
    if r.changed {
        let _ = p.set(on as u8 as f32);
    }
    r
}

/// Slide switch bound to a 0/1 parameter, its top-left corner at `at`.
pub(crate) fn switch(ui: &mut Ui<'_>, p: &P, accent: Color32, at: Pos2) -> Response {
    let mut on = p.get() > 0.5;
    let r = Switch::new(&mut on)
        .no_label()
        .accent(accent)
        .size(Vec2::new(38.0, 20.0))
        .show(ui, at);
    if r.changed {
        let _ = p.set(on as u8 as f32);
    }
    r
}

/// A switch with its caption to the right: `[==] SYNC`. Returns the area.
pub(crate) fn labelled_switch(
    ui: &mut Ui<'_>,
    p: &P,
    accent: Color32,
    at: Pos2,
    text: &str,
) -> Rect {
    let r = switch(ui, p, accent, at);
    let c = caption(ui, Pos2::new(r.rect.right() + 7.0, r.rect.center().y), text);
    r.rect.union(c)
}

/// Envelope editor bound to four parameters.
pub(crate) fn envelope(
    ui: &mut Ui<'_>,
    e: &EnvParams,
    rect: Rect,
    accent: Color32,
    id: &str,
) -> Response {
    let mut adsr = Adsr {
        attack: e.a.get(),
        decay: e.d.get(),
        sustain: e.s.get(),
        release: e.r.get(),
    };
    let r = EnvelopeEditor::new(&mut adsr)
        .max_time(8.0)
        .accent(accent)
        .id(Id::new(("env", id)))
        .show(ui, rect);
    if r.changed {
        let _ = e.a.set(adsr.attack.clamp(0.001, 8.0));
        let _ = e.d.set(adsr.decay.clamp(0.001, 8.0));
        let _ = e.s.set(adsr.sustain.clamp(0.0, 1.0));
        let _ = e.r.set(adsr.release.clamp(0.001, 8.0));
    }
    r
}

// ---------------------------------------------------------------------------
// Modulation source chips
// ---------------------------------------------------------------------------

pub(crate) fn chip_size(ui: &mut Ui<'_>, s: usize) -> Vec2 {
    let theme = ui.theme().clone();
    let style = theme.typography.scale().size(10.0);
    Vec2::new(26.0 + ui.text_size(SOURCES[s], &style).x, 18.0)
}

pub(crate) fn paint_chip(ui: &mut Ui<'_>, rect: Rect, s: usize, accent: Color32, strong: bool) {
    let theme = ui.theme().clone();
    // white on a dark panel; the colour itself, deepened, on a light one
    let light = theme.palette.is_light();
    let ink = if light {
        mix(accent, Color32::BLACK, 0.2)
    } else {
        Color32::WHITE
    };
    let style = theme.typography.scale().size(10.0).color(ink);
    let mut p = ui.painter();
    let r = rect.height() * 0.5;
    let fill = match (strong, light) {
        (true, false) => 0.45,
        (true, true) => 0.3,
        (false, _) => 0.16,
    };
    p.rect_filled(rect, r, alpha(accent, fill));
    p.rect_stroke(rect.shrink(0.5), r, Stroke::new(1.0, alpha(accent, 0.8)));
    // grip: two columns of three dots
    for c in 0..2 {
        for row in 0..3 {
            let pt = Pos2::new(
                rect.left() + 8.0 + c as f32 * 3.5,
                rect.center().y - 4.0 + row as f32 * 4.0,
            );
            p.circle_filled(pt, 1.0, alpha(ink, 0.7));
        }
    }
    p.text(
        Pos2::new(rect.left() + 17.0, rect.center().y),
        Align2::LEFT_CENTER,
        SOURCES[s],
        &style,
    );
}

/// A small pill for modulation source `s`, its top-left corner at `at`, that
/// can be dragged onto any modulatable knob (or a matrix column) to route
/// it. Returns its rectangle.
pub(crate) fn source_chip(
    ui: &mut Ui<'_>,
    panel: &mut Panel,
    s: usize,
    accent: Color32,
    at: Pos2,
) -> Rect {
    let rect = Rect::from_min_size(at, chip_size(ui, s));
    let drag = hit(ui, ("chip", s, at.x as i32, at.y as i32), rect);
    if drag.started {
        panel.chip = Some((s, rect.center()));
    }
    if drag.dragging {
        ui.set_cursor(MouseCursor::HandGrabbing);
    } else if drag.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    paint_chip(ui, rect, s, accent, drag.hovered || drag.dragging);
    ui.tooltip(
        rect,
        format!(
            "Drag {} onto a knob to modulate it (Shift: negative amount)",
            SOURCES[s]
        ),
    );
    rect
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

/// The virtual-analog engine's waveform for `shape` and `pw`.
pub(crate) fn analog_view(
    ui: &mut Ui<'_>,
    rect: Rect,
    shape: f32,
    pw: f32,
    live: Option<f32>,
    accent: Color32,
) {
    paint_surface(ui, rect, 10.0, SurfaceKind::Screen);
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let inner = rect.shrink2(Vec2::new(14.0, 24.0));
    let curve = |shape: f32| -> Vec<Pos2> {
        let n = 240;
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                // two cycles, drawn with a gentle band-limit so edges stay crisp but finite
                let v = crate::dsp::parts::analog((t * 2.0).fract(), 1.0 / 120.0, shape, pw);
                Pos2::new(
                    inner.left() + t * inner.width(),
                    inner.center().y - v * inner.height() * 0.42,
                )
            })
            .collect()
    };
    let label = if shape < 0.5 {
        format!("TRIANGLE > SAW   {:.0}%", shape * 200.0)
    } else {
        format!("SAW > PULSE   {:.0}%", (shape - 0.5) * 200.0)
    };
    let dim = theme.typography.scale().size(11.0).color(pal.text_dim);
    let lit = theme.typography.scale().size(11.0).color(accent);
    let mut p = ui.painter();
    for i in 0..=4 {
        let x = inner.left() + inner.width() * i as f32 / 4.0;
        p.line_segment(
            [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
            Stroke::new(1.0, pal.grid),
        );
    }
    p.line_segment(
        [
            Pos2::new(inner.left(), inner.center().y),
            Pos2::new(inner.right(), inner.center().y),
        ],
        Stroke::new(1.0, pal.grid),
    );
    if let Some(l) = live {
        p.line(&curve(l), Stroke::new(1.2, alpha(accent, 0.45)));
    }
    p.glow_curve(&curve(shape), 2.0, accent, 0.5);
    p.text(
        rect.left_top() + Vec2::new(12.0, 9.0),
        Align2::LEFT_TOP,
        &label,
        &dim,
    );
    p.text(
        rect.right_top() + Vec2::new(-12.0, 9.0),
        Align2::RIGHT_TOP,
        "VIRTUAL ANALOG",
        &lit,
    );
}

/// Waveform overview of a sample with the play position (and, for
/// granular, the spray range and grain size) marked. Click or drag to move
/// the position; returns whether it changed.
pub(crate) fn sample_view(
    ui: &mut Ui<'_>,
    rect: Rect,
    smp: &crate::samples::Sample,
    pos: &mut f32,
    live: Option<f32>,
    granular: Option<(f32, f32)>,
    accent: Color32,
) -> bool {
    let inner = rect.shrink2(Vec2::new(10.0, 22.0));
    let drag = hit(ui, ("sample", rect.min.x as i32), rect);
    let mut changed = false;
    if drag.dragging
        && let Some(p) = drag.pos
    {
        let v = ((p.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
        changed = v != *pos;
        *pos = v;
    }
    if drag.hovered || drag.dragging {
        ui.set_cursor(MouseCursor::EwResize);
    }
    paint_surface(ui, rect, 10.0, SurfaceKind::Screen);
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let name = theme.typography.scale().size(11.0).color(pal.text);
    let small = theme.typography.scale().size(10.0).color(pal.text_dim);
    let mut p = ui.painter();
    let x_of = |t: f32| inner.left() + t * inner.width();
    if let Some((spray, size_frac)) = granular {
        // where grains can start: position ± spray/2 (wrapping)
        let a = *pos - spray * 0.5;
        let b = *pos + spray * 0.5 + size_frac;
        for (lo, hi) in [(a, b), (a + 1.0, b + 1.0), (a - 1.0, b - 1.0)] {
            let (lo, hi) = (lo.max(0.0), hi.min(1.0));
            if hi > lo {
                let r = Rect::from_min_max(
                    Pos2::new(x_of(lo), inner.top()),
                    Pos2::new(x_of(hi), inner.bottom()),
                );
                p.rect_filled(r, 2.0, alpha(accent, 0.14));
            }
        }
    }
    let n = smp.display.len().max(1);
    let bw = inner.width() / n as f32;
    for (i, v) in smp.display.iter().enumerate() {
        let x = inner.left() + (i as f32 + 0.5) * bw;
        let h = v.min(1.0) * inner.height() * 0.42;
        let c = if (i as f32 / n as f32) >= *pos || granular.is_some() {
            alpha(accent, 0.7)
        } else {
            alpha(accent, 0.3)
        };
        p.line_segment(
            [
                Pos2::new(x, inner.center().y - h),
                Pos2::new(x, inner.center().y + h),
            ],
            Stroke::new((bw - 0.6).max(0.6), c),
        );
    }
    p.line_segment(
        [
            Pos2::new(x_of(*pos), inner.top() - 4.0),
            Pos2::new(x_of(*pos), inner.bottom() + 4.0),
        ],
        Stroke::new(2.0, Color32::WHITE),
    );
    if let Some(l) = live {
        p.line_segment(
            [
                Pos2::new(x_of(l), inner.top()),
                Pos2::new(x_of(l), inner.bottom()),
            ],
            Stroke::new(1.0, alpha(Color32::WHITE, 0.5)),
        );
    }
    p.text(
        rect.left_top() + Vec2::new(10.0, 8.0),
        Align2::LEFT_TOP,
        &smp.name,
        &name,
    );
    p.text(
        rect.right_bottom() - Vec2::new(10.0, 6.0),
        Align2::RIGHT_BOTTOM,
        &format!("{:.2} s · POS {:.0}%", smp.seconds(), *pos * 100.0),
        &small,
    );
    changed
}

// ---------------------------------------------------------------------------
// The arpeggiator's step pattern
// ---------------------------------------------------------------------------

fn step_rect(rect: Rect, i: usize, cell_w: f32, gap: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(rect.left() + i as f32 * (cell_w + gap), rect.top()),
        Vec2::new(cell_w, rect.height()),
    )
}

/// Velocity bars across `rect` (drag to draw). Dimmed bars are rests.
/// Returns whether any changed.
pub(crate) fn step_bars(
    ui: &mut Ui<'_>,
    rect: Rect,
    values: &mut [f32],
    on: &[bool],
    playhead: Option<usize>,
    gap: f32,
    accent: Color32,
) -> bool {
    let n = values.len();
    let cell_w = (rect.width() + gap) / n as f32 - gap;
    let drag = hit(ui, "step_bars", rect);
    let mut changed = false;
    if drag.dragging
        && let Some(pos) = drag.pos
    {
        for (i, v) in values.iter_mut().enumerate() {
            let c = step_rect(rect, i, cell_w, gap);
            if pos.x >= c.left() - gap * 0.5 && pos.x < c.right() + gap * 0.5 {
                let nv = ((c.bottom() - pos.y) / c.height()).clamp(0.05, 1.0);
                if (*v - nv).abs() > 1e-4 {
                    *v = nv;
                    changed = true;
                }
            }
        }
    }
    if drag.hovered || drag.dragging {
        ui.set_cursor(MouseCursor::NsResize);
    }
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let mut p = ui.painter();
    for (i, v) in values.iter().enumerate() {
        let c = step_rect(rect, i, cell_w, gap);
        p.rect_filled(c, 4.0, pal.well);
        p.inner_shadow(c, 4.0, 0.5);
        let lit = on.get(i).copied().unwrap_or(true);
        let playing = playhead == Some(i);
        let h = c.height() * v.clamp(0.0, 1.0);
        let bar = Rect::from_min_max(
            Pos2::new(c.left() + 2.0, c.bottom() - h),
            Pos2::new(c.right() - 2.0, c.bottom() - 1.0),
        );
        let colour = if !lit {
            alpha(pal.text_dim, 0.35)
        } else if playing {
            mix(accent, Color32::WHITE, 0.35)
        } else {
            accent
        };
        p.rrect_gradient(bar, 2.0, shade(colour, -0.05), shade(colour, -0.35));
        if lit && h > 3.0 {
            // a bright cap on the bar's top
            let y = bar.top() + 1.0;
            p.line_segment(
                [Pos2::new(bar.left(), y), Pos2::new(bar.right(), y)],
                Stroke::new(4.0, alpha(colour, 0.35)),
            );
            p.line_segment(
                [Pos2::new(bar.left(), y), Pos2::new(bar.right(), y)],
                Stroke::new(2.0, mix(colour, Color32::WHITE, 0.55)),
            );
        }
        if playing {
            p.rect_stroke(
                c.expand(1.5),
                5.0,
                Stroke::new(1.5, alpha(Color32::WHITE, 0.6)),
            );
        }
    }
    changed
}

/// A row of step on/off pads matching [`step_bars`]. Returns whether one
/// was switched.
pub(crate) fn step_toggles(
    ui: &mut Ui<'_>,
    rect: Rect,
    on: &mut [bool],
    len: usize,
    playhead: Option<usize>,
    gap: f32,
    accent: Color32,
) -> bool {
    let n = on.len();
    let cell_w = (rect.width() + gap) / n as f32 - gap;
    let drag = hit(ui, "step_toggles", rect);
    let mut changed = false;
    if drag.started
        && let Some(pos) = drag.origin
        && let Some(i) = (0..n).find(|&i| {
            step_rect(rect, i, cell_w, gap)
                .expand(gap * 0.5)
                .contains(pos)
        })
    {
        on[i] = !on[i];
        changed = true;
    }
    if drag.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let number = theme.typography.scale().size(10.0);
    let mut p = ui.painter();
    for (i, &step_on) in on.iter().enumerate() {
        let c = step_rect(rect, i, cell_w, gap);
        let inside = i < len;
        p.rrect_gradient(c, 6.0, shade(pal.knob, 0.12), shade(pal.knob, -0.2));
        p.rect_stroke(c.shrink(0.5), 6.0, Stroke::new(1.0, pal.shadow));
        p.text(
            Pos2::new(c.center().x, c.top() + 10.0),
            Align2::CENTER_CENTER,
            &format!("{}", i + 1),
            &number.color(alpha(pal.text, if inside { 0.75 } else { 0.3 })),
        );
        let led = Rect::from_center_size(
            Pos2::new(c.center().x, c.bottom() - 9.0),
            Vec2::new(c.width() - 18.0, 5.0),
        );
        let lit = step_on && inside;
        let colour = if lit {
            if playhead == Some(i) {
                mix(accent, Color32::WHITE, 0.5)
            } else {
                accent
            }
        } else {
            alpha(pal.text_dim, if inside { 0.25 } else { 0.1 })
        };
        if lit {
            p.soft_rect(led, 3.0, alpha(accent, 0.5), 6.0);
        }
        p.rect_filled(led, 3.0, colour);
    }
    changed
}

// ---------------------------------------------------------------------------
// Header widgets
// ---------------------------------------------------------------------------

/// A round undo (curved arrow left) or redo (right) button centred on `c`.
/// Greyed out when disabled. Returns whether it was clicked.
pub(crate) fn history_button(ui: &mut Ui<'_>, c: Pos2, redo: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(28.0));
    let drag = hit(ui, ("history", redo), rect);
    let hot = enabled && drag.hovered;
    if hot {
        ui.set_cursor(MouseCursor::Hand);
    }
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let mut p = ui.painter();
    p.disc_gradient(
        c,
        13.0,
        shade(pal.knob, if hot { 0.25 } else { 0.12 }),
        shade(pal.knob, -0.15),
    );
    p.circle_stroke(c, 13.0, Stroke::new(1.0, pal.shadow));
    let colour = if enabled {
        pal.text
    } else {
        alpha(pal.text_dim, 0.45)
    };
    // an arc over the top, with an arrow head at the start
    let dir = if redo { -1.0 } else { 1.0 };
    let pts: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (0.15 + 0.85 * i as f32 / 16.0);
            Pos2::new(c.x + dir * 6.5 * a.cos(), c.y + 2.5 - 6.5 * a.sin())
        })
        .collect();
    p.line_rounded(&pts, Stroke::new(1.8, colour));
    let tip = pts[pts.len() - 1];
    p.polygon(
        &[
            tip + Vec2::new(dir * 0.5, 4.5),
            tip + Vec2::new(dir * 4.0, -1.0),
            tip + Vec2::new(dir * -4.0, 0.5),
        ],
        colour,
    );
    enabled && drag.started
}

fn star_points(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            c + Vec2::new(a.cos(), a.sin()) * rr
        })
        .collect()
}

/// A star that toggles a favourite. Returns whether it was clicked.
pub(crate) fn star(ui: &mut Ui<'_>, rect: Rect, on: bool) -> bool {
    let drag = hit(ui, ("star", rect.min.x as i32, rect.min.y as i32), rect);
    if drag.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    let colour = if on {
        colours().arp
    } else if drag.hovered {
        Color32::from_gray(190)
    } else {
        Color32::from_gray(110)
    };
    let pts = star_points(rect.center(), 7.0);
    let mut p = ui.painter();
    if on {
        p.polygon(&pts, colour);
    }
    p.closed_line(&pts, Stroke::new(1.2, colour));
    drag.started
}

/// A die: click for a new random sound. Returns whether it was clicked.
pub(crate) fn dice(ui: &mut Ui<'_>, rect: Rect) -> bool {
    let drag = hit(ui, "dice", rect);
    if drag.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    let theme = ui.theme().clone();
    let fg = if drag.hovered {
        colours().e1
    } else {
        theme.palette.text
    };
    let b = rect.shrink(4.0);
    let mut p = ui.painter();
    p.rect_filled(b, 5.0, theme.palette.well);
    p.rect_stroke(b.shrink(0.65), 5.0, Stroke::new(1.3, fg));
    let c = b.center();
    let o = b.width() * 0.26;
    for (dx, dy) in [
        (-1.0, -1.0),
        (1.0, 1.0),
        (0.0, 0.0),
        (1.0, -1.0),
        (-1.0, 1.0),
    ] {
        p.circle_filled(Pos2::new(c.x + dx * o, c.y + dy * o), 1.8, fg);
    }
    drag.started
}

/// Audio-thread load: a small bar and a percentage. Turns red above 75 %.
pub(crate) fn cpu_meter(ui: &mut Ui<'_>, rect: Rect, shared: &Shared) {
    let (avg, peak) = shared.cpu();
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let hot = peak > 0.75;
    let colour = if hot {
        Color32::from_rgb(235, 80, 70)
    } else if peak > 0.5 {
        colours().arp
    } else {
        colours().amp
    };
    let dim = theme.typography.scale().size(10.0).color(pal.text_dim);
    let value = theme
        .typography
        .value(10.0)
        .color(if hot { colour } else { pal.text });
    let mut p = ui.painter();
    p.text(
        Pos2::new(rect.left(), rect.top() + 6.0),
        Align2::LEFT_CENTER,
        "CPU",
        &dim,
    );
    p.text(
        Pos2::new(rect.right(), rect.top() + 6.0),
        Align2::RIGHT_CENTER,
        &format!("{:.0}%", (avg * 100.0).min(999.0)),
        &value,
    );
    let bar = Rect::from_min_size(
        Pos2::new(rect.left(), rect.bottom() - 8.0),
        Vec2::new(rect.width(), 5.0),
    );
    p.rect_filled(bar, 2.0, pal.well);
    let w = |x: f32| bar.left() + bar.width() * x.clamp(0.0, 1.0);
    p.rect_filled(
        Rect::from_min_max(bar.min, Pos2::new(w(avg), bar.bottom())),
        2.0,
        colour,
    );
    p.line_segment(
        [
            Pos2::new(w(peak), bar.top() - 1.0),
            Pos2::new(w(peak), bar.bottom() + 1.0),
        ],
        Stroke::new(1.5, Color32::WHITE),
    );
    ui.tooltip(rect,
        format!(
            "Audio processing load: {:.0}% on average, {:.0}% at the recent peak (the white mark). Above 100% the audio breaks up; fewer voices, less unison, 1× oversampling or a larger buffer help.",
            avg * 100.0,
            peak * 100.0
        ),
    );
}

/// The tempo: editable BPM, or the host's tempo when hosted.
/// Up and down arrows stacked in `rect`, at the right of a number box.
/// Returns +1 or -1 on the frame one is pressed.
pub(crate) fn stepper(ui: &mut Ui<'_>, rect: Rect) -> i32 {
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let half = rect.height() * 0.5;
    let up = Rect::from_min_size(rect.min, Vec2::new(rect.width(), half));
    let down = Rect::from_min_size(
        Pos2::new(rect.left(), rect.top() + half),
        Vec2::new(rect.width(), half),
    );
    let mut step = 0;
    for (r, icon, dir) in [(up, Icon::ChevronUp, 1), (down, Icon::ChevronDown, -1)] {
        let hovered = ui.hovers(r);
        if hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if ui.pressed_in(r) {
            step = dir;
        }
        let ink = if hovered { pal.text } else { pal.text_dim };
        let glyph = Rect::from_center_size(r.center(), Vec2::splat(half.min(10.0) + 2.0));
        ichos::vello::paint_icon(&mut ui.painter(), icon, glyph, ink);
    }
    step
}

pub(crate) fn tempo_box(
    ui: &mut Ui<'_>,
    rect: Rect,
    params: &Params,
    shared: &Shared,
    host_clock: bool,
) {
    if host_clock {
        paint_surface(ui, rect, 6.0, SurfaceKind::Well);
        let theme = ui.theme().clone();
        let style = theme.typography.value(13.0).color(theme.palette.text_dim);
        ui.text_in(
            rect,
            Align2::CENTER_CENTER,
            &format!("{:.1} BPM", shared.tempo()),
            &style,
        );
        ui.tooltip(rect, "Tempo follows the host");
    } else {
        let mut t = params.bpm.get();
        let arrows = Rect::from_min_max(Pos2::new(rect.right() - 16.0, rect.top()), rect.max);
        let field = Rect::from_min_max(rect.min, Pos2::new(arrows.left() - 2.0, rect.bottom()));
        let r = NumberBox::value(&mut t, 40.0..=240.0)
            .decimals(1)
            .unit("BPM")
            .id(Id::new("tempo"))
            .show(ui, field);
        if r.changed {
            let _ = params.bpm.set(t.clamp(40.0, 240.0));
        }
        let step = stepper(ui, arrows);
        if step != 0 {
            let _ = params.bpm.set((t.round() + step as f32).clamp(40.0, 240.0));
        }
        ui.tooltip(
            rect,
            "Tempo for synced LFOs, delay and the arpeggiator · drag or double-click to type",
        );
    }
}
