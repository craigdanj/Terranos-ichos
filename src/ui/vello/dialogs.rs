//! Windows over the panel: settings (audio, MIDI and the colour theme),
//! saving a preset, the preset browser and the wavetable editor.

use super::menu::{Kind, Open};
use super::widgets::{hint, hit, star};
use super::{Panel, SIZE};
use crate::presets::{self, Favourites};
use super::themes::{ColourTheme, colours};
use crate::ui::{App, DeviceAction, wt_editor::WtEditor};
use crate::wavetables::{DISPLAY_LEN, FRAME_LEN};
use crate::wtedit::{Basic, HARMONIC_VIEW, MAX_FRAMES};
use ichos::vello::paint::alpha;
use ichos::vello::skin::SurfaceKind;
use ichos::vello::{
    Align2, Color32, Icon, IconButton, Id, MouseCursor, NumberBox, PillButton, Pos2, Rect, Stroke,
    ToggleChip, Ui, Vec2, WavetableView, paint_surface,
};

/// The settings window in the desktop app, with audio and MIDI.
const SETTINGS: Rect = Rect {
    min: Pos2::new(494.0, 180.0),
    max: Pos2::new(954.0, 540.0),
};
/// The settings window in a plugin, where the host has audio and MIDI.
const PLUGIN_SETTINGS: Rect = Rect {
    min: Pos2::new(494.0, 200.0),
    max: Pos2::new(954.0, 476.0),
};

fn settings_rect(app: &App) -> Rect {
    if app.host.devices().is_some() {
        SETTINGS
    } else {
        PLUGIN_SETTINGS
    }
}
const SAVE: Rect = Rect {
    min: Pos2::new(514.0, 150.0),
    max: Pos2::new(934.0, 350.0),
};
const BROWSER: Rect = Rect {
    min: Pos2::new(470.0, 64.0),
    max: Pos2::new(960.0, 680.0),
};
const WT: Rect = Rect {
    min: Pos2::new(184.0, 90.0),
    max: Pos2::new(1264.0, 720.0),
};

/// Where the open windows are: what's beneath them can't be clicked.
pub(crate) fn open_rects(app: &App) -> Vec<Rect> {
    let mut v = Vec::new();
    if app.wt_editor.is_some() {
        v.push(WT);
    }
    if app.browser.open {
        v.push(BROWSER);
    }
    if app.show_save {
        v.push(SAVE);
    }
    if app.show_settings {
        v.push(settings_rect(app));
    }
    v
}

/// Draws the open windows, the last on top.
pub(crate) fn show(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let rects = open_rects(app);
    // each window is beneath the ones drawn after it
    let mut above: Vec<Rect> = rects.clone();
    if app.wt_editor.is_some() {
        above.retain(|r| *r != WT);
        ui.beneath(&above, |ui| wt_window(ui, app));
    }
    if app.browser.open {
        above.retain(|r| *r != BROWSER);
        ui.beneath(&above, |ui| browser_window(ui, app));
    }
    if app.show_save {
        above.retain(|r| *r != SAVE);
        ui.beneath(&above, |ui| save_window(ui, app, panel));
    }
    if app.show_settings {
        settings_window(ui, app, panel);
    }
}

/// A window's frame and title. Returns its body and whether its close
/// button was clicked.
fn window(ui: &mut Ui<'_>, r: Rect, title: &str) -> (Rect, bool) {
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    {
        let mut p = ui.painter();
        p.rect_filled(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE.0 as f32, SIZE.1 as f32)),
            0.0,
            Color32::from_black_alpha(40),
        );
        p.soft_rect(
            r.translate(Vec2::new(0.0, 10.0)),
            16.0,
            Color32::from_black_alpha(190),
            28.0,
        );
    }
    paint_surface(ui, r, 16.0, SurfaceKind::Module);
    let style = theme.typography.heading(0.8).color(pal.text);
    ui.text(
        Pos2::new(r.left() + 20.0, r.top() + 24.0),
        Align2::LEFT_CENTER,
        title,
        &style,
    );
    let close = IconButton::new(Icon::Close)
        .ghost()
        .diameter(24.0)
        .show_at(ui, Pos2::new(r.right() - 22.0, r.top() + 24.0))
        .clicked;
    ui.painter().line_segment(
        [
            Pos2::new(r.left() + 14.0, r.top() + 46.0),
            Pos2::new(r.right() - 14.0, r.top() + 46.0),
        ],
        Stroke::new(1.0, alpha(pal.shadow, 0.8)),
    );
    (
        Rect::from_min_max(
            Pos2::new(r.left() + 20.0, r.top() + 58.0),
            r.max - Vec2::new(20.0, 16.0),
        ),
        close,
    )
}

