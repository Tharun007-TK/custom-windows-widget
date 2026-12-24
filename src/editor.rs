//! Hand-drawn pixel art: a small paint editor in the Customize window.

use std::path::PathBuf;

use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke};

use crate::pixelart::Art;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Eraser,
    Fill,
    Picker,
}

/// A 16-colour palette that suits pixel art, plus white and black.
const PALETTE: [Color32; 18] = [
    Color32::from_rgb(0, 0, 0),
    Color32::from_rgb(255, 255, 255),
    Color32::from_rgb(99, 99, 102),
    Color32::from_rgb(174, 174, 178),
    Color32::from_rgb(255, 69, 58),
    Color32::from_rgb(255, 159, 10),
    Color32::from_rgb(255, 214, 10),
    Color32::from_rgb(48, 209, 88),
    Color32::from_rgb(0, 140, 60),
    Color32::from_rgb(100, 210, 255),
    Color32::from_rgb(10, 132, 255),
    Color32::from_rgb(40, 50, 160),
    Color32::from_rgb(191, 90, 242),
    Color32::from_rgb(255, 55, 140),
    Color32::from_rgb(255, 200, 170),
    Color32::from_rgb(162, 110, 70),
    Color32::from_rgb(90, 55, 30),
    Color32::from_rgb(255, 120, 120),
];

pub struct Drawing {
    pub name: String,
    /// Existing file being edited (saved back over it).
    pub path: Option<PathBuf>,
    w: usize,
    h: usize,
    cells: Vec<Option<Color32>>,
    color: Color32,
    tool: Tool,
    mirror: bool,
    undo: Vec<Vec<Option<Color32>>>,
    /// Size fields being edited before "Resize" is pressed.
    new_w: usize,
    new_h: usize,
}

pub enum Outcome {
    None,
    Save,
    Cancel,
}

