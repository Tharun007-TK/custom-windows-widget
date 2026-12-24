//! The pixel-art gallery: shows one art at a time in random order. Each
//! appearance gets a randomly chosen entrance (never the same twice in a row),
//! holds, then leaves with a random exit. The cursor pushes pixels away and a
//! click bursts the art outward from the click point and moves on.

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Stroke, Vec2};

use crate::canvas::Canvas as Painter;

use crate::pixelart::{self, Art};

const ENTER_S: f64 = 1.3;
const EXIT_S: f64 = 0.85;
/// Delay before the first art, so it starts after the card has slid in.
const FIRST_DELAY: f64 = 1.1;
/// Frame interval while something is moving. 24 fps looks smooth for pixel
/// art; every frame redraws the whole widget, so this sets most of the CPU cost.
pub const ANIM_FRAME: f64 = 1.0 / 24.0;

const HOVER_RADIUS: f32 = 42.0;
const HOVER_PUSH: f32 = 16.0;

#[derive(Clone, Copy, PartialEq)]
enum Enter {
    Rain,
    Spiral,
    Scanline,
    Dissolve,
    Assemble,
    Ripple,
    Zip,
    Glitch,
}
const ENTERS: [Enter; 8] = [
    Enter::Rain,
    Enter::Spiral,
    Enter::Scanline,
    Enter::Dissolve,
    Enter::Assemble,
    Enter::Ripple,
    Enter::Zip,
    Enter::Glitch,
];

