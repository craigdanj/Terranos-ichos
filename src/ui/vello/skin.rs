//! Terranos's own touches on the skeuomorphic skin: a knob's value ring is
//! a faint track in its colour all the way round, lit through the value,
//! and the keyboard has no felt strip. Everything else is the skin as it is.

use ichos::vello::paint::{alpha, arc, mix, shade};
use ichos::vello::skin::*;
use ichos::vello::{Color32, Painter, Palette, Rect, Stroke};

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
        let ring = r + (r * 0.16).clamp(4.0, 9.0);
        let w = (r * 0.08).clamp(2.0, 3.5);
        // The track, faintly in the knob's colour.
        arc(
            p,
            c,
            ring,
            k.angle(0.0),
            k.angle(1.0),
            Stroke::new(w + 1.0, mix(shade(pal.well, 0.25), accent, 0.3)),
        );
        let (a0, a1) = (k.angle(k.origin), k.angle(k.value));
        let (a0, a1) = if a0 <= a1 { (a0, a1) } else { (a1, a0) };
        if a1 - a0 > 1e-3 {
            arc(p, c, ring, a0, a1, Stroke::new(w + 6.0, alpha(accent, 0.1)));
            arc(p, c, ring, a0, a1, Stroke::new(w + 2.5, alpha(accent, 0.2)));
            arc(p, c, ring, a0, a1, Stroke::new(w, accent));
        }
        // The cap, pointer and any rings, without the skin's own arc.
        self.0.knob(p, &KnobLook { arc: false, ..*k }, pal);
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
