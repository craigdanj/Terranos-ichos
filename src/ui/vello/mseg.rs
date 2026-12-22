//! Point-and-curve editor for an MSEG shape.
//!
//! * click empty space — add a point (and drag it)
//! * drag a point — move it (end points only move up and down)
//! * drag a small diamond between two points — bend that segment
//! * double-click or right-click a point — delete it (a diamond: straighten)
//! * hold Shift while dragging — snap to a 1/16 grid

use super::Panel;
use crate::mseg::Shape;
use crate::params::MsegParams;
use ichos::vello::paint::alpha;
use ichos::vello::skin::SurfaceKind;
use ichos::vello::{Color32, Id, MouseCursor, Pos2, Rect, Stroke, Ui, Vec2, paint_surface};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Grab {
    #[default]
    None,
    Point(usize),
    Curve(usize),
}

/// Maps shape space (x 0..1, y 0..1) to the inner rect and back.
struct Space(Rect);

impl Space {
    fn to_screen(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(
            self.0.left() + x * self.0.width(),
            self.0.bottom() - y * self.0.height(),
        )
    }
    fn to_shape(&self, p: Pos2) -> (f32, f32) {
        (
            ((p.x - self.0.left()) / self.0.width()).clamp(0.0, 1.0),
            ((self.0.bottom() - p.y) / self.0.height()).clamp(0.0, 1.0),
        )
    }
}

fn segment(s: &Shape, i: usize, f: f32) -> f32 {
    s.y[i] + (s.y[i + 1] - s.y[i]) * crate::mseg::bend(f, s.c[i])
}

fn handle(s: &Shape, i: usize) -> (f32, f32) {
    ((s.x[i] + s.x[i + 1]) * 0.5, segment(s, i, 0.5))
}

fn snap(v: f32, on: bool) -> f32 {
    if on { (v * 16.0).round() / 16.0 } else { v }
}