impl Enter {
    fn label(self) -> &'static str {
        match self {
            Enter::Rain => "rain",
            Enter::Spiral => "spiral",
            Enter::Scanline => "scanline",
            Enter::Dissolve => "dissolve",
            Enter::Assemble => "assemble",
            Enter::Ripple => "ripple",
            Enter::Zip => "zip",
            Enter::Glitch => "glitch",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Exit {
    Explode,
    Fall,
    Shrink,
    Dust,
}
const EXITS: [Exit; 4] = [Exit::Explode, Exit::Fall, Exit::Shrink, Exit::Dust];

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Enter(Enter),
    Hold,
    Exit(Exit),
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Stable per-pixel random number in [0, 1).
fn hash01(a: u32, seed: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ seed.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

pub struct Gallery {
    builtin: Vec<Art>,
    user: Vec<Art>,
    incoming: Arc<Mutex<Option<Vec<Art>>>>,
    bag: Vec<usize>,
    current: usize,
    phase: Phase,
    phase_start: f64,
    seed: u32,
    rng: Rng,
    burst: Option<Pos2>,
    last_enter: Option<Enter>,
    /// Seconds each art stays before leaving.
    hold_s: f64,
    include_builtin: bool,
}

impl Gallery {
    pub fn new(now: f64, user_dir: PathBuf) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x1234_5678, |d| d.as_nanos() as u64)
            | 1;
        let mut g = Self {
            builtin: pixelart::builtin(),
            user: Vec::new(),
            incoming: pixelart::watch_folder(user_dir),
            bag: Vec::new(),
            current: 0,
            phase: Phase::Hold,
            phase_start: now,
            seed: 0,
            rng: Rng(seed),
            burst: None,
            last_enter: None,
            hold_s: 8.0,
            include_builtin: true,
        };
        g.current = g.draw_from_bag();
        g.start_enter(now + FIRST_DELAY);
        g
    }

    fn builtin_len(&self) -> usize {
        if self.include_builtin { self.builtin.len() } else { 0 }
    }

    fn len(&self) -> usize {
        self.user.len() + self.builtin_len()
    }

    fn art(&self, i: usize) -> Option<&Art> {
        if i < self.user.len() { self.user.get(i) } else if self.include_builtin { self.builtin.get(i - self.user.len()) } else { None }
    }

    /// Applies the widget's settings: hold time and whether built-in art is included.
    pub fn set_options(&mut self, hold_s: f32, include_builtin: bool) {
        self.hold_s = hold_s.max(1.0) as f64;
        if include_builtin != self.include_builtin {
            self.include_builtin = include_builtin;
            self.bag.clear();
            if self.current >= self.len() {
                self.current = self.draw_from_bag();
            }
        }
    }

    /// Shuffled bag: every art shows once before any repeats, and the same art
    /// never appears twice in a row across refills.
    fn draw_from_bag(&mut self) -> usize {
        if self.bag.is_empty() {
            let mut all: Vec<usize> = (0..self.len()).collect();
            for i in (1..all.len()).rev() {
                let j = self.rng.below(i + 1);
                all.swap(i, j);
            }
            if all.len() > 1 && all.last() == Some(&self.current) {
                let last = all.len() - 1;
                all.swap(0, last);
            }
            self.bag = all;
        }
        self.bag.pop().unwrap_or(0)
    }

    fn start_enter(&mut self, at: f64) {
        let mut e = ENTERS[self.rng.below(ENTERS.len())];
        while Some(e) == self.last_enter {
            e = ENTERS[self.rng.below(ENTERS.len())];
        }
        self.last_enter = Some(e);
        self.seed = self.rng.next() as u32;
        self.phase = Phase::Enter(e);
        self.phase_start = at;
        self.burst = None;
    }


    /// Advances phases and picks up newly loaded user art. Call once per frame.
    pub fn update(&mut self, now: f64) {
        if let Some(new) = self.incoming.lock().ok().and_then(|mut s| s.take()) {
            self.user = new;
            self.bag.clear();
            if self.current >= self.len() {
                self.current = self.draw_from_bag();
            }
        }
        let t = now - self.phase_start;
        match self.phase {
            Phase::Enter(_) if t >= ENTER_S => {
                self.phase = Phase::Hold;
                self.phase_start = now;
            }
            Phase::Hold if t >= self.hold_s => {
                self.phase = Phase::Exit(EXITS[self.rng.below(EXITS.len())]);
                self.phase_start = now;
            }
            Phase::Exit(_) if t >= EXIT_S => {
                self.current = self.draw_from_bag();
                self.start_enter(now);
            }
            _ => {}
        }
    }

    /// Click: burst the current art outward from `at`, then move to the next one.
    pub fn click(&mut self, now: f64, at: Pos2) {
        if !matches!(self.phase, Phase::Exit(_)) {
            self.phase = Phase::Exit(Exit::Explode);
            self.phase_start = now;
            self.burst = Some(at);
        }
    }

    /// Skip straight to the next art (menu action).
    pub fn next(&mut self, now: f64) {
        self.phase = Phase::Exit(Exit::Dust);
        self.phase_start = now;
    }

    /// Seconds until the next frame is needed.
    pub fn repaint_in(&self, now: f64) -> f64 {
        let t = now - self.phase_start;
        match self.phase {
            Phase::Enter(_) if t < 0.0 => -t,
            Phase::Enter(_) | Phase::Exit(_) => ANIM_FRAME,
            Phase::Hold => (self.hold_s - t).max(ANIM_FRAME),
        }
    }

    /// (art name, entrance name) for the card header.
    pub fn caption(&self) -> (String, &'static str) {
        let Some(art) = self.art(self.current) else {
            return ("No pixel art yet".into(), "");
        };
        let name = art.name.clone();
        let anim = self.last_enter.map_or("", Enter::label);
        (name, anim)
    }

    pub fn paint(&self, p: &Painter, stage: Rect, now: f64, hover: Option<Pos2>, hover_k: f32) {
        let Some(art) = self.art(self.current) else { return };
        let (cols, rows) = (art.w.max(1) as f32, art.h.max(1) as f32);
        // Pictures (no see-through pixels) cover the whole board, cropping the
        // overflow; sprites on a transparent background fit inside it.
        let picture = art.pixels.len() * 100 >= art.w * art.h * 97;
        let (fx, fy) = (stage.width() / cols, stage.height() / rows);
        let s = if picture { fx.max(fy) } else { fx.min(fy) }.max(0.5);
        let clipped;
        let p = if picture {
            clipped = p.with_clip_rect(stage);
            &clipped
        } else {
            p
        };
        let size = vec2(cols * s, rows * s);
        let origin = stage.center() - size / 2.0;
        let c = stage.center();
        let max_d = (size / 2.0).length().max(1.0);

        let dur = match self.phase {
            Phase::Enter(_) => ENTER_S,
            Phase::Hold => self.hold_s,
            Phase::Exit(_) => EXIT_S,
        };
        let t = ((now - self.phase_start) / dur) as f32;
        if t < 0.0 {
            return;
        }
        let t = t.min(1.0);
        let local = |delay: f32, span: f32| ((t - delay) / span).clamp(0.0, 1.0);
        let seed = self.seed;
        let glitch_tick = (now * 24.0) as u32;

        for (i, &(x, y, col)) in art.pixels.iter().enumerate() {
            let (xf, yf) = (x as f32, y as f32);
            let target = origin + vec2((xf + 0.5) * s, (yf + 0.5) * s);
            let r = hash01(i as u32, seed);
            let (mut pos, mut scale, mut alpha, mut color) = (target, 1.0_f32, 1.0_f32, col);

            match self.phase {
                Phase::Hold => {}
                Phase::Enter(e) => match e {
                    Enter::Rain => {
                        let k = local(xf / cols * 0.35 + r * 0.15, 0.5);
                        if k <= 0.0 {
                            continue;
                        }
                        let start = stage.top() - 12.0 - r * 40.0;
                        pos.y = start + (target.y - start) * ease_out_bounce(k);
                    }
                    Enter::Spiral => {
                        let k = local(r * 0.3, 0.7);
                        if k <= 0.0 {
                            continue;
                        }
                        let e = ease_out_cubic(k);
                        pos = c + rotate(target - c, (1.0 - e) * TAU * 1.1) * e;
                        scale = 0.4 + 0.6 * e;
                    }
                    Enter::Scanline => {
                        let k = local(yf / rows * 0.75, 0.12);
                        if k <= 0.0 {
                            continue;
                        }
                        scale = ease_out_back(k);
                        color = mix(Color32::from_rgb(190, 255, 210), col, k);
                    }
                    Enter::Dissolve => {
                        let k = local(r * 0.75, 0.2);
                        if k <= 0.0 {
                            continue;
                        }
                        scale = ease_out_back(k);
                        color = mix(Color32::WHITE, col, k);
                    }
                    Enter::Assemble => {
                        let k = local(r * 0.15, 0.85);
                        let e = ease_in_out_cubic(k);
                        let start = pos2(
                            stage.left() + hash01(i as u32, seed ^ 0xA5) * stage.width(),
                            stage.top() + hash01(i as u32, seed ^ 0x5A) * stage.height(),
                        );
                        pos = start + (target - start) * e;
                        alpha = (k * 3.0).min(1.0);
                        scale = 0.5 + 0.5 * e;
                    }
                    Enter::Ripple => {
                        let d = (target - c).length() / max_d;
                        let k = local(d * 0.6, 0.25);
                        if k <= 0.0 {
                            continue;
                        }
                        scale = ease_out_back(k);
                        pos.y -= (1.0 - k) * 8.0;
                        color = mix(col, Color32::WHITE, (1.0 - k) * 0.6);
                    }
                    Enter::Zip => {
                        let k = local(yf / rows * 0.4, 0.45);
                        if k <= 0.0 {
                            continue;
                        }
                        let start_x = if y % 2 == 0 { stage.left() - 20.0 } else { stage.right() + 20.0 };
                        pos.x = start_x + (target.x - start_x) * ease_out_cubic(k);
                    }
                    Enter::Glitch => {
                        let k = local(r * 0.35, 0.3);
                        if k <= 0.0 {
                            continue;
                        }
                        let amp = 1.0 - t;
                        let tear = hash01(y as u32, seed ^ glitch_tick) - 0.5;
                        pos.x += tear * amp * s * 6.0;
                        let roll = hash01(i as u32, seed ^ glitch_tick.wrapping_mul(7));
                        if roll < 0.3 * amp {
                            color = if roll < 0.15 * amp { Color32::from_rgb(255, 55, 95) } else { Color32::from_rgb(100, 210, 255) };
                        }
                    }
                },
                Phase::Exit(x_mode) => match x_mode {
                    Exit::Explode => {
                        let o = self.burst.unwrap_or(c);
                        let v = target - o;
                        let dir = v / v.length().max(1.0) + vec2(r - 0.5, hash01(i as u32, seed ^ 3) - 0.5) * 0.8;
                        let speed = 70.0 + 150.0 * hash01(i as u32, seed ^ 4);
                        let e = ease_out_cubic(t);
                        pos = target + dir * speed * e + vec2(0.0, 60.0 * t * t);
                        alpha = 1.0 - t;
                        scale = 1.0 + 0.3 * t;
                    }
                    Exit::Fall => {
                        let k = local(r * 0.35, 0.65);
                        pos.y += 160.0 * k * k;
                        alpha = 1.0 - k;
                    }
                    Exit::Shrink => {
                        let d = (target - c).length() / max_d;
                        let k = local((1.0 - d) * 0.5, 0.5);
                        scale = 1.0 - k * k * k;
                        if scale <= 0.02 {
                            continue;
                        }
                    }
                    Exit::Dust => {
                        let k = local(xf / cols * 0.5 + r * 0.1, 0.5);
                        pos += vec2(60.0 * k, -30.0 * k + (k * 10.0 + r * 6.0).sin() * 4.0 * k);
                        alpha = 1.0 - k;
                        scale = 1.0 - 0.5 * k;
                    }
                },
            }

            // Cursor: pixels near it are pushed away, grow a little and glow.
            if let Some(h) = hover {
                let d = pos - h;
                let dist = d.length();
                if dist < HOVER_RADIUS && hover_k > 0.0 {
                    let f = (1.0 - dist / HOVER_RADIUS).powi(2) * hover_k;
                    let dir = if dist > 0.01 { d / dist } else { vec2(0.0, -1.0) };
                    pos += dir * f * HOVER_PUSH;
                    scale *= 1.0 + 0.35 * f;
                    color = mix(color, Color32::WHITE, 0.35 * f);
                }
            }

            if alpha <= 0.0 {
                continue;
            }
            let side = s * 0.88 * scale;
            p.rect_filled(
                Rect::from_center_size(pos, vec2(side, side)),
                (s * 0.18).min(side / 2.0),
                color.gamma_multiply(alpha.clamp(0.0, 1.0)),
            );
        }

        // Scanline entrance: a bright CRT beam sweeping down.
        if self.phase == Phase::Enter(Enter::Scanline) && t < 0.87 {
            let y = origin.y + size.y * (t / 0.75).min(1.0);
            p.line_segment(
                [pos2(stage.left(), y), pos2(stage.right(), y)],
                Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(190, 255, 210, 140)),
            );
        }
    }
}


fn rotate(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn ease_out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

fn ease_in_out_cubic(x: f32) -> f32 {
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

fn ease_out_back(x: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

fn ease_out_bounce(x: f32) -> f32 {
    let (n1, d1) = (7.5625, 2.75);
    if x < 1.0 / d1 {
        n1 * x * x
    } else if x < 2.0 / d1 {
        let x = x - 1.5 / d1;
        n1 * x * x + 0.75
    } else if x < 2.5 / d1 {
        let x = x - 2.25 / d1;
        n1 * x * x + 0.9375
    } else {
        let x = x - 2.625 / d1;
        n1 * x * x + 0.984375
    }
}
