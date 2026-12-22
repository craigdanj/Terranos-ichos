//! The wavetable editor window: draw frames, edit harmonics, morph between
//! key frames, or analyse an audio file into a table.

use super::col;
use crate::wavetables::{DISPLAY_LEN, FRAME_LEN};
use crate::wtedit::{self, Basic, Draft, HARMONIC_VIEW, MAX_FRAMES};
use crug::prelude::*;
use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};

/// What the window asks the app to do.
pub enum Action {
    None,
    Close,
    /// Save the draft and select it on the editor's engine.
    Save,
}

pub struct WtEditor {
    pub engine: usize,
    pub draft: Draft,
    pub frame: usize,
    pub(crate) spread_to: usize,
    pub(crate) audio_frames: usize,
    /// Pitch for audio analysis in Hz; 0 = detect.
    pub(crate) pitch: f32,
    pub(crate) last: Option<(f32, f32)>,
    pub status: String,
    pub(crate) undo: Vec<Draft>,
    pub(crate) preview: Vec<Vec<f32>>,
    pub(crate) preview_dirty: bool,
}

impl WtEditor {
    pub fn new(engine: usize, draft: Draft) -> Self {
        WtEditor {
            engine,
            draft,
            frame: 0,
            spread_to: 32,
            audio_frames: 64,
            pitch: 0.0,
            last: None,
            status: String::new(),
            undo: vec![],
            preview: vec![],
            preview_dirty: true,
        }
    }

    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.draft.clone());
        if self.undo.len() > 40 {
            self.undo.remove(0);
        }
        self.preview_dirty = true;
    }

    pub(crate) fn accent(&self) -> Color32 {
        if self.engine == 0 { col::E1 } else { col::E2 }
    }

    /// Load an audio file and turn it into frames.
    pub fn analyse_file(&mut self, path: &std::path::Path) {
        match wtedit::read_mono(path).and_then(|(x, sr)| {
            wtedit::from_audio(
                &x,
                sr,
                self.audio_frames,
                (self.pitch > 0.0).then_some(self.pitch),
            )
        }) {
            Ok(a) => {
                self.checkpoint();
                self.draft.frames = a.frames;
                if let Some(stem) = path.file_stem() {
                    self.draft.name = stem.to_string_lossy().to_string();
                }
                self.frame = 0;
                self.status = format!(
                    "Analysed {} frames at {:.1} Hz",
                    self.draft.frames.len(),
                    a.f0
                );
            }
            Err(e) => self.status = format!("Couldn't analyse: {e}"),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Action {
        let mut open = true;
        let mut action = Action::None;
        let accent = self.accent();
        egui::Window::new(format!("Wavetable editor · Engine {}", self.engine + 1))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_pos(pos2(120.0, 90.0))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                self.frame = self.frame.min(self.draft.frames.len() - 1);
                if self.preview_dirty {
                    let step = FRAME_LEN / DISPLAY_LEN;
                    self.preview = self
                        .draft
                        .frames
                        .iter()
                        .map(|f| (0..DISPLAY_LEN).map(|i| f[i * step]).collect())
                        .collect();
                    self.preview_dirty = false;
                }
                self.header(ui, accent);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        self.canvas(ui, accent);
                        self.harmonic_bars(ui, accent);
                    });
                    ui.vertical(|ui| {
                        let n = self.draft.frames.len();
                        let mut pos = if n > 1 {
                            self.frame as f32 / (n - 1) as f32
                        } else {
                            0.0
                        };
                        let r = ui.add(
                            WavetableView::new(&self.preview, &mut pos)
                                .size(Vec2::new(300.0, 190.0))
                                .accent(accent)
                                .label(&self.draft.name),
                        );
                        if r.changed() {
                            self.frame = (pos * (n - 1) as f32).round() as usize;
                        }
                        self.side_tools(ui, accent);
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&self.status).small().weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                PillButton::new(format!(
                                    "SAVE & USE ON ENGINE {}",
                                    self.engine + 1
                                ))
                                .accent(accent),
                            )
                            .clicked()
                        {
                            action = Action::Save;
                        }
                        if ui.add(PillButton::new("CANCEL")).clicked() {
                            action = Action::Close;
                        }
                    });
                });
            });
        if !open {
            action = Action::Close;
        }
        action
    }

    fn header(&mut self, ui: &mut Ui, accent: Color32) {
        ui.horizontal(|ui| {
            crug::caption(ui, "NAME");
            ui.add(egui::TextEdit::singleline(&mut self.draft.name).desired_width(200.0));
            ui.add_space(16.0);
            crug::caption(ui, "FRAME");
            let n = self.draft.frames.len();
            if ui
                .add(IconButton::new(Icon::ChevronLeft).diameter(22.0))
                .clicked()
            {
                self.frame = self.frame.saturating_sub(1);
            }
            ui.label(egui::RichText::new(format!("{:>3} / {}", self.frame + 1, n)).monospace());
            if ui
                .add(IconButton::new(Icon::ChevronRight).diameter(22.0))
                .clicked()
            {
                self.frame = (self.frame + 1).min(n - 1);
            }
            if ui
                .add_enabled(n < MAX_FRAMES, egui::Button::new("Duplicate"))
                .on_hover_text("Copy this frame and insert it after")
                .clicked()
            {
                self.checkpoint();
                self.frame = self.draft.duplicate(self.frame);
            }
            if ui.add_enabled(n > 1, egui::Button::new("Delete")).clicked() {
                self.checkpoint();
                self.draft.remove(self.frame);
            }
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                if let Some(d) = self.undo.pop() {
                    self.draft = d;
                    self.preview_dirty = true;
                }
            }
            let _ = accent;
        });
    }

    /// The drawing area for the current frame, with its neighbours ghosted.
    fn canvas(&mut self, ui: &mut Ui, accent: Color32) {
        let theme = crug::theme(ui.ctx());
        let pal = &theme.palette;
        let (rect, r) = ui.allocate_exact_size(vec2(640.0, 268.0), Sense::click_and_drag());
        let inner = rect.shrink2(vec2(10.0, 12.0));
        let to_screen = |i: usize, y: f32| {
            pos2(
                inner.left() + i as f32 / (FRAME_LEN - 1) as f32 * inner.width(),
                inner.center().y - y * inner.height() * 0.5,
            )
        };
        let to_draft = |p: Pos2| {
            (
                ((p.x - inner.left()) / inner.width()).clamp(0.0, 1.0),
                (-(p.y - inner.center().y) / (inner.height() * 0.5)).clamp(-1.0, 1.0),
            )
        };
        if r.drag_started() || (r.clicked() && self.last.is_none()) {
            self.checkpoint();
            self.last = r.interact_pointer_pos().map(to_draft);
        }
        if r.dragged() || r.clicked() {
            if let Some(p) = r.interact_pointer_pos().map(to_draft) {
                let from = self.last.unwrap_or(p);
                self.draft.draw(self.frame, from, p);
                self.last = Some(p);
                self.preview_dirty = true;
            }
        }
        if r.drag_stopped() || r.clicked() {
            self.last = None;
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 10.0, pal.screen);
        crug::paint::inner_shadow(&p, rect, 10.0, 0.6);
        for i in 0..=8 {
            let x = inner.left() + inner.width() * i as f32 / 8.0;
            p.line_segment(
                [pos2(x, inner.top()), pos2(x, inner.bottom())],
                Stroke::new(1.0, pal.grid),
            );
        }
        for y in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let yy = inner.center().y - y * inner.height() * 0.5;
            p.line_segment(
                [pos2(inner.left(), yy), pos2(inner.right(), yy)],
                Stroke::new(if y == 0.0 { 1.5 } else { 1.0 }, pal.grid),
            );
        }
        let line = |f: &[f32]| -> Vec<Pos2> {
            (0..FRAME_LEN)
                .step_by(4)
                .chain([FRAME_LEN - 1])
                .map(|i| to_screen(i, f[i]))
                .collect()
        };
        for nb in [self.frame.wrapping_sub(1), self.frame + 1] {
            if let Some(f) = self.draft.frames.get(nb) {
                p.add(egui::Shape::line(
                    line(f),
                    Stroke::new(1.0, crug::paint::alpha(accent, 0.25)),
                ));
            }
        }
        crug::paint::glow_curve(&p, line(&self.draft.frames[self.frame]), 2.0, accent, 0.5);
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        r.on_hover_text("Draw with the mouse. Neighbouring frames are shown faintly.");
    }

    /// Bars for the first harmonics of the current frame; drag to change them.
    fn harmonic_bars(&mut self, ui: &mut Ui, accent: Color32) {
        crug::caption(ui, "HARMONICS — drag a bar to change it");
        let theme = crug::theme(ui.ctx());
        let pal = &theme.palette;
        let (rect, r) = ui.allocate_exact_size(vec2(640.0, 120.0), Sense::click_and_drag());
        let h = self.draft.harmonics(self.frame, HARMONIC_VIEW);
        let w = rect.width() / HARMONIC_VIEW as f32;
        // log-ish display so quiet harmonics stay visible: 0 dB at the top, −60 at the bottom
        let to_h = |a: f32| ((20.0 * a.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        let from_h = |t: f32| {
            if t <= 0.01 {
                0.0
            } else {
                10f32.powf((t * 60.0 - 60.0) / 20.0)
            }
        };
        if r.drag_started() || r.clicked() {
            self.checkpoint();
        }
        if r.dragged() || r.clicked() {
            if let Some(p) = r.interact_pointer_pos() {
                let k = (((p.x - rect.left()) / w).floor() as usize).min(HARMONIC_VIEW - 1);
                let t = ((rect.bottom() - p.y) / rect.height()).clamp(0.0, 1.0);
                self.draft.set_harmonic(self.frame, k + 1, from_h(t));
                self.preview_dirty = true;
            }
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8.0, pal.screen);
        for (i, a) in h.iter().enumerate() {
            let t = to_h(*a);
            let x0 = rect.left() + i as f32 * w + 2.0;
            let bar = Rect::from_min_max(
                pos2(x0, rect.bottom() - t * (rect.height() - 4.0) - 2.0),
                pos2(x0 + w - 4.0, rect.bottom() - 2.0),
            );
            p.rect_filled(bar, 2.0, crug::paint::alpha(accent, 0.35 + 0.5 * t));
            if i % 4 == 0 || i == 0 {
                p.text(
                    pos2(x0 + 1.0, rect.top() + 2.0),
                    egui::Align2::LEFT_TOP,
                    format!("{}", i + 1),
                    egui::FontId::proportional(8.0),
                    pal.text_dim,
                );
            }
        }
    }

    fn side_tools(&mut self, ui: &mut Ui, accent: Color32) {
        crug::caption(ui, "THIS FRAME");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for b in Basic::ALL {
                if ui.add(PillButton::new(b.name()).accent(accent)).clicked() {
                    self.checkpoint();
                    self.draft.fill(self.frame, b);
                }
            }
            if ui
                .add(PillButton::new("SMOOTH").accent(accent))
                .on_hover_text("Halve the number of harmonics: softens a drawn frame")
                .clicked()
            {
                self.checkpoint();
                let h = self.draft.harmonics(self.frame, FRAME_LEN / 2 - 1);
                let top = h.iter().rposition(|a| *a > 1e-3).unwrap_or(1) + 1;
                self.draft.smooth(self.frame, (top / 2).max(1));
            }
            if ui
                .add(PillButton::new("NORMALISE").accent(accent))
                .on_hover_text("Remove DC offset and scale to full level")
                .clicked()
            {
                self.checkpoint();
                self.draft.normalise(self.frame);
            }
        });
        ui.add_space(4.0);
        crug::caption(ui, "WHOLE TABLE");
        ui.horizontal(|ui| {
            let mut n = self.spread_to as f32;
            if ui.add(NumberBox::new(&mut n, 2.0..=256.0).speed(0.3).decimals(0).width(56.0)).changed() {
                self.spread_to = n as usize;
            }
            if ui.add(PillButton::new("MORPH TO FRAMES").accent(accent)).on_hover_text("Crossfade between the current frames to make this many: draw a few key frames, then morph").clicked() {
                self.checkpoint();
                self.draft.spread(self.spread_to);
                self.frame = 0;
                self.status = format!("{} frames", self.draft.frames.len());
            }
        });
        ui.add_space(4.0);
        crug::caption(ui, "FROM AUDIO (spectral analysis)");
        ui.horizontal(|ui| {
            let mut n = self.audio_frames as f32;
            if ui
                .add(
                    NumberBox::new(&mut n, 1.0..=256.0)
                        .speed(0.3)
                        .decimals(0)
                        .unit("fr")
                        .width(64.0),
                )
                .on_hover_text("Frames to take across the recording")
                .changed()
            {
                self.audio_frames = n as usize;
            }
            ui.add(
                NumberBox::new(&mut self.pitch, 0.0..=2000.0)
                    .speed(0.5)
                    .decimals(1)
                    .unit("Hz")
                    .width(80.0),
            )
            .on_hover_text("Pitch of the recording; 0 = detect it");
        });
        if ui.add(PillButton::new("ANALYSE AUDIO FILE…").accent(accent)).on_hover_text("Pick a .wav of a pitched sound: each frame is one cycle rebuilt from its harmonics").clicked() {
            if let Some(path) = rfd::FileDialog::new().add_filter("Audio (WAV)", &["wav", "WAV"]).set_title("Wavetable from audio").pick_file() {
                self.analyse_file(&path);
            }
        }
        ui.label(
            egui::RichText::new(if self.pitch > 0.0 {
                "Pitch set by hand".to_string()
            } else {
                "Pitch: detected automatically".to_string()
            })
            .small()
            .weak(),
        );
    }
}