/// Shows the editor for `m` in `rect`. `playhead` (0..1) draws the live
/// position.
pub(crate) fn mseg_editor(
    ui: &mut Ui<'_>,
    panel: &mut Panel,
    m: &MsegParams,
    rect: Rect,
    accent: Color32,
    playhead: Option<f32>,
    id: &str,
) {
    let id = Id::new(("mseg", id));
    let sp = Space(rect.shrink2(Vec2::new(10.0, 10.0)));
    let mut s = Shape::from_params(m);
    let before = s;
    let shift = ui.input().shift;

    // what is under the pointer
    let pick = |s: &Shape, p: Pos2| -> Grab {
        let mut best: Option<(f32, usize)> = None;
        for i in 0..s.n {
            let d = sp.to_screen(s.x[i], s.y[i]).distance(p);
            if d < 9.0 && best.is_none_or(|b| d < b.0) {
                best = Some((d, i));
            }
        }
        if let Some((_, i)) = best {
            return Grab::Point(i);
        }
        for i in 0..s.n - 1 {
            let (hx, hy) = handle(s, i);
            if sp.to_screen(hx, hy).distance(p) < 8.0 && s.x[i + 1] - s.x[i] > 0.02 {
                return Grab::Curve(i);
            }
        }
        Grab::None
    };
    let drag = ui.drag_area(id, |p| rect.contains(p));
    let hovered = drag
        .pos
        .filter(|_| drag.hovered || drag.dragging)
        .map_or(Grab::None, |p| pick(&s, p));

    if drag.started
        && let Some(p) = drag.origin
    {
        let under = pick(&s, p);
        let grab = if drag.double_clicked {
            match under {
                Grab::Point(i) => s.remove(i),
                Grab::Curve(i) => s.c[i] = 0.0,
                Grab::None => {}
            }
            Grab::None
        } else if under == Grab::None {
            let (x, y) = sp.to_shape(p);
            s.insert(snap(x, shift), snap(y, shift))
                .map_or(Grab::None, Grab::Point)
        } else {
            under
        };
        *ui.state::<Grab>(id) = grab;
    }
    let grab = if drag.dragging {
        *ui.state::<Grab>(id)
    } else {
        Grab::None
    };
    if drag.dragging
        && !drag.started
        && let Some(p) = drag.pos
    {
        match grab {
            Grab::Point(i) => {
                let (x, y) = sp.to_shape(p);
                s.move_point(i, snap(x, shift), snap(y, shift));
            }
            Grab::Curve(i) => {
                // drag up bends toward the upper side of the segment
                let dy = -drag.delta.y / sp.0.height() * 2.5;
                let dir = if s.y[i + 1] >= s.y[i] { -1.0 } else { 1.0 };
                s.c[i] = (s.c[i] + dy * dir).clamp(-1.0, 1.0);
            }
            Grab::None => {}
        }
    }
    // a right-click deletes a point or straightens a segment
    if let Some(p) = ui.input().secondary_pressed.filter(|p| rect.contains(*p)) {
        match pick(&s, p) {
            Grab::Point(i) => s.remove(i),
            Grab::Curve(i) => s.c[i] = 0.0,
            Grab::None => {}
        }
    }
    if s != before {
        s.store(m);
    }
    if hovered != Grab::None || grab != Grab::None {
        ui.set_cursor(if drag.dragging {
            MouseCursor::HandGrabbing
        } else {
            MouseCursor::Hand
        });
    }

    // --- paint
    paint_surface(ui, rect, 10.0, SurfaceKind::Screen);
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let r = sp.0;
    let n = (r.width() as usize).clamp(64, 600);
    let pts: Vec<Pos2> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            sp.to_screen(t, s.eval(t))
        })
        .collect();
    let mut p = ui.painter();
    for i in 0..=8 {
        let x = r.left() + r.width() * i as f32 / 8.0;
        let c = if i % 2 == 0 {
            pal.grid
        } else {
            alpha(pal.grid, 0.5)
        };
        p.line_segment(
            [Pos2::new(x, r.top()), Pos2::new(x, r.bottom())],
            Stroke::new(1.0, c),
        );
    }
    for i in 0..=4 {
        let y = r.top() + r.height() * i as f32 / 4.0;
        p.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
            Stroke::new(1.0, alpha(pal.grid, 0.6)),
        );
    }
    p.fill_under(&pts, r.bottom(), alpha(accent, 0.16), alpha(accent, 0.02));
    p.glow_curve(&pts, 2.0, accent, 0.5);
    // curve handles
    for i in 0..s.n - 1 {
        if s.x[i + 1] - s.x[i] <= 0.02 {
            continue;
        }
        let (hx, hy) = handle(&s, i);
        let c = sp.to_screen(hx, hy);
        let hot = hovered == Grab::Curve(i) || grab == Grab::Curve(i);
        let d = if hot { 5.0 } else { 3.5 };
        let diamond = [
            c + Vec2::new(0.0, -d),
            c + Vec2::new(d, 0.0),
            c + Vec2::new(0.0, d),
            c + Vec2::new(-d, 0.0),
        ];
        p.polygon(&diamond, if hot { accent } else { pal.screen });
        p.closed_line(&diamond, Stroke::new(1.0, alpha(accent, 0.8)));
    }
    // points
    for i in 0..s.n {
        let c = sp.to_screen(s.x[i], s.y[i]);
        let hot = hovered == Grab::Point(i) || grab == Grab::Point(i);
        let rad = if hot { 6.0 } else { 4.5 };
        p.circle_filled(c, rad, if hot { Color32::WHITE } else { accent });
        p.circle_stroke(c, rad, Stroke::new(1.0, Color32::from_black_alpha(160)));
    }
    if let Some(ph) = playhead {
        let x = r.left() + ph.clamp(0.0, 1.0) * r.width();
        p.line_segment(
            [Pos2::new(x, r.top()), Pos2::new(x, r.bottom())],
            Stroke::new(1.0, alpha(Color32::WHITE, 0.55)),
        );
        p.circle_filled(sp.to_screen(ph, s.eval(ph)), 3.5, Color32::WHITE);
    }
    panel.tip(
        ui,
        rect,
        "Click: add point · drag: move · drag ◆: bend · double/right-click: delete · Shift: snap",
    );
}