/// A one-line text field. It's an egui field over the panel; without the
/// overlay (an offscreen render) the text is drawn in a box. Returns
/// whether Enter was pressed in it.
fn text_field(
    ui: &mut Ui<'_>,
    id: &str,
    r: Rect,
    text: &mut String,
    hint_text: &str,
    focus: bool,
) -> bool {
    if ui.egui_ctx().is_none() {
        paint_surface(ui, r, 6.0, SurfaceKind::Well);
        let theme = ui.theme().clone();
        let (shown, colour) = if text.is_empty() {
            (hint_text, theme.palette.text_dim)
        } else {
            (text.as_str(), theme.palette.text)
        };
        let style = theme
            .typography
            .label()
            .size(12.0)
            .weight(450.0)
            .color(colour);
        ui.text(
            Pos2::new(r.left() + 8.0, r.center().y),
            Align2::LEFT_CENTER,
            shown,
            &style,
        );
        return false;
    }
    ui.egui_in(id.to_string(), r, |eui| {
        let resp = eui.add_sized(
            [r.width(), r.height()],
            egui::TextEdit::singleline(text).hint_text(hint_text),
        );
        if focus {
            resp.request_focus();
        }
        resp.lost_focus() && eui.input(|i| i.key_pressed(egui::Key::Enter))
    })
}

fn pill(ui: &mut Ui<'_>, text: &str, accent: Color32, at: Pos2) -> ichos::vello::Response {
    let b = PillButton::new(text).accent(accent);
    let w = b.measure(ui).x - 10.0;
    b.size(Vec2::new(w, 26.0)).show(ui, at)
}

fn pill_width(ui: &mut Ui<'_>, text: &str) -> f32 {
    PillButton::new(text).measure(ui).x - 10.0
}

/// A dark box showing `text` with a ▾. Returns whether it was clicked.
fn choice_box(ui: &mut Ui<'_>, id: &str, r: Rect, text: &str) -> bool {
    let drag = hit(ui, ("choice", id), r);
    if drag.hovered {
        ui.set_cursor(MouseCursor::Hand);
    }
    paint_surface(ui, r, 6.0, SurfaceKind::Well);
    let theme = ui.theme().clone();
    let style = theme
        .typography
        .label()
        .size(12.0)
        .weight(450.0)
        .color(theme.palette.text);
    ui.painter().clipped(r.shrink2(Vec2::new(8.0, 0.0)), |p| {
        p.text(
            Pos2::new(r.left() + 10.0, r.center().y),
            Align2::LEFT_CENTER,
            text,
            &style,
        );
    });
    let c = Pos2::new(r.right() - 12.0, r.center().y);
    ui.painter().polygon(
        &[
            c + Vec2::new(-4.0, -2.0),
            c + Vec2::new(4.0, -2.0),
            c + Vec2::new(0.0, 3.0),
        ],
        theme.palette.text_dim,
    );
    drag.started
}

// ---------------------------------------------------------------------------
// Settings: audio, MIDI and the colour theme
// ---------------------------------------------------------------------------