impl Drawing {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            name: "My drawing".into(),
            path: None,
            w,
            h,
            cells: vec![None; w * h],
            color: PALETTE[4],
            tool: Tool::Pen,
            mirror: false,
            undo: Vec::new(),
            new_w: w,
            new_h: h,
        }
    }

    pub fn from_art(art: &Art, path: PathBuf) -> Self {
        let mut d = Self::new(art.w.clamp(4, 48), art.h.clamp(4, 48));
        for &(x, y, c) in &art.pixels {
            let (x, y) = (x as usize, y as usize);
            if x < d.w && y < d.h {
                d.cells[y * d.w + x] = Some(c);
            }
        }
        d.name = art.name.clone();
        d.path = Some(path);
        d
    }

    /// The drawing as pixel art, trimmed to the drawn area.
    pub fn to_art(&self) -> Option<Art> {
        let filled = |x: usize, y: usize| self.cells[y * self.w + x].is_some();
        let xs: Vec<usize> = (0..self.w).filter(|&x| (0..self.h).any(|y| filled(x, y))).collect();
        let ys: Vec<usize> = (0..self.h).filter(|&y| (0..self.w).any(|x| filled(x, y))).collect();
        let (x0, x1, y0, y1) = (*xs.first()?, *xs.last()?, *ys.first()?, *ys.last()?);
        let mut pixels = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(c) = self.cells[y * self.w + x] {
                    pixels.push(((x - x0) as u16, (y - y0) as u16, c));
                }
            }
        }
        Some(Art { name: self.name.clone(), w: x1 - x0 + 1, h: y1 - y0 + 1, pixels })
    }

    fn snapshot(&mut self) {
        self.undo.push(self.cells.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
    }

    fn set(&mut self, x: usize, y: usize, c: Option<Color32>) {
        self.cells[y * self.w + x] = c;
        if self.mirror {
            let mx = self.w - 1 - x;
            self.cells[y * self.w + mx] = c;
        }
    }

    fn fill(&mut self, x: usize, y: usize, c: Option<Color32>) {
        let target = self.cells[y * self.w + x];
        if target == c {
            return;
        }
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            if self.cells[y * self.w + x] != target {
                continue;
            }
            self.cells[y * self.w + x] = c;
            if x > 0 {
                stack.push((x - 1, y));
            }
            if x + 1 < self.w {
                stack.push((x + 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
            if y + 1 < self.h {
                stack.push((x, y + 1));
            }
        }
    }

    /// Changes the grid size, keeping the drawing in the top-left corner.
    fn resize(&mut self, w: usize, h: usize) {
        self.snapshot();
        let mut cells = vec![None; w * h];
        for y in 0..self.h.min(h) {
            for x in 0..self.w.min(w) {
                cells[y * w + x] = self.cells[y * self.w + x];
            }
        }
        (self.w, self.h, self.cells) = (w, h, cells);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Outcome {
        let mut out = Outcome::None;
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(200.0));
        });
        ui.add_space(4.0);

        // Tools.
        ui.horizontal_wrapped(|ui| {
            for (t, label, tip) in [
                (Tool::Pen, "Pen", "Draw (right-click erases)"),
                (Tool::Eraser, "Eraser", "Erase"),
                (Tool::Fill, "Fill", "Fill an area"),
                (Tool::Picker, "Pick colour", "Take a colour from the drawing"),
            ] {
                ui.selectable_value(&mut self.tool, t, label).on_hover_text(tip);
            }
            ui.separator();
            ui.checkbox(&mut self.mirror, "Mirror").on_hover_text("Draw both halves at once (left-right symmetry)");
            ui.separator();
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo")).clicked() {
                if let Some(prev) = self.undo.pop() {
                    self.cells = prev;
                }
            }
            if ui.button("Clear").clicked() {
                self.snapshot();
                self.cells.iter_mut().for_each(|c| *c = None);
            }
        });

        // Colours.
        ui.horizontal_wrapped(|ui| {
            for c in PALETTE {
                let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                ui.painter().rect_filled(rect.shrink(1.0), 5.0, c);
                if self.color == c {
                    ui.painter().rect_stroke(rect, 6.0, Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Outside);
                }
                if resp.clicked() {
                    self.color = c;
                    if matches!(self.tool, Tool::Eraser | Tool::Picker) {
                        self.tool = Tool::Pen;
                    }
                }
            }
            ui.color_edit_button_srgba(&mut self.color).on_hover_text("Any colour");
        });

        // Grid size.
        ui.horizontal(|ui| {
            ui.label("Grid");
            ui.add(egui::DragValue::new(&mut self.new_w).range(4..=48).suffix(" wide"));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut self.new_h).range(4..=48).suffix(" tall"));
            let changed = self.new_w != self.w || self.new_h != self.h;
            if ui.add_enabled(changed, egui::Button::new("Resize grid")).clicked() {
                self.resize(self.new_w, self.new_h);
            }
            for (label, w, h) in [("16×16", 16, 16), ("32×16", 32, 16), ("24×32", 24, 32)] {
                if ui.small_button(label).clicked() {
                    (self.new_w, self.new_h) = (w, h);
                    self.resize(w, h);
                }
            }
        });
        ui.add_space(6.0);

        // The canvas.
        let max = vec2(ui.available_width().min(520.0), 320.0);
        let cell = (max.x / self.w as f32).min(max.y / self.h as f32).floor().max(4.0);
        let size = vec2(cell * self.w as f32, cell * self.h as f32);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(rect);
        // Checkerboard = transparent.
        for y in 0..self.h {
            for x in 0..self.w {
                let r = Rect::from_min_size(rect.min + vec2(x as f32 * cell, y as f32 * cell), vec2(cell, cell));
                let base = if (x + y) % 2 == 0 { Color32::from_gray(52) } else { Color32::from_gray(44) };
                p.rect_filled(r, 0.0, self.cells[y * self.w + x].unwrap_or(base));
            }
        }
        let grid = Stroke::new(1.0_f32, Color32::from_black_alpha(60));
        for x in 0..=self.w {
            let gx = rect.left() + x as f32 * cell;
            p.line_segment([pos2(gx, rect.top()), pos2(gx, rect.bottom())], grid);
        }
        for y in 0..=self.h {
            let gy = rect.top() + y as f32 * cell;
            p.line_segment([pos2(rect.left(), gy), pos2(rect.right(), gy)], grid);
        }
        if self.mirror {
            let mx = rect.center().x;
            p.line_segment([pos2(mx, rect.top()), pos2(mx, rect.bottom())], Stroke::new(1.5_f32, Color32::from_rgb(10, 132, 255)));
        }

        let at = resp.interact_pointer_pos().or_else(|| resp.hover_pos()).and_then(|pt| {
            let (x, y) = (((pt.x - rect.left()) / cell).floor(), ((pt.y - rect.top()) / cell).floor());
            (x >= 0.0 && y >= 0.0 && (x as usize) < self.w && (y as usize) < self.h).then_some((x as usize, y as usize))
        });
        if let Some((x, y)) = at {
            let r = Rect::from_min_size(rect.min + vec2(x as f32 * cell, y as f32 * cell), vec2(cell, cell));
            p.rect_stroke(r, 0.0, Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
        }
        let secondary = ui.input(|i| i.pointer.secondary_down());
        if resp.drag_started() || resp.clicked() || resp.secondary_clicked() {
            self.snapshot();
        }
        let painting = resp.dragged() || resp.clicked() || resp.secondary_clicked() || (resp.is_pointer_button_down_on() && secondary);
        if let (true, Some((x, y))) = (painting, at) {
            let erase = secondary || resp.secondary_clicked();
            match (self.tool, erase) {
                (_, true) | (Tool::Eraser, _) => self.set(x, y, None),
                (Tool::Pen, _) => self.set(x, y, Some(self.color)),
                (Tool::Fill, _) => {
                    if resp.clicked() || resp.drag_started() {
                        self.fill(x, y, Some(self.color));
                    }
                }
                (Tool::Picker, _) => {
                    if let Some(c) = self.cells[y * self.w + x] {
                        self.color = c;
                        self.tool = Tool::Pen;
                    }
                }
            }
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let can_save = self.cells.iter().any(|c| c.is_some());
            let label = if self.path.is_some() { "Save changes" } else { "Add to gallery" };
            if ui.add_enabled(can_save, crate::settings::primary_button(label)).clicked() {
                out = Outcome::Save;
            }
            if ui.button("Cancel").clicked() {
                out = Outcome::Cancel;
            }
            ui.label(RichText::new(format!("{} × {}", self.w, self.h)).small().color(Color32::from_gray(140)));
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_mirror_and_trim() {
        let mut d = Drawing::new(8, 8);
        d.mirror = true;
        d.set(1, 2, Some(Color32::RED));
        assert_eq!(d.cells[2 * 8 + 6], Some(Color32::RED), "mirrored to the right half");
        let art = d.to_art().unwrap();
        assert_eq!((art.w, art.h, art.pixels.len()), (6, 1, 2), "trimmed to the drawn area");

        let mut d = Drawing::new(4, 4);
        d.fill(0, 0, Some(Color32::BLUE));
        assert!(d.cells.iter().all(|c| *c == Some(Color32::BLUE)));
    }
}
