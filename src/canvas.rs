//! A painter that draws in "design" coordinates and scales on the way out.
//!
//! Every card is laid out at its design size. Each tile has its own size, so the
//! cards are drawn through this canvas, which maps design coordinates to the
//! screen and lays text out at the scaled font size. Text stays sharp at any
//! size, unlike scaling the finished shapes.

use std::sync::Arc;

use eframe::egui::{
    emath::TSTransform, epaint::RectShape, Align2, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Shape,
    Stroke, StrokeKind, TextureId,
};

#[derive(Clone)]
pub struct Canvas {
    inner: Painter,
    t: TSTransform,
}

impl Canvas {
    /// Draws design coordinates (0,0)… scaled by `scale` and placed at `origin` on screen.
    pub fn new(inner: Painter, origin: Pos2, scale: f32) -> Self {
        Self { inner, t: TSTransform::new(origin.to_vec2(), scale) }
    }

    fn pt(&self, p: Pos2) -> Pos2 {
        self.t * p
    }

    fn rect(&self, r: Rect) -> Rect {
        self.t.mul_rect(r)
    }

    /// Design rect → screen rect.
    pub fn screen_rect(&self, r: Rect) -> Rect {
        self.t.mul_rect(r)
    }

    fn stroke(&self, s: Stroke) -> Stroke {
        Stroke::new(s.width * self.t.scaling, s.color)
    }

    fn radius(&self, r: impl Into<CornerRadius>) -> CornerRadius {
        let r = r.into();
        let k = |v: u8| (v as f32 * self.t.scaling).round().clamp(0.0, 255.0) as u8;
        CornerRadius { nw: k(r.nw), ne: k(r.ne), sw: k(r.sw), se: k(r.se) }
    }

    /// Screen position → design coordinates.
    pub fn to_design(&self, p: Pos2) -> Pos2 {
        self.t.inverse() * p
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.inner.set_opacity(opacity);
    }

    pub fn with_clip_rect(&self, r: Rect) -> Self {
        let clip = self.rect(r).intersect(self.inner.clip_rect());
        Self { inner: self.inner.with_clip_rect(clip), t: self.t }
    }

    pub fn rect_filled(&self, r: Rect, radius: impl Into<CornerRadius>, color: Color32) {
        self.inner.rect_filled(self.rect(r), self.radius(radius), color);
    }

    pub fn rect_stroke(&self, r: Rect, radius: impl Into<CornerRadius>, stroke: impl Into<Stroke>, kind: StrokeKind) {
        self.inner.rect_stroke(self.rect(r), self.radius(radius), self.stroke(stroke.into()), kind);
    }

    pub fn line_segment(&self, pts: [Pos2; 2], stroke: impl Into<Stroke>) {
        self.inner.line_segment([self.pt(pts[0]), self.pt(pts[1])], self.stroke(stroke.into()));
    }

    pub fn circle_filled(&self, c: Pos2, radius: f32, color: Color32) {
        self.inner.circle_filled(self.pt(c), radius * self.t.scaling, color);
    }

    pub fn circle_stroke(&self, c: Pos2, radius: f32, stroke: impl Into<Stroke>) {
        self.inner.circle_stroke(self.pt(c), radius * self.t.scaling, self.stroke(stroke.into()));
    }

    /// Text at the scaled font size; returns its rect in design coordinates.
    pub fn text(&self, pos: Pos2, anchor: Align2, text: impl ToString, font: FontId, color: Color32) -> Rect {
        let font = FontId::new(font.size * self.t.scaling, font.family);
        let r = self.inner.text(self.pt(pos), anchor, text, font, color);
        self.t.inverse().mul_rect(r)
    }

    pub fn scale(&self) -> f32 {
        self.t.scaling
    }

    /// Lays out (wrapped) text at the scaled size. Galley coordinates are screen
    /// points; divide by `scale()` for design units.
    pub fn layout(&self, text: String, font: FontId, color: Color32, wrap_width: f32) -> Arc<Galley> {
        let font = FontId::new(font.size * self.t.scaling, font.family);
        self.inner.layout(text, font, color, wrap_width * self.t.scaling)
    }

    /// Draws a galley from `layout` with its top-left at `pos` (design coordinates).
    pub fn galley(&self, pos: Pos2, galley: Arc<Galley>, color: Color32) {
        self.inner.galley(self.pt(pos), galley, color);
    }

    /// A texture filling `r` (uv picks the part of the texture), with rounded corners.
    pub fn image(&self, tex: TextureId, r: Rect, uv: Rect, radius: impl Into<CornerRadius>) {
        let shape = RectShape::filled(self.rect(r), self.radius(radius), Color32::WHITE).with_texture(tex, uv);
        self.inner.add(shape);
    }

    /// Paths and meshes (no text) in design coordinates.
    pub fn add(&self, shape: impl Into<Shape>) {
        let mut shape = shape.into();
        shape.transform(self.t);
        self.inner.add(shape);
    }
}