fn settings_window(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let (body, close) = window(ui, settings_rect(app), "Settings");
    if close {
        app.show_settings = false;
    }
    let Some(d) = app.host.devices() else {
        hint(
            ui,
            Rect::from_min_size(body.min, Vec2::new(body.width(), 20.0)),
            "Audio and MIDI are set by the host.",
        );
        let r = pill(
            ui,
            "PANIC",
            colours().e1,
            Pos2::new(body.left(), body.top() + 34.0),
        );
        if r.clicked {
            app.host.panic();
        }
        ui.tooltip(r.rect, "All notes off");
        let y = body.top() + 84.0;
        let y = y + theme_picker(ui, app, body, y);
        hint(
            ui,
            Rect::from_min_size(
                Pos2::new(body.left(), y + 14.0),
                Vec2::new(body.width(), 18.0),
            ),
            "The interface scales with the window: drag its corner.",
        );
        return;
    };
    let theme = ui.theme().clone();
    let dim = theme
        .typography
        .label()
        .size(11.5)
        .weight(450.0)
        .color(theme.palette.text_dim);
    ui.text_in(
        Rect::from_min_size(body.min, Vec2::new(body.width(), 18.0)),
        Align2::LEFT_CENTER,
        &d.status,
        &dim,
    );
    let mut y = body.top() + 34.0;
    for (label, value, midi) in [
        (
            "OUTPUT",
            d.output.clone().unwrap_or_else(|| "System default".into()),
            false,
        ),
        (
            "MIDI INPUT",
            d.midi_input.clone().unwrap_or_else(|| "None".into()),
            true,
        ),
    ] {
        super::widgets::caption(ui, Pos2::new(body.left(), y + 14.0), label);
        let r = Rect::from_min_max(
            Pos2::new(body.left() + 96.0, y),
            Pos2::new(body.right(), y + 28.0),
        );
        if choice_box(ui, label, r, &value) {
            panel.menu = Some(Open::new(r.left_bottom(), Kind::Devices { midi }));
        }
        y += 38.0;
    }
    y += 6.0;
    let mut x = body.left();
    let mut action = None;
    for (text, a) in [
        ("RESTART AUDIO", DeviceAction::RestartAudio),
        ("REFRESH DEVICES", DeviceAction::RefreshDevices),
        ("PANIC", DeviceAction::Panic),
    ] {
        let r = pill(ui, text, colours().e1, Pos2::new(x, y));
        if r.clicked {
            action = Some(a);
        }
        if text == "PANIC" {
            ui.tooltip(r.rect, "All notes off");
        }
        x = r.rect.right() + 10.0;
    }
    if let Some(a) = action {
        app.device_action(a);
    }
    let y = y + 50.0;
    let y = y + theme_picker(ui, app, body, y);
    hint(
        ui,
        Rect::from_min_size(
            Pos2::new(body.left(), y + 14.0),
            Vec2::new(body.width(), 18.0),
        ),
        "The interface scales with the window: drag its corner.",
    );
    hint(
        ui,
        Rect::from_min_size(
            Pos2::new(body.left(), y + 34.0),
            Vec2::new(body.width(), 18.0),
        ),
        "Computer keys: A W S E D F T G Y H U J K O L P ;   ·   Z / X = octave",
    );
}

/// The colour themes as swatches across `body`, under a THEME caption at
/// `y`: each shows its body, a module and its part colours, with its name
/// under it. Clicking one draws the panel in it. Returns the height used.
fn theme_picker(ui: &mut Ui<'_>, app: &mut App, body: Rect, y: f32) -> f32 {
    super::widgets::caption(ui, Pos2::new(body.left(), y + 7.0), "THEME");
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let name = theme.typography.label().size(11.0);
    let lit = colours().e1;
    let n = ColourTheme::ALL.len() as f32;
    let gap = 9.0;
    let w = ((body.width() - gap * (n - 1.0)) / n).min(84.0);
    let top = y + 22.0;
    for (i, t) in ColourTheme::ALL.into_iter().enumerate() {
        let tile = Rect::from_min_size(
            Pos2::new(body.left() + i as f32 * (w + gap), top),
            Vec2::new(w, 38.0),
        );
        let whole = Rect::from_min_max(tile.min, Pos2::new(tile.right(), tile.bottom() + 22.0));
        let drag = hit(ui, ("colour theme", i), whole);
        if drag.hovered {
            ui.set_cursor(MouseCursor::Hand);
        }
        if drag.started {
            app.colour_theme = t;
        }
        let on = app.colour_theme == t;
        let (tp, parts) = (t.palette(), t.sections());
        {
            let mut p = ui.painter();
            p.rect_filled(tile, 8.0, tp.background);
            let module = tile.shrink(5.0);
            p.rect_filled(module, 5.0, tp.module);
            p.line_segment(
                [module.left_top() + Vec2::new(5.0, 0.5), module.right_top() + Vec2::new(-5.0, 0.5)],
                Stroke::new(1.0, alpha(tp.highlight, 0.8)),
            );
            let dots = [parts.e1, parts.filter, parts.modulation, parts.fx];
            for (k, c) in dots.into_iter().enumerate() {
                let x = module.left() + module.width() * (k as f32 + 0.5) / dots.len() as f32;
                p.circle_filled(Pos2::new(x, module.center().y), 4.0, c);
            }
            let ring = if on {
                Stroke::new(2.0, lit)
            } else if drag.hovered {
                Stroke::new(1.0, pal.text_dim)
            } else {
                Stroke::new(1.0, alpha(pal.shadow, 0.9))
            };
            p.rect_stroke(tile.expand(if on { 2.5 } else { 0.5 }), 9.0, ring);
        }
        let ink = if on || drag.hovered { pal.text } else { pal.text_dim };
        ui.text(
            Pos2::new(tile.center().x, tile.bottom() + 13.0),
            Align2::CENTER_CENTER,
            t.name(),
            &name.clone().color(ink),
        );
    }
    top + 60.0 - y
}

