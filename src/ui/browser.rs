//! The preset browser: search, favourites and the "random
//! sound" dice.

use super::col;
use crate::presets::{self, Favourites, Preset};
use egui::{Color32, Response, Sense, Stroke, Ui, pos2, vec2};

/// Browser state kept between frames.
#[derive(Default)]
pub struct Browser {
    /// How far the Vello list is scrolled, in pixels.
    pub scroll: f32,
    pub open: bool,
    pub query: String,
    pub fav_only: bool,
    /// Put the cursor in the search box when the window opens.
    pub focus: bool,
}

/// What the user did in the browser.
pub enum Pick {
    None,
    Load(usize),
}

fn star_points(c: egui::Pos2, r: f32) -> Vec<egui::Pos2> {
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            c + vec2(a.cos(), a.sin()) * rr
        })
        .collect()
}

/// A star that toggles a favourite.
pub fn star(ui: &mut Ui, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let c = rect.center();
    let colour = if on {
        col::ARP
    } else if r.hovered() {
        Color32::from_gray(190)
    } else {
        Color32::from_gray(110)
    };
    let pts = star_points(c, 7.0);
    if on {
        // fill as a fan of triangles (the star isn't convex)
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(c, colour);
        for p in &pts {
            mesh.colored_vertex(*p, colour);
        }
        for i in 0..10u32 {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 10);
        }
        ui.painter().add(mesh);
    }
    ui.painter()
        .add(egui::Shape::closed_line(pts, Stroke::new(1.2, colour)));
    r.on_hover_text(if on {
        "Remove from favourites"
    } else {
        "Add to favourites"
    })
}

/// A die: click for a new random sound, Shift-click to vary this one.
pub fn dice(ui: &mut Ui) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let theme = crug::theme(ui.ctx());
    let box_ = rect.shrink(4.0);
    let p = ui.painter();
    let fg = if r.hovered() {
        col::E1
    } else {
        theme.palette.text
    };
    p.rect_filled(box_, 5.0, theme.palette.well);
    p.rect_stroke(box_, 5.0, Stroke::new(1.3, fg), egui::StrokeKind::Inside);
    let c = box_.center();
    let o = box_.width() * 0.26;
    for (dx, dy) in [
        (-1.0, -1.0),
        (1.0, 1.0),
        (0.0, 0.0),
        (1.0, -1.0),
        (-1.0, 1.0),
    ] {
        p.circle_filled(pos2(c.x + dx * o, c.y + dy * o), 1.8, fg);
    }
    r.on_hover_text("Random sound (Shift-click: vary the current sound a little). Undo goes back")
}

impl Browser {
    /// The browser window. `current` is the loaded preset's index.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        list: &[Preset],
        current: usize,
        favs: &mut Favourites,
    ) -> Pick {
        let mut pick = Pick::None;
        let mut open = self.open;
        let mut fav_changed = false;
        egui::Window::new("Presets")
            .open(&mut open)
            .default_size(vec2(460.0, 560.0))
            .default_pos(pos2(470.0, 70.0))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .hint_text("Search name, category or tag…")
                            .desired_width(300.0),
                    );
                    if std::mem::take(&mut self.focus) {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if !self.query.is_empty()
                        && ui
                            .small_button("clear")
                            .on_hover_text("Clear the search")
                            .clicked()
                    {
                        self.query.clear();
                    }
                    ui.toggle_value(&mut self.fav_only, "Favourites only")
                        .on_hover_text("Show only your favourites");
                    if enter {
                        if let Some(i) = self.visible(list, favs).first() {
                            pick = Pick::Load(*i);
                        }
                    }
                });
                ui.separator();
                let vis = self.visible(list, favs);
                ui.label(
                    egui::RichText::new(format!("{} of {} presets", vis.len(), list.len()))
                        .small()
                        .weak(),
                );
                egui::ScrollArea::vertical()
                    .max_height(ui.available_height())
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut last_cat = "";
                        for &i in &vis {
                            let p = &list[i];
                            if p.category != last_cat {
                                last_cat = &p.category;
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(p.category.to_uppercase())
                                        .color(col::E1)
                                        .small(),
                                );
                            }
                            ui.horizontal(|ui| {
                                if star(ui, favs.contains(p)).clicked() {
                                    favs.toggle(p);
                                    fav_changed = true;
                                }
                                if ui.selectable_label(i == current, &p.name).clicked() {
                                    pick = Pick::Load(i);
                                }
                                if !p.tags.is_empty() {
                                    ui.label(
                                        egui::RichText::new(p.tags.join(" · ")).small().weak(),
                                    );
                                }
                            });
                        }
                        if vis.is_empty() {
                            ui.label(
                                egui::RichText::new("Nothing matches. Clear the search.").weak(),
                            );
                        }
                    });
            });
        self.open = open;
        if fav_changed {
            let _ = favs.save_to(&Favourites::path());
        }
        pick
    }

    /// Indices of the presets that pass the search and favourites
    /// filters, grouped by category in the list's own order.
    pub fn visible(&self, list: &[Preset], favs: &Favourites) -> Vec<usize> {
        let mut cats: Vec<&str> = vec![];
        for p in list {
            if !cats.contains(&p.category.as_str()) {
                cats.push(&p.category);
            }
        }
        cats.iter()
            .flat_map(|c| {
                list.iter()
                    .enumerate()
                    .filter(move |(_, p)| p.category == *c)
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            })
            .filter(|&i| {
                let p = &list[i];
                presets::matches(p, &self.query, &[]) && (!self.fav_only || favs.contains(p))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_combine() {
        let list = presets::factory();
        let mut favs = Favourites::default();
        let mut b = Browser::default();
        assert_eq!(b.visible(&list, &favs).len(), list.len());
        b.query = "fm".into();
        let fm = b.visible(&list, &favs);
        assert!(fm.len() >= 2 && fm.iter().all(|&i| presets::matches(&list[i], "fm", &[])));
        favs.toggle(&list[fm[0]]);
        b.fav_only = true;
        assert_eq!(b.visible(&list, &favs), vec![fm[0]]);
        b.fav_only = false;
        b.query.clear();
        let all = b.visible(&list, &favs);
        // grouped by category
        let cats: Vec<&str> = all.iter().map(|&i| list[i].category.as_str()).collect();
        let mut seen = vec![];
        for c in cats {
            if seen.last() != Some(&c) {
                assert!(!seen.contains(&c), "{c} split");
                seen.push(c);
            }
        }
    }
}
