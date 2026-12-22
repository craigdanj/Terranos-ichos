//! Terranos's own touches on the skeuomorphic skin: knobs with a spun-metal
//! cap on a knurled skirt, inside a grey track lit through the value, and a
//! keyboard with no felt strip. Everything else is the skin as it is.

use ichos::vello::paint::{alpha, arc, mix};
use ichos::vello::skin::basic;
use ichos::vello::skin::*;
use ichos::vello::{Color32, Painter, Palette, Rect, Stroke, Vec2};

/// The skeuomorphic skin with Terranos's knob rings and keybed.
#[derive(Clone, Debug, Default)]
pub struct TerranosSkin(pub SkeuoSkin);

impl Skin for TerranosSkin {
    fn name(&self) -> &'static str {
        "terranos"
    }

    fn knob(&self, p: &mut Painter<'_>, k: &KnobLook, pal: &Palette) {
        if !k.arc {
            return self.0.knob(p, k, pal);
        }
        let (c, r) = (k.center, k.radius);
        let accent = if k.state.enabled {
            k.accent
        } else {
            mix(k.accent, pal.text_dim, 0.7)
        };
        let lit = mix(accent, Color32::WHITE, 0.35);

        // The ring: a grey track all the way round, lit through the value
        // with a bright tick at its end, and a lit mark at a centred
        // knob's origin.
        let ring = r + (r * 0.17).clamp(4.0, 9.0);
        let w = (r * 0.09).clamp(2.2, 3.6);
        let track = alpha(pal.text_dim, 0.3);
        arc(
            p,
            c,
            ring,
            k.angle(0.0),
            k.angle(1.0),
            Stroke::new(w, track),
        );
        let (a0, a1) = (k.angle(k.origin), k.angle(k.value));
        let (lo, hi) = if a0 <= a1 { (a0, a1) } else { (a1, a0) };
        if hi - lo > 1e-3 {
            arc(
                p,
                c,
                ring,
                lo,
                hi,
                Stroke::new(w + 7.0, alpha(accent, 0.08)),
            );
            arc(
                p,
                c,
                ring,
                lo,
                hi,
                Stroke::new(w + 3.0, alpha(accent, 0.22)),
            );
            arc(p, c, ring, lo, hi, Stroke::new(w, accent));
        }
        let tick = |p: &mut Painter<'_>, a: f32, colour: Color32| {
            let d = Vec2::angled(a);
            p.line_round(
                [c + d * (ring - w * 1.3), c + d * (ring + w * 1.3)],
                Stroke::new(2.0, colour),
            );
        };
        if k.origin > 0.0 && k.origin < 1.0 {
            tick(p, a0, alpha(accent, 0.85));
        }
        if hi - lo > 1e-3 {
            tick(p, a1, lit);
        }
        basic::knob_ring(p, &KnobLook { arc: false, ..*k }, pal, 1.0);
        basic::knob_mod(p, k, pal, 1.0);

        // The skirt: a dark grip ring with fine notches, casting a shadow.
        p.soft_circle(
            c + Vec2::new(0.0, r * 0.12),
            r * 1.02,
            Color32::from_black_alpha(150),
            r * 0.25,
        );
        p.disc_gradient(c, r, Color32::from_gray(52), Color32::from_gray(18));
        let notches = ((r * 1.6) as usize).clamp(24, 60);
        for i in 0..notches {
            let d = Vec2::angled(i as f32 / notches as f32 * std::f32::consts::TAU);
            let shade = if i % 2 == 0 {
                alpha(Color32::WHITE, 0.07)
            } else {
                Color32::from_black_alpha(90)
            };
            p.line_segment(
                [c + d * (r * 0.84), c + d * (r * 0.98)],
                Stroke::new(1.0, shade),
            );
        }
        p.circle_stroke(c, r - 0.5, Stroke::new(1.0, Color32::from_black_alpha(160)));

        // The cap: spun metal, light from the top left, with a thin rim.
        let cap = r * 0.8;
        let lift = if k.state.hovered || k.state.active {
            10
        } else {
            0
        };
        p.disc_gradient(
            c,
            cap,
            Color32::from_gray(96 + lift),
            Color32::from_gray(34 + lift),
        );
        // The spun sheen: wedges bright on one diagonal, dark across it.
        let n = 48;
        let tau = std::f32::consts::TAU;
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32 * tau, (i + 1) as f32 / n as f32 * tau);
            let m = ((t0 + t1) * 0.5 + std::f32::consts::FRAC_PI_4) * 2.0;
            let b = m.cos();
            let colour = if b > 0.0 {
                alpha(Color32::WHITE, 0.13 * b * b)
            } else {
                Color32::from_black_alpha((70.0 * b * b) as u8)
            };
            p.polygon(
                &[c, c + Vec2::angled(t0) * cap, c + Vec2::angled(t1) * cap],
                colour,
            );
        }
        for f in [0.32, 0.55, 0.78] {
            p.circle_stroke(c, cap * f, Stroke::new(1.0, alpha(Color32::WHITE, 0.018)));
        }
        p.circle_stroke(c, cap - 0.5, Stroke::new(1.0, alpha(Color32::WHITE, 0.28)));
        p.circle_stroke(
            c,
            cap + 0.8,
            Stroke::new(1.2, Color32::from_black_alpha(140)),
        );

        // The pointer, glowing, from near the centre to the rim.
        let d = Vec2::angled(k.angle(k.value));
        let pw = (r * 0.085).clamp(2.0, 3.4);
        let (pa, pb) = (c + d * (cap * 0.2), c + d * (cap * 0.94));
        p.line_round([pa, pb], Stroke::new(pw + 5.0, alpha(accent, 0.18)));
        p.line_round([pa, pb], Stroke::new(pw, lit));
    }

    fn keybed(&self, p: &mut Painter<'_>, strip: Rect, pal: &Palette) {
        p.rect_filled(strip, 0.0, mix(pal.well, Color32::BLACK, 0.3));
    }

    // Everything else is the skeuomorphic skin's.
    fn surface(&self, p: &mut Painter<'_>, s: &SurfaceLook, pal: &Palette) {
        self.0.surface(p, s, pal)
    }
    fn fader(&self, p: &mut Painter<'_>, f: &FaderLook, pal: &Palette) {
        self.0.fader(p, f, pal)
    }
    fn button(&self, p: &mut Painter<'_>, b: &ButtonLook, pal: &Palette) -> Color32 {
        self.0.button(p, b, pal)
    }
    fn display(&self, p: &mut Painter<'_>, d: &DisplayLook, pal: &Palette) {
        self.0.display(p, d, pal)
    }
    fn meter(&self, p: &mut Painter<'_>, m: &MeterLook, pal: &Palette) {
        self.0.meter(p, m, pal)
    }
    fn chassis_inset(&self) -> f32 {
        self.0.chassis_inset()
    }
    fn module_frame(&self, p: &mut Painter<'_>, rect: Rect, radius: f32, pal: &Palette) {
        self.0.module_frame(p, rect, radius, pal)
    }
    fn module_header(&self, p: &mut Painter<'_>, band: Rect, pal: &Palette) {
        self.0.module_header(p, band, pal)
    }
    fn centred_titles(&self) -> bool {
        self.0.centred_titles()
    }
    fn glow(&self) -> f32 {
        self.0.glow()
    }
    fn handle(&self, p: &mut Painter<'_>, h: &HandleLook, pal: &Palette) {
        self.0.handle(p, h, pal)
    }
    fn pad(&self, p: &mut Painter<'_>, d: &PadLook, pal: &Palette) {
        self.0.pad(p, d, pal)
    }
    fn key(&self, p: &mut Painter<'_>, k: &KeyLook, pal: &Palette) {
        self.0.key(p, k, pal)
    }
    fn list_bar(&self, p: &mut Painter<'_>, b: &ListBarLook, pal: &Palette) {
        self.0.list_bar(p, b, pal)
    }
    fn segmented(&self, p: &mut Painter<'_>, s: &SegmentedLook, pal: &Palette) {
        self.0.segmented(p, s, pal)
    }
    fn rail(&self, p: &mut Painter<'_>, r: &RailLook<'_>, pal: &Palette) {
        self.0.rail(p, r, pal)
    }
    fn switch(&self, p: &mut Painter<'_>, s: &SwitchLook, pal: &Palette) {
        self.0.switch(p, s, pal)
    }
    fn vu_meter(&self, p: &mut Painter<'_>, v: &VuLook<'_>, pal: &Palette) {
        self.0.vu_meter(p, v, pal)
    }
    fn led(&self, p: &mut Painter<'_>, l: &LedLook, pal: &Palette) {
        self.0.led(p, l, pal)
    }
    fn label_color(&self, on: bool, hovered: bool, accent: Color32, pal: &Palette) -> Color32 {
        self.0.label_color(on, hovered, accent, pal)
    }
    fn tinted_label_color(
        &self,
        on: bool,
        hovered: bool,
        accent: Color32,
        pal: &Palette,
    ) -> Color32 {
        self.0.tinted_label_color(on, hovered, accent, pal)
    }
    fn focus_ring(&self, p: &mut Painter<'_>, rect: Rect, radius: f32, pal: &Palette) {
        self.0.focus_ring(p, rect, radius, pal)
    }
}