// ---------------------------------------------------------------------------
// Save preset
// ---------------------------------------------------------------------------

fn save_window(ui: &mut Ui<'_>, app: &mut App, panel: &mut Panel) {
    let (body, close) = window(ui, SAVE, "Save preset");
    if close {
        app.show_save = false;
        return;
    }
    let focus = std::mem::take(&mut panel.save_focus);
    super::widgets::caption(ui, Pos2::new(body.left(), body.top() + 14.0), "NAME");
    let name = Rect::from_min_max(
        Pos2::new(body.left() + 56.0, body.top()),
        Pos2::new(body.right(), body.top() + 28.0),
    );
    let mut enter = text_field(
        ui,
        "save-name",
        name,
        &mut app.save_name,
        "Preset name",
        focus,
    );
    super::widgets::caption(ui, Pos2::new(body.left(), body.top() + 52.0), "TAGS");
    let tags = Rect::from_min_max(
        Pos2::new(body.left() + 56.0, body.top() + 38.0),
        Pos2::new(body.right(), body.top() + 66.0),
    );
    enter |= text_field(
        ui,
        "save-tags",
        tags,
        &mut app.save_tags,
        "warm, pad, evolving",
        false,
    );
    let w = pill_width(ui, "SAVE");
    let b = pill(
        ui,
        "SAVE",
        colours().e1,
        Pos2::new(body.right() - w, body.top() + 80.0),
    );
    hint(
        ui,
        Rect::from_min_max(
            Pos2::new(body.left(), body.top() + 80.0),
            Pos2::new(b.rect.left() - 10.0, body.top() + 106.0),
        ),
        &presets::user_dir().display().to_string(),
    );
    if (b.clicked || enter) && !app.save_name.trim().is_empty() {
        app.save_preset();
        app.show_save = false;
    }
}

// ---------------------------------------------------------------------------
// Preset browser
// ---------------------------------------------------------------------------

fn browser_window(ui: &mut Ui<'_>, app: &mut App) {
    let (body, close) = window(ui, BROWSER, "Presets");
    if close {
        app.browser.open = false;
        return;
    }
    let focus = std::mem::take(&mut app.browser.focus);
    let fav_w = 112.0;
    let search = Rect::from_min_max(
        body.min,
        Pos2::new(body.right() - fav_w - 10.0, body.top() + 28.0),
    );
    let before = app.browser.query.clone();
    let enter = text_field(
        ui,
        "browser-search",
        search,
        &mut app.browser.query,
        "Search name, category or tag…",
        focus,
    );
    let mut fav_only = app.browser.fav_only;
    if ToggleChip::new(&mut fav_only, "FAVOURITES")
        .show(ui, Pos2::new(body.right() - fav_w, body.top() + 1.0))
        .changed
    {
        app.browser.fav_only = fav_only;
        app.browser.scroll = 0.0;
    }
    if app.browser.query != before {
        app.browser.scroll = 0.0;
    }
    let vis = app.browser.visible(&app.presets, &app.favourites);
    if enter && let Some(&i) = vis.first() {
        app.load_preset(i);
    }
    hint(
        ui,
        Rect::from_min_size(
            Pos2::new(body.left(), body.top() + 36.0),
            Vec2::new(body.width(), 18.0),
        ),
        &format!("{} of {} presets", vis.len(), app.presets.len()),
    );

    // the list: category headings and rows, scrolled
    let list = Rect::from_min_max(Pos2::new(body.left(), body.top() + 60.0), body.max);
    paint_surface(ui, list, 10.0, SurfaceKind::Well);
    let inner = list.shrink2(Vec2::new(10.0, 6.0));
    let (row_h, head_h) = (24.0, 24.0);
    let mut items: Vec<(Option<usize>, &str)> = Vec::new();
    let mut last = "";
    for &i in &vis {
        let p = &app.presets[i];
        if p.category != last {
            last = &p.category;
            items.push((None, &p.category));
        }
        items.push((Some(i), &p.name));
    }
    let total: f32 = items
        .iter()
        .map(|(i, _)| if i.is_some() { row_h } else { head_h })
        .sum();
    let max_scroll = (total - inner.height()).max(0.0);
    if ui.hovers(list) && ui.input().scroll != 0.0 {
        app.browser.scroll -= ui.input().scroll * 40.0;
    }
    app.browser.scroll = app.browser.scroll.clamp(0.0, max_scroll);
    let theme = ui.theme().clone();
    let pal = theme.palette.clone();
    let head = theme.typography.label().size(10.5).color(colours().e1);
    let name = theme
        .typography
        .label()
        .size(12.5)
        .weight(450.0)
        .color(pal.text);
    let tags = theme.typography.scale().size(10.0).color(pal.text_dim);
    let mut y = inner.top() - app.browser.scroll;
    let mut load = None;
    let mut toggle = None;
    for (item, text) in &items {
        let h = if item.is_some() { row_h } else { head_h };
        let r = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), h));
        y += h;
        if r.bottom() < inner.top() || r.top() > inner.bottom() {
            continue;
        }
        let visible = r.intersect(inner);
        match item {
            None => {
                ui.painter().clipped(inner, |p| {
                    p.text(
                        Pos2::new(r.left() + 2.0, r.center().y + 3.0),
                        Align2::LEFT_CENTER,
                        &text.to_uppercase(),
                        &head,
                    );
                });
            }
            Some(i) => {
                let p = &app.presets[*i];
                let star_r = Rect::from_center_size(
                    Pos2::new(r.left() + 11.0, r.center().y),
                    Vec2::splat(20.0),
                );
                let row = Rect::from_min_max(Pos2::new(star_r.right() + 4.0, r.top()), r.max);
                let drag = hit(ui, ("preset-row", *i), row.intersect(inner));
                let current = *i == app.preset && app.random_label.is_none();
                if current || drag.hovered {
                    let fill = if current {
                        alpha(colours().e1, 0.28)
                    } else {
                        alpha(pal.highlight, 0.5)
                    };
                    ui.painter().clipped(inner, |pt| {
                        pt.rect_filled(row.shrink2(Vec2::new(0.0, 1.0)), 5.0, fill)
                    });
                }
                if drag.hovered {
                    ui.set_cursor(MouseCursor::Hand);
                }
                if drag.started {
                    load = Some(*i);
                }
                let tag_text = p.tags.join(" · ");
                ui.painter().clipped(inner, |pt| {
                    let n = pt.text(
                        Pos2::new(row.left() + 8.0, row.center().y),
                        Align2::LEFT_CENTER,
                        text,
                        &name,
                    );
                    if !tag_text.is_empty() {
                        pt.text(
                            Pos2::new(n.right() + 10.0, row.center().y),
                            Align2::LEFT_CENTER,
                            &tag_text,
                            &tags,
                        );
                    }
                });
                if visible.contains(star_r.center()) && star(ui, star_r, app.favourites.contains(p))
                {
                    toggle = Some(*i);
                }
            }
        }
    }
    if vis.is_empty() {
        hint(
            ui,
            Rect::from_min_size(inner.min, Vec2::new(inner.width(), 22.0)),
            "Nothing matches. Clear the search.",
        );
    }
    // a thin scroll bar
    if max_scroll > 0.0 {
        let frac = inner.height() / total;
        let h = (inner.height() * frac).max(24.0);
        let t = app.browser.scroll / max_scroll;
        let bar = Rect::from_min_size(
            Pos2::new(list.right() - 6.0, inner.top() + t * (inner.height() - h)),
            Vec2::new(3.0, h),
        );
        ui.painter().rect_filled(bar, 1.5, alpha(pal.text_dim, 0.6));
    }
    if let Some(i) = toggle {
        app.favourites.toggle(&app.presets[i]);
        let _ = app.favourites.save_to(&Favourites::path());
    }
    if let Some(i) = load {
        app.load_preset(i);
    }
}

// ---------------------------------------------------------------------------
// Wavetable editor
// ---------------------------------------------------------------------------

fn wt_window(ui: &mut Ui<'_>, app: &mut App) {
    let Some(mut ed) = app.wt_editor.take() else {
        return;
    };
    let (body, close) = window(
        ui,
        WT,
        &format!("Wavetable editor · Engine {}", ed.engine + 1),
    );
    let accent = ed.accent();
    ed.frame = ed.frame.min(ed.draft.frames.len() - 1);
    if ed.preview_dirty {
        let step = FRAME_LEN / DISPLAY_LEN;
        ed.preview = ed
            .draft
            .frames
            .iter()
            .map(|f| (0..DISPLAY_LEN).map(|i| f[i * step]).collect())
            .collect();
        ed.preview_dirty = false;
    }

    // header: name, frame, duplicate, delete, undo
    let cy = body.top() + 14.0;
    super::widgets::caption(ui, Pos2::new(body.left(), cy), "NAME");
    let name = Rect::from_min_max(
        Pos2::new(body.left() + 50.0, cy - 14.0),
        Pos2::new(body.left() + 290.0, cy + 14.0),
    );
    text_field(ui, "wt-name", name, &mut ed.draft.name, "Table name", false);
    let mut x = name.right() + 24.0;
    let cap = super::widgets::caption(ui, Pos2::new(x, cy), "FRAME");
    x = cap.right() + 18.0;
    let n = ed.draft.frames.len();
    if IconButton::new(Icon::ChevronLeft)
        .diameter(24.0)
        .show_at(ui, Pos2::new(x, cy))
        .clicked
    {
        ed.frame = ed.frame.saturating_sub(1);
    }
    let theme = ui.theme().clone();
    let value = theme.typography.value(13.0).color(theme.palette.text);
    ui.text(
        Pos2::new(x + 46.0, cy),
        Align2::CENTER_CENTER,
        &format!("{:>3} / {}", ed.frame + 1, n),
        &value,
    );
    if IconButton::new(Icon::ChevronRight)
        .diameter(24.0)
        .show_at(ui, Pos2::new(x + 92.0, cy))
        .clicked
    {
        ed.frame = (ed.frame + 1).min(n - 1);
    }
    x += 118.0;
    let plain = Color32::from_gray(200);
    if n < MAX_FRAMES {
        let r = pill(ui, "DUPLICATE", plain, Pos2::new(x, cy - 13.0));
        if r.clicked {
            ed.checkpoint();
            ed.frame = ed.draft.duplicate(ed.frame);
        }
        ui.tooltip(r.rect, "Copy this frame and insert it after");
        x = r.rect.right() + 8.0;
    }
    if n > 1 {
        let r = pill(ui, "DELETE", plain, Pos2::new(x, cy - 13.0));
        if r.clicked {
            ed.checkpoint();
            ed.draft.remove(ed.frame);
            ed.frame = ed.frame.min(ed.draft.frames.len() - 1);
        }
        x = r.rect.right() + 8.0;
    }
    if !ed.undo.is_empty()
        && pill(ui, "UNDO", plain, Pos2::new(x, cy - 13.0)).clicked
        && let Some(d) = ed.undo.pop()
    {
        ed.draft = d;
        ed.preview_dirty = true;
    }

    // left: drawing canvas and harmonics
    let top = body.top() + 40.0;
    let canvas = Rect::from_min_size(Pos2::new(body.left(), top), Vec2::new(660.0, 290.0));
    draw_canvas(ui, &mut ed, canvas, accent);
    super::widgets::caption(
        ui,
        Pos2::new(body.left(), canvas.bottom() + 16.0),
        "HARMONICS — drag a bar to change it",
    );
    let bars = Rect::from_min_max(
        Pos2::new(body.left(), canvas.bottom() + 28.0),
        Pos2::new(canvas.right(), body.bottom() - 40.0),
    );
    harmonic_bars(ui, &mut ed, bars, accent);

    // right: the table and the tools
    let side = Rect::from_min_max(
        Pos2::new(canvas.right() + 20.0, top),
        Pos2::new(body.right(), body.bottom() - 40.0),
    );
    let view = Rect::from_min_size(side.min, Vec2::new(side.width(), 180.0));
    let n = ed.draft.frames.len();
    let mut pos = if n > 1 {
        ed.frame as f32 / (n - 1) as f32
    } else {
        0.0
    };
    if WavetableView::value(&ed.preview, &mut pos)
        .accent(accent)
        .label(&ed.draft.name)
        .show(ui, view)
        .changed
    {
        ed.frame = (pos * (n - 1) as f32).round() as usize;
    }
    side_tools(
        ui,
        &mut ed,
        Rect::from_min_max(Pos2::new(side.left(), view.bottom() + 12.0), side.max),
        accent,
    );

    // foot: status, cancel, save
    let fy = body.bottom() - 13.0;
    let save_text = format!("SAVE & USE ON ENGINE {}", ed.engine + 1);
    let w = pill_width(ui, &save_text);
    let save = pill(
        ui,
        &save_text,
        accent,
        Pos2::new(body.right() - w, fy - 13.0),
    );
    let cw = pill_width(ui, "CANCEL");
    let cancel = pill(
        ui,
        "CANCEL",
        plain,
        Pos2::new(save.rect.left() - 10.0 - cw, fy - 13.0),
    );
    hint(
        ui,
        Rect::from_min_max(
            Pos2::new(body.left(), fy - 9.0),
            Pos2::new(cancel.rect.left() - 10.0, fy + 9.0),
        ),
        &ed.status,
    );

    if close || cancel.clicked {
        return;
    }
    if save.clicked {
        let engine = ed.engine;
        match app.save_drafted_table(&ed.draft, engine) {
            Ok(()) => return,
            Err(e) => ed.status = format!("Not saved: {e}"),
        }
    }
    app.wt_editor = Some(ed);
}

/// The drawing area for the current frame, with its neighbours ghosted.
fn draw_canvas(ui: &mut Ui<'_>, ed: &mut WtEditor, rect: Rect, accent: Color32) {
    let inner = rect.shrink2(Vec2::new(10.0, 12.0));
    let to_screen = |i: usize, y: f32| {
        Pos2::new(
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
    let drag = hit(ui, "wt-canvas", rect);
    if drag.started {
        ed.checkpoint();
        ed.last = drag.origin.map(to_draft);
    }
    if drag.dragging
        && let Some(p) = drag.pos.map(to_draft)
    {
        let from = ed.last.unwrap_or(p);
        ed.draft.draw(ed.frame, from, p);
        ed.last = Some(p);
        ed.preview_dirty = true;
    }
    if drag.stopped {
        ed.last = None;
    }
    if drag.hovered {
        ui.set_cursor(MouseCursor::Crosshair);
    }
    paint_surface(ui, rect, 10.0, SurfaceKind::Screen);
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let line = |f: &[f32]| -> Vec<Pos2> {
        (0..FRAME_LEN)
            .step_by(4)
            .chain([FRAME_LEN - 1])
            .map(|i| to_screen(i, f[i]))
            .collect()
    };
    let mut p = ui.painter();
    for i in 0..=8 {
        let x = inner.left() + inner.width() * i as f32 / 8.0;
        p.line_segment(
            [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
            Stroke::new(1.0, pal.grid),
        );
    }
    for y in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
        let yy = inner.center().y - y * inner.height() * 0.5;
        p.line_segment(
            [Pos2::new(inner.left(), yy), Pos2::new(inner.right(), yy)],
            Stroke::new(if y == 0.0 { 1.5 } else { 1.0 }, pal.grid),
        );
    }
    for nb in [ed.frame.wrapping_sub(1), ed.frame + 1] {
        if let Some(f) = ed.draft.frames.get(nb) {
            p.line(&line(f), Stroke::new(1.0, alpha(accent, 0.25)));
        }
    }
    p.glow_curve(&line(&ed.draft.frames[ed.frame]), 2.0, accent, 0.5);
    ui.tooltip(
        rect,
        "Draw with the mouse. Neighbouring frames are shown faintly.",
    );
}

/// Bars for the first harmonics of the current frame; drag to change them.
fn harmonic_bars(ui: &mut Ui<'_>, ed: &mut WtEditor, rect: Rect, accent: Color32) {
    let h = ed.draft.harmonics(ed.frame, HARMONIC_VIEW);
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
    let drag = hit(ui, "wt-harmonics", rect);
    if drag.started {
        ed.checkpoint();
    }
    if drag.dragging
        && let Some(p) = drag.pos
    {
        let k = (((p.x - rect.left()) / w).floor().max(0.0) as usize).min(HARMONIC_VIEW - 1);
        let t = ((rect.bottom() - p.y) / rect.height()).clamp(0.0, 1.0);
        ed.draft.set_harmonic(ed.frame, k + 1, from_h(t));
        ed.preview_dirty = true;
    }
    if drag.hovered || drag.dragging {
        ui.set_cursor(MouseCursor::NsResize);
    }
    paint_surface(ui, rect, 8.0, SurfaceKind::Screen);
    let theme = ui.theme().clone();
    let small = theme
        .typography
        .scale()
        .size(8.5)
        .color(theme.palette.text_dim);
    let mut p = ui.painter();
    for (i, a) in h.iter().enumerate() {
        let t = to_h(*a);
        let x0 = rect.left() + i as f32 * w + 2.0;
        let bar = Rect::from_min_max(
            Pos2::new(x0, rect.bottom() - t * (rect.height() - 4.0) - 2.0),
            Pos2::new(x0 + w - 4.0, rect.bottom() - 2.0),
        );
        p.rect_filled(bar, 2.0, alpha(accent, 0.35 + 0.5 * t));
        if i % 4 == 0 {
            p.text(
                Pos2::new(x0 + 1.0, rect.top() + 3.0),
                Align2::LEFT_TOP,
                &format!("{}", i + 1),
                &small,
            );
        }
    }
}

fn side_tools(ui: &mut Ui<'_>, ed: &mut WtEditor, area: Rect, accent: Color32) {
    let theme = ui.theme().clone();
    let mut y = area.top() + 8.0;
    super::widgets::caption(ui, Pos2::new(area.left(), y), "THIS FRAME");
    y += 14.0;
    // the frame tools, wrapped
    let mut x = area.left();
    let mut tools: Vec<(String, Option<Basic>)> = Basic::ALL
        .iter()
        .map(|b| (b.name().to_string(), Some(*b)))
        .collect();
    tools.push(("SMOOTH".into(), None));
    tools.push(("NORMALISE".into(), None));
    for (text, basic) in tools {
        let w = pill_width(ui, &text);
        if x + w > area.right() {
            x = area.left();
            y += 32.0;
        }
        let r = pill(ui, &text, accent, Pos2::new(x, y));
        if r.clicked {
            ed.checkpoint();
            match (basic, text.as_str()) {
                (Some(b), _) => ed.draft.fill(ed.frame, b),
                (None, "SMOOTH") => {
                    let h = ed.draft.harmonics(ed.frame, FRAME_LEN / 2 - 1);
                    let top = h.iter().rposition(|a| *a > 1e-3).unwrap_or(1) + 1;
                    ed.draft.smooth(ed.frame, (top / 2).max(1));
                }
                _ => ed.draft.normalise(ed.frame),
            }
            ed.preview_dirty = true;
        }
        match text.as_str() {
            "SMOOTH" => ui.tooltip(
                r.rect,
                "Halve the number of harmonics: softens a drawn frame",
            ),
            "NORMALISE" => ui.tooltip(r.rect, "Remove DC offset and scale to full level"),
            _ => {}
        }
        x = r.rect.right() + 6.0;
    }
    y += 50.0;
    super::widgets::caption(ui, Pos2::new(area.left(), y), "WHOLE TABLE");
    y += 14.0;
    let mut n = ed.spread_to as f32;
    if NumberBox::value(&mut n, 2.0..=256.0)
        .speed(0.3)
        .decimals(0)
        .id(Id::new("wt-spread"))
        .show(
            ui,
            Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(64.0, 26.0)),
        )
        .changed
    {
        ed.spread_to = n as usize;
    }
    let r = pill(
        ui,
        "MORPH TO FRAMES",
        accent,
        Pos2::new(area.left() + 74.0, y),
    );
    if r.clicked {
        ed.checkpoint();
        ed.draft.spread(ed.spread_to);
        ed.frame = 0;
        ed.status = format!("{} frames", ed.draft.frames.len());
    }
    ui.tooltip(
        r.rect,
        "Crossfade between the current frames to make this many: draw a few key frames, then morph",
    );
    y += 50.0;
    super::widgets::caption(
        ui,
        Pos2::new(area.left(), y),
        "FROM AUDIO (spectral analysis)",
    );
    y += 14.0;
    let mut n = ed.audio_frames as f32;
    let fr = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(80.0, 26.0));
    if NumberBox::value(&mut n, 1.0..=256.0)
        .speed(0.3)
        .decimals(0)
        .unit("fr")
        .id(Id::new("wt-frames"))
        .show(ui, fr)
        .changed
    {
        ed.audio_frames = n as usize;
    }
    ui.tooltip(fr, "Frames to take across the recording");
    let hz = Rect::from_min_size(Pos2::new(fr.right() + 10.0, y), Vec2::new(96.0, 26.0));
    NumberBox::value(&mut ed.pitch, 0.0..=2000.0)
        .speed(0.5)
        .decimals(1)
        .unit("Hz")
        .id(Id::new("wt-pitch"))
        .show(ui, hz);
    ui.tooltip(hz, "Pitch of the recording; 0 = detect it");
    y += 36.0;
    let r = pill(ui, "ANALYSE AUDIO FILE…", accent, Pos2::new(area.left(), y));
    if r.clicked
        && let Some(path) = rfd::FileDialog::new()
            .add_filter("Audio (WAV)", &["wav", "WAV"])
            .set_title("Wavetable from audio")
            .pick_file()
    {
        ed.analyse_file(&path);
    }
    ui.tooltip(r.rect, "Pick a .wav of a pitched sound — or drop one here: each frame is one cycle rebuilt from its harmonics");
    let dim = theme
        .typography
        .scale()
        .size(10.0)
        .color(theme.palette.text_dim);
    let note = if ed.pitch > 0.0 {
        "Pitch set by hand"
    } else {
        "Pitch: detected automatically"
    };
    ui.text(
        Pos2::new(area.left(), y + 42.0),
        Align2::LEFT_CENTER,
        note,
        &dim,
    );
}
