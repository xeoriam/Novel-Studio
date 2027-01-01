//! v1.2.0 Nocturne Desk (GPUI-native 2.5D): pure logic layer.
//! v1.2.0 presentation pass (docs/v1.2.0-呈现规划与反馈.md stages
//! 1-3): full-bleed paper + reading column, walnut/matte-metal
//! material tokens, simplified lamp/mechanical strip, refreshed
//! same-source sounds, interactive graph drag/pan/zoom (graph.rs).
//!
//! S1 tokens/themes + motion tiers, S2 six procedural papers,
//! S3 four lamps with a contrast floor, S4 carriage/typebar spring
//! mechanics, S5 ink + real-recording sound events, S6 Focus/Studio/
//! The Press models, S7 performance tiers + frame/input-latency stats.
//!
//! Red lines honoured here by construction:
//! - settings live only in layout.json (`NocturneConfig`), never in
//!   the project DB / Markdown (data layer untouched);
//! - the text layer is never transformed: paper/lamp/ink are
//!   background/overlay parameters, and every paper+ink pair is
//!   contrast-guarded to WCAG AA >= 4.5:1 even at lamp extremes;
//! - sound is real recordings only (see `SOUND_REGISTRY`); events
//!   without a verified recording stay silent, never synthesised;
//! - animation feedback merges under fast input (<25ms / paste) so
//!   input is never queued behind decoration (<=16ms budget).

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- S1 themes

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeskTheme {
    PaperInk,
    MidnightStudy,
    MoonlitPoetry,
}

impl DeskTheme {
    pub const ALL: [DeskTheme; 3] = [
        DeskTheme::PaperInk,
        DeskTheme::MidnightStudy,
        DeskTheme::MoonlitPoetry,
    ];
    pub fn id(self) -> &'static str {
        match self {
            DeskTheme::PaperInk => "paper-ink",
            DeskTheme::MidnightStudy => "midnight-study",
            DeskTheme::MoonlitPoetry => "moonlit-poetry",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            DeskTheme::PaperInk => "Paper & Ink 纸与墨",
            DeskTheme::MidnightStudy => "Midnight Study 午夜书房",
            DeskTheme::MoonlitPoetry => "Moonlit Poetry 月下诗篇",
        }
    }
    pub fn from_id(s: &str) -> DeskTheme {
        match s {
            "midnight-study" => DeskTheme::MidnightStudy,
            "moonlit-poetry" => DeskTheme::MoonlitPoetry,
            _ => DeskTheme::PaperInk,
        }
    }
    /// Theme = paper + lamp + desk + sound + font bundle (not just colours).
    pub fn bundle(self) -> (&'static str, &'static str, &'static str) {
        match self {
            DeskTheme::PaperInk => ("onionskin", "focus", "mechanical"),
            DeskTheme::MidnightStudy => ("night", "desk", "night-study"),
            DeskTheme::MoonlitPoetry => ("ruled", "window", "soft"),
        }
    }
}

/// Raw hex palette for a desk theme (chrome/material colours).
#[derive(Clone, Copy, Debug)]
pub struct DeskPalette {
    pub bg_app: u32,
    pub bg_sidebar: u32,
    pub bg_panel: u32,
    pub bg_card: u32,
    pub bg_hover: u32,
    pub border: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub accent: u32, // brass; AI violet stays small-area via `ai_violet`
    pub green: u32,
    pub amber: u32,
    pub red: u32,
    pub blue: u32,
    pub gray: u32,
    pub brass: u32,
    pub wood: u32,
    pub leather: u32,
    pub ai_violet: u32,
}

pub fn desk_palette(theme: DeskTheme) -> DeskPalette {
    match theme {
        DeskTheme::PaperInk => DeskPalette {
            // v1.2.0: deep walnut desk + matte metal (doc 4.2);
            // no saturated brass highlights / heavy gradients.
            // v3.0.0: modern dark material, wood as accent only.
            bg_app: 0x181310, bg_sidebar: 0x201a16, bg_panel: 0x28211b,
            bg_card: 0x312821, bg_hover: 0x3d332a, border: 0x5a4b3a,
            text_primary: 0xf2ead8, text_secondary: 0xdccdb2, text_muted: 0xc2b096,
            accent: 0xc9a86a, green: 0x7fc98a, amber: 0xe0a458, red: 0xe88a7a,
            blue: 0x8fb8d8, gray: 0xc2b096, brass: 0x8e7448, wood: 0x2a1d14,
            leather: 0x3a2a1d, ai_violet: 0x9a8ce0,
        },
        DeskTheme::MidnightStudy => DeskPalette {
            // v3.0.0: modern dark material, wood as accent only.
            bg_app: 0x161210, bg_sidebar: 0x1e1916, bg_panel: 0x26201b,
            bg_card: 0x2f2721, bg_hover: 0x3a3129, border: 0x574a3c,
            text_primary: 0xf5e9dc, text_secondary: 0xe4d2ba, text_muted: 0xc9b096,
            accent: 0xc9a86a, green: 0x8fce9b, amber: 0xe8b06a, red: 0xef9a8a,
            blue: 0x9fc0e0, gray: 0xc9b096, brass: 0x8e7448, wood: 0x241710,
            leather: 0x40241c, ai_violet: 0xa894e8,
        },
        DeskTheme::MoonlitPoetry => DeskPalette {
            bg_app: 0x0d1320, bg_sidebar: 0x121b2e, bg_panel: 0x16223a,
            bg_card: 0x1d2c48, bg_hover: 0x26385a, border: 0x3a4f78,
            text_primary: 0xeaf0fb, text_secondary: 0xc9d6ee, text_muted: 0xa9bcda,
            accent: 0x9fc0e8, green: 0x86d3a4, amber: 0xe4b877, red: 0xefa198,
            blue: 0x8fb8e8, gray: 0xa9bcda, brass: 0x8e7448, wood: 0x1d1a24,
            leather: 0x1a2a44, ai_violet: 0xa89ae8,
        },
    }
}

/// Font stacks (system fallback; nothing bundled without a licence
/// check — Courier Prime / Noto are OFL but are NOT shipped in
/// v1.1.0, the OS fontconfig fallback resolves them if installed).
pub mod desk_font {
    pub const UI: &str = "Noto Sans SC";
    pub const EDITOR_CJK: &str = "Noto Serif SC";
    pub const EDITOR_LATIN: &str = "Courier Prime";
    pub const MONO: &str = "JetBrains Mono";
}

/// Motion tokens: durations (ms) + spring parameters per mechanism.
#[derive(Clone, Copy, Debug)]
pub struct MotionTokens {
    pub lamp_crossfade_ms: u32, // 320..=400
    pub focus_enter_ms: u32,    // <=280
    pub panel_ms: u32,
    pub toast_ms: u32,
    pub carriage: SpringParams,
    pub typebar: SpringParams,
    pub platen: SpringParams,
    pub pull_cord: SpringParams,
}

pub const MOTION: MotionTokens = MotionTokens {
    lamp_crossfade_ms: 360,
    focus_enter_ms: 260,
    panel_ms: 180,
    toast_ms: 220,
    carriage: SpringParams { stiffness: 420.0, damping: 35.0, mass: 1.0 }, // zeta~0.85, overshoot <=1.5%
    typebar: SpringParams { stiffness: 900.0, damping: 34.0, mass: 0.6 },
    platen: SpringParams { stiffness: 260.0, damping: 22.0, mass: 1.4 },
    pull_cord: SpringParams { stiffness: 90.0, damping: 4.5, mass: 0.4 },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MotionTier {
    Full,
    Reduced, // only <=120ms opacity changes, no overshoot/tilt
    Off,
}

impl MotionTier {
    pub fn from_id(s: &str) -> MotionTier {
        match s {
            "reduced" => MotionTier::Reduced,
            "off" => MotionTier::Off,
            _ => MotionTier::Full,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            MotionTier::Full => "full",
            MotionTier::Reduced => "reduced",
            MotionTier::Off => "off",
        }
    }
    /// Effective duration for a decorative animation under this tier.
    pub fn duration_ms(self, full_ms: u32) -> u32 {
        match self {
            MotionTier::Full => full_ms,
            MotionTier::Reduced => full_ms.min(120),
            MotionTier::Off => 0,
        }
    }
    pub fn allows_overshoot(self) -> bool {
        self == MotionTier::Full
    }
    pub fn allows_particles(self) -> bool {
        self == MotionTier::Full
    }
}

// ---------------------------------------------------------------- S2 papers

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaperKind {
    Onionskin,
    Cotton,
    Ruled,
    Parchment,
    Vellum,
    Night,
    None, // rollback: plain surface, no texture
}

impl PaperKind {
    pub const ALL: [PaperKind; 7] = [
        PaperKind::Onionskin, PaperKind::Cotton, PaperKind::Ruled,
        PaperKind::Parchment, PaperKind::Vellum, PaperKind::Night,
        PaperKind::None,
    ];
    pub fn id(self) -> &'static str {
        match self {
            PaperKind::Onionskin => "onionskin",
            PaperKind::Cotton => "cotton",
            PaperKind::Ruled => "ruled",
            PaperKind::Parchment => "parchment",
            PaperKind::Vellum => "vellum",
            PaperKind::Night => "night",
            PaperKind::None => "none",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            PaperKind::Onionskin => "葱皮纸",
            PaperKind::Cotton => "棉纸",
            PaperKind::Ruled => "直纹纸",
            PaperKind::Parchment => "羊皮纸",
            PaperKind::Vellum => "仿犊皮纸",
            PaperKind::Night => "夜纸",
            PaperKind::None => "无纹理（纯色）",
        }
    }
    pub fn from_id(s: &str) -> PaperKind {
        PaperKind::ALL.iter().copied().find(|p| p.id() == s).unwrap_or(PaperKind::Onionskin)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PaperSpec {
    pub base: u32,
    pub ink: u32,
    pub fiber: f32,      // 0..=1 default fibre strength
    pub aging: f32,      // 0..=1 default ageing
    pub ruled: bool,     // faint guide lines
    pub line_color: u32,
    pub seed: u64,       // fixed seed per paper (4-6 seeds total set)
}

pub fn paper_spec(kind: PaperKind) -> PaperSpec {
    match kind {
        PaperKind::Onionskin => PaperSpec { base: 0xf2e8d5, ink: 0x1f1a14, fiber: 0.30, aging: 0.06, ruled: false, line_color: 0xd8cdb0, seed: 0x0a11_ce01 },
        PaperKind::Cotton => PaperSpec { base: 0xf7f0de, ink: 0x1f1a14, fiber: 0.40, aging: 0.03, ruled: false, line_color: 0xe2dcc8, seed: 0x0a11_ce02 },
        PaperKind::Ruled => PaperSpec { base: 0xf2eedf, ink: 0x1e222e, fiber: 0.20, aging: 0.04, ruled: true, line_color: 0xb9c8dc, seed: 0x0a11_ce03 },
        PaperKind::Parchment => PaperSpec { base: 0xefe0bc, ink: 0x2b1f0e, fiber: 0.35, aging: 0.25, ruled: false, line_color: 0xd9bf8a, seed: 0x0a11_ce04 },
        PaperKind::Vellum => PaperSpec { base: 0xf0e4c8, ink: 0x261c0e, fiber: 0.25, aging: 0.18, ruled: false, line_color: 0xddcda4, seed: 0x0a11_ce05 },
        PaperKind::Night => PaperSpec { base: 0x232a38, ink: 0xeef2f8, fiber: 0.22, aging: 0.05, ruled: false, line_color: 0x36415a, seed: 0x0a11_ce06 },
        PaperKind::None => PaperSpec { base: 0xffffff, ink: 0x20232b, fiber: 0.0, aging: 0.0, ruled: false, line_color: 0xe5e5e5, seed: 0 },
    }
}

/// One procedural fibre stroke in paper-local coordinates (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FiberStroke {
    pub x: f32,
    pub y: f32,
    pub len: f32,
    pub angle: f32,
    pub alpha: f32,
    pub dark: bool,
}

/// Deterministic xorshift64* — same seed, same paper, every launch.
pub struct Rng(pub u64);
impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        let mut x = if self.0 == 0 { 0x9e37_79b9_7f4a_7c15 } else { self.0 };
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Generate the fibre field for a paper. `strength` scales count and
/// alpha; count is capped so texture cost is bounded (perf tiers
/// pass a smaller cap). Pure background: never touches text layout.
pub fn paper_fibers(kind: PaperKind, strength: f32, cap: usize) -> Vec<FiberStroke> {
    let spec = paper_spec(kind);
    if kind == PaperKind::None || strength <= 0.0 || cap == 0 {
        return Vec::new();
    }
    let n = ((spec.fiber * strength.clamp(0.0, 2.0) * 650.0) as usize).min(cap);
    let mut rng = Rng(spec.seed);
    (0..n)
        .map(|_| FiberStroke {
            x: rng.next_f32(),
            y: rng.next_f32(),
            len: 0.003 + rng.next_f32() * 0.012,
            angle: rng.next_f32() * std::f32::consts::PI,
            alpha: 0.012 + rng.next_f32() * 0.04 * strength.clamp(0.0, 2.0),
            dark: rng.next_f32() > 0.45,
        })
        .collect()
}

/// Edge vignette alpha at normalised distance `d` (0 centre, 1 corner).
pub fn vignette_alpha(aging: f32, d: f32) -> f32 {
    (aging.clamp(0.0, 1.0) * 0.12 * (d.clamp(0.0, 1.0)).powf(2.2)).clamp(0.0, 0.14)
}

/// Colour-temperature shift of the paper base: -1 cool .. +1 warm.
pub fn paper_base_tinted(kind: PaperKind, temp: f32) -> u32 {
    let base = paper_spec(kind).base;
    let t = temp.clamp(-1.0, 1.0);
    let (r, g, b) = rgb_parts(base);
    let shift = |c: u32, d: f32| (c as f32 + d).clamp(0.0, 255.0) as u32;
    pack_rgb(shift(r, t * 10.0), shift(g, t * 3.0), shift(b, -t * 12.0))
}

pub fn rgb_parts(c: u32) -> (u32, u32, u32) {
    ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff)
}
pub fn pack_rgb(r: u32, g: u32, b: u32) -> u32 {
    ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff)
}
/// Blend `a` toward `b` by `t` (0..=1) in sRGB space.
pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = rgb_parts(a);
    let (br, bg, bb) = rgb_parts(b);
    let m = |x: u32, y: u32| (x as f32 + (y as f32 - x as f32) * t).round() as u32;
    pack_rgb(m(ar, br), m(ag, bg), m(ab, bb))
}

// ---------------------------------------------------------------- S3 lamps

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LampKind {
    Focus,    // typehead focus lamp, follows caret column
    Carriage, // carriage lamp
    Desk,     // desk lamp (pull cord)
    Window,   // window-pane moonlight
}

impl LampKind {
    pub const ALL: [LampKind; 4] = [LampKind::Focus, LampKind::Carriage, LampKind::Desk, LampKind::Window];
    pub fn id(self) -> &'static str {
        match self {
            LampKind::Focus => "focus",
            LampKind::Carriage => "carriage",
            LampKind::Desk => "desk",
            LampKind::Window => "window",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            LampKind::Focus => "字头灯",
            LampKind::Carriage => "字车灯",
            LampKind::Desk => "台灯",
            LampKind::Window => "窗光",
        }
    }
    pub fn color(self) -> u32 {
        match self {
            LampKind::Focus => 0xffe3b0,
            LampKind::Carriage => 0xffd9a0,
            LampKind::Desk => 0xffc98a,
            LampKind::Window => 0xbdd4f2,
        }
    }
}

/// Illumination at a point: inverse-square falloff x Lambert cosine,
/// normalised so a lamp at reference distance/angle gives ~1.0.
pub fn illumination(distance: f32, cos_angle: f32, brightness: f32) -> f32 {
    let d = distance.max(0.15);
    (brightness.clamp(0.0, 1.2) * cos_angle.clamp(0.0, 1.0) / (d * d * 4.0)).clamp(0.0, 1.2)
}

/// Apply lamp light to a paper base while protecting the contrast
/// floor: the result is pulled back toward the unlit base until
/// ink-on-paper stays >= 7:1 for body text (doc 5.2.1).
/// This is the S3 "minimum illumination / contrast floor" guard.
pub fn lit_paper_base(kind: PaperKind, temp: f32, lamp: LampKind, illum: f32) -> u32 {
    let base = paper_base_tinted(kind, temp);
    let ink = paper_spec(kind).ink;
    // Dark papers brighten toward lamp colour; light papers warm up
    // slightly and darken at the unlit extreme (illum ~ 0).
    // v1.2.0: lamp light is a gentle colour-temperature wash only
    // (doc 5.2.1: +-3-5%); no bright/dark blotches behind body text.
    let target = if crate::a11y::relative_luminance(base) < 0.18 {
        blend(base, lamp.color(), (illum * 0.16).clamp(0.0, 0.20))
    } else {
        let warmed = blend(base, lamp.color(), (illum * 0.07).clamp(0.0, 0.09));
        blend(warmed, 0x1a140d, ((0.25 - illum).max(0.0) * 0.35).clamp(0.0, 0.08))
    };
    let mut out = target;
    for _ in 0..24 {
        if crate::a11y::contrast_ratio(ink, out) >= 7.0 {
            return out;
        }
        out = blend(out, base, 0.25);
    }
    base
}

/// Window-pane shadow mask value at normalised x: `cols` panes,
/// `tilt_deg` skew. 1 = lit pane, 0 = mullion shadow (soft edge).
pub fn window_pane_mask(x: f32, y: f32, cols: u32, tilt_deg: f32) -> f32 {
    let cols = cols.clamp(1, 6) as f32;
    let skew = (tilt_deg.clamp(-35.0, 35.0).to_radians()).tan() * (y - 0.5);
    let u = ((x + skew) * cols).rem_euclid(1.0);
    // mullion occupies the outer 12% of each pane, softened
    let edge = (u.min(1.0 - u) / 0.12).clamp(0.0, 1.0);
    edge * edge * (3.0 - 2.0 * edge)
}

/// Dust motes: deterministic positions drifting slowly; count from
/// rate (0..=20/s) and perf tier. Paused when unfocused (UI gate).
pub fn dust_motes(rate_per_s: f32, t_secs: f32, cap: usize) -> Vec<(f32, f32, f32)> {
    let n = ((rate_per_s.clamp(0.0, 20.0) * 2.5) as usize).min(cap);
    let mut rng = Rng(0xd057_2026);
    (0..n)
        .map(|_| {
            let (x0, y0, ph) = (rng.next_f32(), rng.next_f32(), rng.next_f32());
            let x = (x0 + t_secs * 0.004 * (0.5 + ph)).rem_euclid(1.0);
            let y = (y0 + (t_secs * 0.05 + ph * std::f32::consts::TAU).sin() * 0.01).clamp(0.0, 1.0);
            (x, y, 0.10 + ph * 0.25)
        })
        .collect()
}

// ---------------------------------------------------------------- S4 springs

#[derive(Clone, Copy, Debug)]
pub struct SpringParams {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl SpringParams {
    pub fn clamped(self) -> Self {
        Self {
            stiffness: self.stiffness.clamp(20.0, 2400.0),
            damping: self.damping.clamp(1.0, 120.0),
            mass: self.mass.clamp(0.1, 5.0),
        }
    }
    pub fn damping_ratio(&self) -> f32 {
        self.damping / (2.0 * (self.stiffness * self.mass).sqrt())
    }
}

/// Semi-implicit spring integrator (frame-rate independent enough at
/// UI dt; sub-stepped for stiff typebar springs).
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub params: SpringParams,
}

impl Spring {
    pub fn new(value: f32, params: SpringParams) -> Self {
        Self { value, velocity: 0.0, target: value, params: params.clamped() }
    }
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        let sub = ((dt / 0.004).ceil() as usize).clamp(1, 16);
        let h = dt / sub as f32;
        for _ in 0..sub {
            let f = -self.params.stiffness * (self.value - self.target)
                - self.params.damping * self.velocity;
            self.velocity += f / self.params.mass * h;
            self.value += self.velocity * h;
        }
        if (self.value - self.target).abs() < 0.0005 && self.velocity.abs() < 0.005 {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }
    pub fn settled(&self) -> bool {
        self.value == self.target && self.velocity == 0.0
    }
}

/// Peak overshoot fraction of a spring released 1 unit from target
/// (used to assert the carriage <=1.5% overshoot budget).
pub fn spring_overshoot(params: SpringParams) -> f32 {
    let mut s = Spring::new(0.0, params);
    s.target = 1.0;
    let mut peak = 0.0f32;
    for _ in 0..600 {
        s.step(1.0 / 240.0);
        peak = peak.max(s.value - 1.0);
        if s.settled() {
            break;
        }
    }
    peak.max(0.0)
}

/// How a keystroke's mechanical feedback is presented, by interval
/// since the previous keystroke. Fast input merges: decoration
/// never queues behind typing (input-latency red line).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeedbackMode {
    Full,      // >70ms: full typebar strike + carriage tooth
    Beat,      // 25..=70ms: rhythm-quantised strike
    PositionOnly, // <25ms or paste: carriage tracks position only
}

pub fn feedback_mode(interval_ms: u64, pasted_chars: usize) -> FeedbackMode {
    if pasted_chars > 1 || interval_ms < 25 {
        FeedbackMode::PositionOnly
    } else if interval_ms <= 70 {
        FeedbackMode::Beat
    } else {
        FeedbackMode::Full
    }
}

/// Carriage + typebar state machine. Column is in character cells;
/// the carriage moves one tooth per column with spring overshoot,
/// the typebar strikes (down-and-rebound) per accepted keystroke.
#[derive(Clone, Debug)]
pub struct Carriage {
    pub column: i32,
    pub line_width: i32,
    pub carriage: Spring, // value in columns
    pub typebar: Spring,  // 0 rest .. 1 struck
    pub platen: Spring,   // paper roller angle (turns)
    pub bell_rung_for_line: bool,
}

impl Default for Carriage {
    fn default() -> Self {
        Self::new(72)
    }
}

impl Carriage {
    pub fn new(line_width: i32) -> Self {
        Self {
            column: 0,
            line_width: line_width.clamp(20, 200),
            carriage: Spring::new(0.0, MOTION.carriage),
            typebar: Spring::new(0.0, MOTION.typebar),
            platen: Spring::new(0.0, MOTION.platen),
            bell_rung_for_line: false,
        }
    }
    /// Margin bell fires once when entering 80-90% of line width.
    fn check_bell(&mut self) -> bool {
        let frac = self.column as f32 / self.line_width.max(1) as f32;
        if !self.bell_rung_for_line && (0.80..=0.90).contains(&frac) {
            self.bell_rung_for_line = true;
            return true;
        }
        false
    }
    /// Ordinary character. Returns true if the margin bell fired.
    pub fn type_char(&mut self, mode: FeedbackMode) -> bool {
        self.column = (self.column + 1).min(self.line_width);
        self.carriage.target = self.column as f32;
        if mode != FeedbackMode::PositionOnly {
            self.typebar.value = 0.0;
            self.typebar.velocity = 14.0; // strike impulse, rebounds via spring
            self.typebar.target = 0.0;
        }
        self.check_bell()
    }
    pub fn space(&mut self, mode: FeedbackMode) -> bool {
        self.column = (self.column + 1).min(self.line_width);
        self.carriage.target = self.column as f32;
        if mode == FeedbackMode::Full {
            self.typebar.velocity = 6.0;
        }
        self.check_bell()
    }
    pub fn backspace(&mut self) {
        self.column = (self.column - 1).max(0);
        self.carriage.target = self.column as f32;
        self.typebar.velocity = 8.0; // short strike
        if (self.column as f32) < self.line_width as f32 * 0.8 {
            self.bell_rung_for_line = false;
        }
    }
    pub fn tab(&mut self, tab_width: i32) {
        let w = tab_width.clamp(2, 16);
        self.column = (((self.column / w) + 1) * w).min(self.line_width);
        self.carriage.target = self.column as f32;
    }
    /// Carriage return: carriage flies home, platen advances a line.
    pub fn carriage_return(&mut self) {
        self.column = 0;
        self.carriage.target = 0.0;
        self.platen.target += 1.0;
        self.bell_rung_for_line = false;
    }
    pub fn step(&mut self, dt: f32) {
        self.carriage.step(dt);
        self.typebar.step(dt);
        self.platen.step(dt);
    }
    /// Stereo pan for the typehead column: -0.6 .. +0.6.
    pub fn pan(&self) -> f32 {
        let frac = self.column as f32 / self.line_width.max(1) as f32;
        -0.6 + frac.clamp(0.0, 1.0) * 1.2
    }
}

/// Paper-clip scrollbar geometry: clip position fraction + tilt
/// while dragging; double-click roller jumps to top/bottom.
pub fn clip_scroll(frac: f32, dragging: bool, velocity: f32) -> (f32, f32) {
    let tilt = if dragging { (velocity * 0.02).clamp(-8.0, 8.0) } else { 0.0 };
    (frac.clamp(0.0, 1.0), tilt)
}

// ---------------------------------------------------------------- S5 ink + sound

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorStyle {
    InkDrop,
    Quill,
    Bar,   // accessibility fallback
    Block, // accessibility fallback
}

impl CursorStyle {
    pub fn from_id(s: &str) -> CursorStyle {
        match s {
            "quill" => CursorStyle::Quill,
            "bar" => CursorStyle::Bar,
            "block" => CursorStyle::Block,
            _ => CursorStyle::InkDrop,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            CursorStyle::InkDrop => "ink-drop",
            CursorStyle::Quill => "quill",
            CursorStyle::Bar => "bar",
            CursorStyle::Block => "block",
        }
    }
}

/// Ink-drop caret bob: 1.8s idle period, amplitude in px; frozen
/// (0) under reduced/off motion or when unfocused (dimmed instead).
pub fn ink_drop_bob(t_secs: f32, tier: MotionTier, focused: bool) -> (f32, f32) {
    if tier != MotionTier::Full {
        return (0.0, if focused { 1.0 } else { 0.45 });
    }
    let phase = (t_secs / 1.8) * std::f32::consts::TAU;
    (phase.sin() * 1.6, if focused { 1.0 } else { 0.45 })
}

/// New-ink settling: alpha of freshly typed ink over `age_ms`.
/// GPUI probe (docs appendix): StyledText highlights allow per-range
/// colour/alpha but no blur, and gpui-component's Textarea does not
/// expose per-character styling — so settling is rendered as a
/// caret-adjacent ink overlay + typebar strike, never by restyling
/// or moving the text itself.
pub fn ink_settle_alpha(age_ms: f32) -> f32 {
    let t = (age_ms / 420.0).clamp(0.0, 1.0);
    0.55 + 0.45 * (1.0 - (1.0 - t).powi(2))
}

/// Selection ink-wash alpha (soft wash behind selected text).
pub fn selection_wash_alpha(tier: MotionTier) -> f32 {
    match tier {
        MotionTier::Full => 0.28,
        MotionTier::Reduced => 0.22,
        MotionTier::Off => 0.18,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundEvent {
    Key,          // 6 recorded variants
    Space,
    Return,       // carriage return recording
    MarginBell,   // NO verified recording bundled -> silent
    Backspace,
    RatchetUp,    // silent (no distinct recording)
    RatchetDown,  // silent
    Escapement,   // silent
    Tab,          // silent
    ImeCompose,   // light tick: reuses softest key variant at low gain
    ImeCommit,    // heavy strike: key variant at full gain
}

impl SoundEvent {
    pub fn id(self) -> &'static str {
        match self {
            SoundEvent::Key => "key",
            SoundEvent::Space => "space",
            SoundEvent::Return => "return",
            SoundEvent::MarginBell => "margin-bell",
            SoundEvent::Backspace => "backspace",
            SoundEvent::RatchetUp => "ratchet-up",
            SoundEvent::RatchetDown => "ratchet-down",
            SoundEvent::Escapement => "escapement",
            SoundEvent::Tab => "tab",
            SoundEvent::ImeCompose => "ime-compose",
            SoundEvent::ImeCommit => "ime-commit",
        }
    }
    /// Bundled clip file stem, or None = intentionally silent
    /// (no verified real recording; synthesis is forbidden).
    pub fn clip_stem(self, variant: usize) -> Option<&'static str> {
        const KEYS: [&str; 6] = ["key-1", "key-2", "key-3", "key-4", "key-5", "key-6"];
        match self {
            SoundEvent::Key | SoundEvent::ImeCommit => Some(KEYS[variant % 6]),
            SoundEvent::ImeCompose => Some("key-3"),
            SoundEvent::Space => Some("space"),
            SoundEvent::Backspace => Some("backspace"),
            SoundEvent::Return => Some("return"),
            SoundEvent::MarginBell
            | SoundEvent::RatchetUp
            | SoundEvent::RatchetDown
            | SoundEvent::Escapement
            | SoundEvent::Tab => None,
        }
    }
    pub fn gain(self) -> f32 {
        match self {
            SoundEvent::ImeCompose => 0.35,
            SoundEvent::Space => 0.7,
            SoundEvent::Backspace => 0.8,
            SoundEvent::Return => 0.9,
            _ => 1.0,
        }
    }
}

/// One row of the sound-source licence audit (S5). `bundled` is
/// true only for recordings actually shipped in assets/sounds/.
#[derive(Clone, Copy, Debug)]
pub struct SoundSource {
    pub event: &'static str,
    pub title: &'static str,
    pub author: &'static str,
    pub licence: &'static str,
    pub source_url: &'static str,
    pub bundled: bool,
    pub note: &'static str,
}

pub const SOUND_REGISTRY: &[SoundSource] = &[
    SoundSource {
        event: "key/space/backspace/return/ime",
        title: "WWS Typewriter.ogg (Erika 5 mechanical typewriter)",
        author: "Work With Sounds / Konrad Gutkowski",
        licence: "CC BY 4.0",
        source_url: "https://commons.wikimedia.org/wiki/File:WWS_Typewriter.ogg",
        bundled: true,
        note: "Real recording; 9 clips sliced (6 key variants, space, backspace, carriage return). v1.2.0: return re-cut to the clean 0.74s carriage slide (v1.1.0 1.30s cut included a following key strike); all 9 low-cut / lightly denoised / softened / loudness-unified, same source (scripts/process-sounds.py). Attribution in LICENSE-NOTICE.md + Studio panel.",
    },
    SoundSource {
        event: "margin-bell",
        title: "Typewriter Bell.wav",
        author: "ramsamba (Freesound)",
        licence: "CC0 1.0 (per source page)",
        source_url: "https://freesound.org/people/ramsamba/sounds/318687/",
        bundled: false,
        note: "Verified CC0 on the source page, but Freesound download requires an account login; not fetched, event stays silent rather than synthesised.",
    },
    SoundSource {
        event: "return (alt)",
        title: "Typewriter Carriage Return.wav",
        author: "ramsamba (Freesound)",
        licence: "CC0 1.0 (per source page)",
        source_url: "https://freesound.org/people/ramsamba/sounds/318686/",
        bundled: false,
        note: "Same login wall; bundled return clip comes from the WWS recording instead.",
    },
    SoundSource {
        event: "key (alt)",
        title: "typewriter-olivetti-lettra-22",
        author: "keithpeter (Freesound)",
        licence: "CC0 1.0 (per source page)",
        source_url: "https://freesound.org/people/keithpeter/sounds/128302/",
        bundled: false,
        note: "CC0 per Freesound page as summarised by keyslam.com; login wall, not fetched. Pixabay mirror is Pixabay Content License (standalone redistribution restricted) — not used.",
    },
    SoundSource {
        event: "tab/ratchet/escapement",
        title: "(no distinct verified recording found)",
        author: "-",
        licence: "-",
        source_url: "",
        bundled: false,
        note: "No isolated CC0/CC-BY recording verified for these events; silent by design, never synthesised.",
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundPreset {
    Mechanical,
    Soft,
    Clear,
    NightStudy,
    Muted,
}

impl SoundPreset {
    pub fn from_id(s: &str) -> SoundPreset {
        match s {
            "soft" => SoundPreset::Soft,
            // v1.2.0: "telegraph" renamed (never a telegraph timbre,
            // just louder gain); old configs migrate to Clear.
            "clear" | "telegraph" => SoundPreset::Clear,
            "night-study" => SoundPreset::NightStudy,
            "muted" => SoundPreset::Muted,
            _ => SoundPreset::Mechanical,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            SoundPreset::Mechanical => "mechanical",
            SoundPreset::Soft => "soft",
            SoundPreset::Clear => "clear",
            SoundPreset::NightStudy => "night-study",
            SoundPreset::Muted => "muted",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SoundPreset::Mechanical => "机械标准",
            SoundPreset::Soft => "柔和机械",
            SoundPreset::Clear => "清晰机械（同录音）",
            SoundPreset::NightStudy => "夜书房（低音量）",
            SoundPreset::Muted => "静音",
        }
    }
    /// Presets only scale gain of the same real recordings; no
    /// pitch synthesis. Clear (renamed from the misleading
    /// "clear" in v1.2.0) is a restrained gain staging.
    pub fn gain_scale(self) -> f32 {
        match self {
            SoundPreset::Mechanical => 1.0,
            SoundPreset::Soft => 0.55,
            SoundPreset::Clear => 0.9,
            SoundPreset::NightStudy => 0.35,
            SoundPreset::Muted => 0.0,
        }
    }
}

/// Sound decision for one input event. IME rules: composing =
/// light tick, commit = heavy strike, space-to-select-candidate
/// must NOT double the key sound, cancel = silence.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImePhase {
    None,
    Composing,
    Commit,
    SpaceSelect,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct SoundDecision {
    pub event: Option<SoundEvent>,
    pub variant: usize,
    pub gain: f32,
    pub pan: f32,
}

pub fn decide_sound(
    key: &str,
    ime: ImePhase,
    interval_ms: u64,
    pasted_chars: usize,
    column: i32,
    line_width: i32,
    seed: u64,
    preset: SoundPreset,
    volume: f32,
    key_sound_on: bool,
) -> SoundDecision {
    let pan = -0.6 + (column as f32 / line_width.max(1) as f32).clamp(0.0, 1.0) * 1.2;
    let none = SoundDecision { event: None, variant: 0, gain: 0.0, pan };
    if preset == SoundPreset::Muted || volume <= 0.0 {
        return none;
    }
    // Fast input / paste merges: no per-character sound queue.
    if feedback_mode(interval_ms, pasted_chars) == FeedbackMode::PositionOnly
        && ime == ImePhase::None
    {
        return none;
    }
    let event = match ime {
        ImePhase::Composing => Some(SoundEvent::ImeCompose),
        ImePhase::Commit => Some(SoundEvent::ImeCommit),
        ImePhase::SpaceSelect | ImePhase::Cancel => None,
        ImePhase::None => match key {
            "enter" | "return" => Some(SoundEvent::Return),
            "backspace" => Some(SoundEvent::Backspace),
            "space" | " " => Some(SoundEvent::Space),
            "tab" => Some(SoundEvent::Tab),
            "up" => Some(SoundEvent::RatchetUp),
            "down" => Some(SoundEvent::RatchetDown),
            "left" | "right" => Some(SoundEvent::Escapement),
            k if k.chars().count() == 1 => Some(SoundEvent::Key),
            _ => None,
        },
    };
    let Some(event) = event else { return none };
    if !key_sound_on && matches!(event, SoundEvent::Key | SoundEvent::Space | SoundEvent::Backspace) {
        return none;
    }
    if event.clip_stem(0).is_none() {
        return none; // silent-by-design events
    }
    let mut rng = Rng(seed ^ 0x50_55_4e_44);
    let variant = (rng.next_u64() % 6) as usize;
    let micro = 0.92 + rng.next_f32() * 0.16; // random micro-variation
    SoundDecision {
        event: Some(event),
        variant,
        gain: (volume.clamp(0.0, 1.0) * preset.gain_scale() * event.gain() * micro).clamp(0.0, 1.0),
        pan,
    }
}

// ---------------------------------------------------------------- S6 press / studio

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeskScene {
    Full,
    PlatenOnly,
    Hidden,
}
impl DeskScene {
    pub fn from_id(s: &str) -> DeskScene {
        match s {
            "platen" => DeskScene::PlatenOnly,
            "hidden" => DeskScene::Hidden,
            _ => DeskScene::Full,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            DeskScene::Full => "full",
            DeskScene::PlatenOnly => "platen",
            DeskScene::Hidden => "hidden",
        }
    }
}

/// The Press folio: a locally generated keepsake page (selection /
/// scene / chapter). Rendered to SVG (vector, printable) and PDF
/// via the existing book PDF builder; PNG is not offered because
/// there is no bundled rasteriser (honest limit, see docs).
#[derive(Clone, Debug)]
pub struct Folio {
    pub title: String,
    pub body: String,
    pub signature: String,
    pub paper: PaperKind,
    pub seal_color: u32,
    pub ribbon_color: u32,
    pub stamp_scale: f32, // seal press animation 1.15 -> 1.0
}

pub fn folio_svg(f: &Folio) -> String {
    let spec = paper_spec(f.paper);
    let esc = |s: &str| {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    };
    let mut lines = String::new();
    let mut y = 210;
    for para in f.body.lines().take(28) {
        for chunk in wrap_chars(para, 34).into_iter().take(28) {
            if y > 940 {
                break;
            }
            lines.push_str(&format!(
                "<text x=\"90\" y=\"{y}\" font-size=\"21\" fill=\"#{:06x}\" font-family=\"Noto Serif SC, serif\">{}</text>",
                spec.ink,
                esc(&chunk)
            ));
            y += 34;
        }
        y += 12;
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"794\" height=\"1123\" viewBox=\"0 0 794 1123\">\
<rect width=\"794\" height=\"1123\" fill=\"#{:06x}\"/>\
<rect x=\"0\" y=\"0\" width=\"26\" height=\"1123\" fill=\"#{:06x}\"/>\
<text x=\"397\" y=\"120\" text-anchor=\"middle\" font-size=\"34\" fill=\"#{:06x}\" font-family=\"Noto Serif SC, serif\">{}</text>\
{lines}\
<g transform=\"translate(640,980) scale({:.3})\"><circle r=\"46\" fill=\"none\" stroke=\"#{:06x}\" stroke-width=\"5\"/>\
<text text-anchor=\"middle\" dy=\"8\" font-size=\"24\" fill=\"#{:06x}\" font-family=\"Noto Serif SC, serif\">{}</text></g>\
<text x=\"90\" y=\"1050\" font-size=\"18\" fill=\"#{:06x}\" font-family=\"Noto Serif SC, serif\">{}</text></svg>",
        spec.base,
        f.ribbon_color,
        spec.ink,
        esc(&f.title),
        f.stamp_scale.clamp(0.8, 1.3),
        f.seal_color,
        f.seal_color,
        esc(&f.signature.chars().take(4).collect::<String>()),
        spec.ink,
        esc(&f.signature),
    )
}

pub fn wrap_chars(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        cur.push(c);
        if cur.chars().count() >= width {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    out
}

/// Archive entry (saved folio) metadata; files live under
/// `<project>/Exports/press/` so existing export/backup flows see them.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ArchiveEntry {
    pub name: String,
    pub file: String,
    pub created_at: i64,
}

// ---------------------------------------------------------------- S7 perf

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerfTier {
    High,
    Balanced,
    Low,
    Auto,
}
impl PerfTier {
    pub fn from_id(s: &str) -> PerfTier {
        match s {
            "high" => PerfTier::High,
            "low" => PerfTier::Low,
            "auto" => PerfTier::Auto,
            _ => PerfTier::Balanced,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            PerfTier::High => "high",
            PerfTier::Balanced => "balanced",
            PerfTier::Low => "low",
            PerfTier::Auto => "auto",
        }
    }
    /// (fibre cap, dust cap, animation fps cap, lamp layers)
    pub fn budget(self) -> (usize, usize, f32, usize) {
        match self {
            PerfTier::High => (900, 50, 60.0, 4),
            PerfTier::Balanced => (450, 24, 30.0, 3),
            PerfTier::Low => (0, 0, 0.0, 1), // static light, no texture/dust
            PerfTier::Auto => (450, 24, 30.0, 3),
        }
    }
}

/// Frame-time tracker with auto-downgrade: 60 consecutive frames
/// over 20ms step the effective tier down (High->Balanced->Low)
/// and record a log line; sustained fast frames step back up only
/// in Auto (hysteresis: 600 frames under 12ms).
#[derive(Clone, Debug)]
pub struct FrameStats {
    pub samples_ms: Vec<f32>,
    pub slow_streak: u32,
    pub fast_streak: u32,
    pub effective: PerfTier,
    pub downgrade_log: Vec<String>,
}

impl FrameStats {
    pub fn new(tier: PerfTier) -> Self {
        Self {
            samples_ms: Vec::new(),
            slow_streak: 0,
            fast_streak: 0,
            effective: if tier == PerfTier::Auto { PerfTier::Balanced } else { tier },
            downgrade_log: Vec::new(),
        }
    }
    pub fn record(&mut self, frame_ms: f32, auto: bool) -> Option<String> {
        self.samples_ms.push(frame_ms);
        if self.samples_ms.len() > 600 {
            self.samples_ms.remove(0);
        }
        if frame_ms > 20.0 {
            self.slow_streak += 1;
            self.fast_streak = 0;
        } else if frame_ms < 12.0 {
            self.fast_streak += 1;
            self.slow_streak = 0;
        } else {
            self.slow_streak = 0;
            self.fast_streak = 0;
        }
        if auto && self.slow_streak >= 60 {
            self.slow_streak = 0;
            let next = match self.effective {
                PerfTier::High => Some(PerfTier::Balanced),
                PerfTier::Balanced => Some(PerfTier::Low),
                _ => None,
            };
            if let Some(n) = next {
                self.effective = n;
                let msg = format!("持续帧时间 >20ms，画质自动降档至 {}", n.id());
                self.downgrade_log.push(msg.clone());
                return Some(msg);
            }
        }
        if auto && self.fast_streak >= 600 && self.effective == PerfTier::Low {
            self.fast_streak = 0;
            self.effective = PerfTier::Balanced;
            let msg = "帧率恢复，画质自动升回 balanced".to_string();
            self.downgrade_log.push(msg.clone());
            return Some(msg);
        }
        None
    }
    pub fn fps(&self) -> f32 {
        if self.samples_ms.is_empty() {
            return 0.0;
        }
        let avg = self.samples_ms.iter().sum::<f32>() / self.samples_ms.len() as f32;
        if avg <= 0.0 { 0.0 } else { 1000.0 / avg }
    }
    pub fn p95_ms(&self) -> f32 {
        percentile(&self.samples_ms, 0.95)
    }
}

pub fn percentile(samples: &[f32], q: f32) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut v = samples.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((v.len() as f32 - 1.0) * q.clamp(0.0, 1.0)).round() as usize;
    v[idx]
}

/// Input-latency tracker (keydown -> text visible, logic layer):
/// the decoration path must stay within the 16ms budget; samples
/// are recorded by the UI around its key handling.
#[derive(Clone, Debug, Default)]
pub struct LatencyStats {
    pub samples_ms: Vec<f32>,
}
impl LatencyStats {
    pub fn record(&mut self, ms: f32) {
        self.samples_ms.push(ms);
        if self.samples_ms.len() > 600 {
            self.samples_ms.remove(0);
        }
    }
    pub fn p95(&self) -> f32 {
        percentile(&self.samples_ms, 0.95)
    }
    pub fn within_budget(&self) -> bool {
        self.samples_ms.is_empty() || self.p95() <= 16.0
    }
}

// ---------------------------------------------------------------- config

/// All Nocturne Desk preferences. Persisted inside layout.json
/// only (never the project DB). `enabled=false` is the safety
/// valve back to the exact v1.0 Auto/Dark/Light appearance.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NocturneConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_theme_id")]
    pub theme: String,
    #[serde(default = "default_paper_id")]
    pub paper: String,
    #[serde(default = "default_paper_w")]
    pub paper_w: f32, // reading-column width 600..=820 (paper is full-bleed)
    #[serde(default = "default_line_h")]
    pub line_height: f32, // 1.75..=1.9
    #[serde(default)]
    pub color_temp: f32, // -1..=1
    #[serde(default = "default_one")]
    pub fiber: f32,
    #[serde(default = "default_aging")]
    pub aging: f32,
    #[serde(default = "default_true")]
    pub lamp_focus: bool,
    #[serde(default = "default_true")]
    pub lamp_carriage: bool,
    #[serde(default)]
    pub lamp_desk: bool,
    #[serde(default)]
    pub lamp_window: bool,
    #[serde(default = "default_brightness")]
    pub brightness: f32, // 0.2..=1.2
    #[serde(default = "default_beam")]
    pub beam_deg: f32, // 20..=80
    #[serde(default = "default_direction")]
    pub direction_deg: f32, // 0..=360
    #[serde(default = "default_cols")]
    pub window_cols: u32, // 1..=6
    #[serde(default)]
    pub window_tilt: f32, // -35..=35
    #[serde(default = "default_dust")]
    pub dust_rate: f32, // 0..=20 /s
    #[serde(default = "default_motion")]
    pub motion: String, // full / reduced / off
    #[serde(default = "default_scene")]
    pub desk_scene: String, // full / platen / hidden
    #[serde(default = "default_cursor")]
    pub cursor: String,
    #[serde(default = "default_true")]
    pub ink_settle: bool,
    #[serde(default = "default_preset")]
    pub sound_preset: String,
    #[serde(default = "default_volume")]
    pub volume: f32, // 0..=1, default 0.30 (v1.2.0 softer)
    #[serde(default = "default_true")]
    pub key_sound: bool,
    #[serde(default = "default_true")]
    pub bell_sound: bool, // honoured when a bell recording exists
    #[serde(default = "default_perf")]
    pub perf: String, // high / balanced / low / auto
    #[serde(default)]
    pub hud: bool,
    #[serde(default = "default_stiffness")]
    pub spring_stiffness: f32,
    #[serde(default = "default_damping")]
    pub spring_damping: f32,
    #[serde(default)]
    pub press_signature: String,
    #[serde(default = "default_seal")]
    pub press_seal: String, // wax-red / brass / ink-blue
    #[serde(default = "default_ribbon")]
    pub press_ribbon: String,
}

fn default_true() -> bool { true }
fn default_theme_id() -> String { "paper-ink".into() }
fn default_paper_id() -> String { "onionskin".into() }
fn default_paper_w() -> f32 { 720.0 }
fn default_line_h() -> f32 { 1.82 }
fn default_one() -> f32 { 1.0 }
fn default_aging() -> f32 { 0.4 }
fn default_brightness() -> f32 { 0.85 }
fn default_beam() -> f32 { 50.0 }
fn default_direction() -> f32 { 315.0 }
fn default_cols() -> u32 { 3 }
fn default_dust() -> f32 { 6.0 }
fn default_motion() -> String { "full".into() }
fn default_scene() -> String { "full".into() }
fn default_cursor() -> String { "ink-drop".into() }
fn default_preset() -> String { "mechanical".into() }
fn default_volume() -> f32 { 0.30 }
fn default_perf() -> String { "auto".into() }
fn default_stiffness() -> f32 { MOTION.carriage.stiffness }
fn default_damping() -> f32 { MOTION.carriage.damping }
fn default_seal() -> String { "wax-red".into() }
fn default_ribbon() -> String { "deep-green".into() }

impl Default for NocturneConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            theme: default_theme_id(),
            paper: default_paper_id(),
            paper_w: default_paper_w(),
            line_height: default_line_h(),
            color_temp: 0.0,
            fiber: 1.0,
            aging: 0.4,
            lamp_focus: true,
            lamp_carriage: true,
            lamp_desk: false,
            lamp_window: false,
            brightness: default_brightness(),
            beam_deg: default_beam(),
            direction_deg: default_direction(),
            window_cols: default_cols(),
            window_tilt: 12.0,
            dust_rate: default_dust(),
            motion: default_motion(),
            desk_scene: default_scene(),
            cursor: default_cursor(),
            ink_settle: true,
            sound_preset: default_preset(),
            volume: default_volume(),
            key_sound: true,
            bell_sound: true,
            perf: default_perf(),
            hud: false,
            spring_stiffness: default_stiffness(),
            spring_damping: default_damping(),
            press_signature: String::new(),
            press_seal: default_seal(),
            press_ribbon: default_ribbon(),
        }
    }
}

impl NocturneConfig {
    pub fn clamped(mut self) -> Self {
        self.theme = DeskTheme::from_id(&self.theme).id().into();
        self.paper = PaperKind::from_id(&self.paper).id().into();
        self.paper_w = self.paper_w.clamp(600.0, 820.0);
        self.line_height = self.line_height.clamp(1.75, 1.9);
        self.color_temp = self.color_temp.clamp(-1.0, 1.0);
        self.fiber = self.fiber.clamp(0.0, 2.0);
        self.aging = self.aging.clamp(0.0, 2.0);
        self.brightness = self.brightness.clamp(0.2, 1.2);
        self.beam_deg = self.beam_deg.clamp(20.0, 80.0);
        self.direction_deg = self.direction_deg.rem_euclid(360.0);
        self.window_cols = self.window_cols.clamp(1, 6);
        self.window_tilt = self.window_tilt.clamp(-35.0, 35.0);
        self.dust_rate = self.dust_rate.clamp(0.0, 20.0);
        self.motion = MotionTier::from_id(&self.motion).id().into();
        self.desk_scene = DeskScene::from_id(&self.desk_scene).id().into();
        self.cursor = CursorStyle::from_id(&self.cursor).id().into();
        self.sound_preset = SoundPreset::from_id(&self.sound_preset).id().into();
        self.volume = self.volume.clamp(0.0, 1.0);
        self.perf = PerfTier::from_id(&self.perf).id().into();
        self.spring_stiffness = self.spring_stiffness.clamp(80.0, 1200.0);
        self.spring_damping = self.spring_damping.clamp(4.0, 80.0);
        self
    }
    pub fn theme_kind(&self) -> DeskTheme {
        DeskTheme::from_id(&self.theme)
    }
    pub fn paper_kind(&self) -> PaperKind {
        PaperKind::from_id(&self.paper)
    }
    pub fn motion_tier(&self, reduce_motion_a11y: bool, high_contrast: bool) -> MotionTier {
        if high_contrast {
            return MotionTier::Off; // high contrast kills paper/lamp effects
        }
        let base = MotionTier::from_id(&self.motion);
        if reduce_motion_a11y && base == MotionTier::Full {
            MotionTier::Reduced
        } else {
            base
        }
    }
    pub fn lamp_on(&self, lamp: LampKind) -> bool {
        match lamp {
            LampKind::Focus => self.lamp_focus,
            LampKind::Carriage => self.lamp_carriage,
            LampKind::Desk => self.lamp_desk,
            LampKind::Window => self.lamp_window,
        }
    }
    pub fn set_lamp(&mut self, lamp: LampKind, on: bool) {
        match lamp {
            LampKind::Focus => self.lamp_focus = on,
            LampKind::Carriage => self.lamp_carriage = on,
            LampKind::Desk => self.lamp_desk = on,
            LampKind::Window => self.lamp_window = on,
        }
    }
    /// Apply a theme bundle (paper + primary lamp + sound preset).
    pub fn apply_theme_bundle(&mut self, theme: DeskTheme) {
        self.theme = theme.id().into();
        let (paper, lamp, preset) = theme.bundle();
        self.paper = paper.into();
        self.sound_preset = preset.into();
        self.lamp_focus = lamp == "focus";
        self.lamp_carriage = lamp == "focus";
        self.lamp_desk = lamp == "desk";
        self.lamp_window = lamp == "window";
    }
    pub fn export_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn import_json(text: &str) -> Result<Self, String> {
        serde_json::from_str::<NocturneConfig>(text)
            .map(|c| c.clamped())
            .map_err(|e| format!("Studio 配置无效: {e}"))
    }
    pub fn seal_color(&self) -> u32 {
        match self.press_seal.as_str() {
            "brass" => 0xb08d4f,
            "ink-blue" => 0x2c4a7c,
            _ => 0x8e2f2f,
        }
    }
    pub fn ribbon_color(&self) -> u32 {
        match self.press_ribbon.as_str() {
            "oxblood" => 0x571f26,
            "midnight-blue" => 0x1a2a44,
            _ => 0x1e3a2c,
        }
    }
}

/// Contrast-audit pairs for desk themes x papers (S7 full table):
/// chrome text pairs + ink on lit/unlit paper at lamp extremes.
pub fn desk_audit_pairs() -> Vec<(String, Vec<(String, u32, u32)>)> {
    let mut out = Vec::new();
    for theme in DeskTheme::ALL {
        let p = desk_palette(theme);
        let mut pairs = vec![
            ("primary on app".into(), p.text_primary, p.bg_app),
            ("primary on panel".into(), p.text_primary, p.bg_panel),
            ("primary on card".into(), p.text_primary, p.bg_card),
            ("secondary on app".into(), p.text_secondary, p.bg_app),
            ("secondary on card".into(), p.text_secondary, p.bg_card),
            ("muted on app".into(), p.text_muted, p.bg_app),
            ("muted on card".into(), p.text_muted, p.bg_card),
            ("accent on app".into(), p.accent, p.bg_app),
            ("accent on card".into(), p.accent, p.bg_card),
            ("button label on accent".into(), p.bg_app, p.accent),
        ];
        for paper in PaperKind::ALL {
            if paper == PaperKind::None {
                continue;
            }
            let spec = paper_spec(paper);
            pairs.push((format!("ink on {} unlit", paper.id()), spec.ink, spec.base));
            for lamp in LampKind::ALL {
                for illum in [0.0f32, 0.6, 1.2] {
                    pairs.push((
                        format!("ink on {} {} illum {illum}", paper.id(), lamp.id()),
                        spec.ink,
                        lit_paper_base(paper, 0.0, lamp, illum),
                    ));
                }
            }
        }
        out.push((theme.id().to_string(), pairs));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s1_themes_bundles_and_config_roundtrip() {
        let mut cfg = NocturneConfig::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.theme_kind(), DeskTheme::PaperInk);
        cfg.apply_theme_bundle(DeskTheme::MoonlitPoetry);
        assert_eq!(cfg.paper, "ruled");
        assert!(cfg.lamp_window && !cfg.lamp_desk);
        let json = cfg.export_json();
        let back = NocturneConfig::import_json(&json).unwrap();
        assert_eq!(back, cfg.clamped());
        // old layout.json without the field / partial json defaults
        let partial: NocturneConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(partial.volume, 0.30);
        assert!(NocturneConfig::import_json("{nope").is_err());
        // clamping
        let wild = NocturneConfig { paper_w: 5000.0, brightness: 9.0, window_cols: 99, ..Default::default() }.clamped();
        assert_eq!(wild.paper_w, 820.0);
        assert_eq!(wild.brightness, 1.2);
        assert_eq!(wild.window_cols, 6);
    }

    #[test]
    fn s1_motion_tiers() {
        assert_eq!(MotionTier::Full.duration_ms(360), 360);
        assert_eq!(MotionTier::Reduced.duration_ms(360), 120);
        assert_eq!(MotionTier::Off.duration_ms(360), 0);
        assert!(!MotionTier::Reduced.allows_overshoot());
        let cfg = NocturneConfig::default();
        assert_eq!(cfg.motion_tier(true, false), MotionTier::Reduced);
        assert_eq!(cfg.motion_tier(false, true), MotionTier::Off);
    }

    #[test]
    fn s2_papers_deterministic_fibers_and_vignette() {
        for paper in PaperKind::ALL {
            let spec = paper_spec(paper);
            let ratio = crate::a11y::contrast_ratio(spec.ink, spec.base);
            assert!(ratio >= 4.5, "{} ink contrast {ratio:.2}", paper.id());
        }
        let a = paper_fibers(PaperKind::Cotton, 1.0, 900);
        let b = paper_fibers(PaperKind::Cotton, 1.0, 900);
        assert_eq!(a, b, "same seed same paper");
        assert!(!a.is_empty() && a.len() <= 900);
        assert!(paper_fibers(PaperKind::None, 1.0, 900).is_empty());
        assert!(paper_fibers(PaperKind::Cotton, 0.0, 900).is_empty());
        assert_eq!(paper_fibers(PaperKind::Cotton, 1.0, 10).len(), 10);
        assert!(vignette_alpha(1.0, 1.0) <= 0.30);
        assert_eq!(vignette_alpha(0.0, 1.0), 0.0);
        assert_ne!(paper_base_tinted(PaperKind::Cotton, 1.0), paper_base_tinted(PaperKind::Cotton, -1.0));
    }

    #[test]
    fn s3_lamps_contrast_floor_at_extremes() {
        for (theme, pairs) in desk_audit_pairs() {
            for (label, fg, bg) in pairs {
                let ratio = crate::a11y::contrast_ratio(fg, bg);
                assert!(ratio >= 4.5, "{theme} {label} only {ratio:.2}:1");
            }
        }
        assert!(illumination(0.5, 1.0, 1.0) > illumination(1.5, 1.0, 1.0));
        assert_eq!(illumination(0.5, 0.0, 1.0), 0.0);
        // window panes: mullion darker than pane centre, cols clamp
        assert!(window_pane_mask(0.0, 0.5, 3, 0.0) < window_pane_mask(1.0 / 6.0, 0.5, 3, 0.0));
        assert!(window_pane_mask(0.5, 0.5, 99, 90.0) >= 0.0);
        assert!(dust_motes(20.0, 1.0, 50).len() <= 50);
        assert!(dust_motes(0.0, 1.0, 50).is_empty());
    }

    #[test]
    fn s4_carriage_mechanics_and_merge_policy() {
        assert_eq!(feedback_mode(100, 1), FeedbackMode::Full);
        assert_eq!(feedback_mode(50, 1), FeedbackMode::Beat);
        assert_eq!(feedback_mode(10, 1), FeedbackMode::PositionOnly);
        assert_eq!(feedback_mode(500, 40), FeedbackMode::PositionOnly);
        // carriage overshoot budget <=1.5% (allow small numeric slack)
        let over = spring_overshoot(MOTION.carriage);
        assert!(over <= 0.02, "carriage overshoot {over:.3}");
        let mut c = Carriage::new(20);
        let mut bells = 0;
        for _ in 0..20 {
            if c.type_char(FeedbackMode::Full) {
                bells += 1;
            }
        }
        assert_eq!(c.column, 20);
        assert_eq!(bells, 1, "margin bell once per line");
        c.backspace();
        assert_eq!(c.column, 19);
        c.carriage_return();
        assert_eq!(c.column, 0);
        assert_eq!(c.platen.target, 1.0);
        c.tab(4);
        assert_eq!(c.column, 4);
        assert!(c.pan() >= -0.6 && c.pan() <= 0.6);
        for _ in 0..240 {
            c.step(1.0 / 60.0);
        }
        assert!(c.carriage.settled());
        assert_eq!(clip_scroll(1.4, false, 0.0).0, 1.0);
        assert_eq!(clip_scroll(0.5, false, 99.0).1, 0.0, "no tilt when not dragging");
    }

    #[test]
    fn s5_ink_and_sound_decisions() {
        assert_eq!(ink_drop_bob(0.0, MotionTier::Off, true).0, 0.0);
        assert!(ink_drop_bob(0.45, MotionTier::Full, true).0.abs() > 0.5);
        assert!(ink_settle_alpha(0.0) < ink_settle_alpha(420.0));
        assert_eq!(ink_settle_alpha(9999.0), 1.0);
        // silent-by-design events have no clip
        for e in [SoundEvent::MarginBell, SoundEvent::Tab, SoundEvent::RatchetUp] {
            assert!(e.clip_stem(0).is_none());
        }
        let base = |key: &str, ime: ImePhase| {
            decide_sound(key, ime, 120, 1, 10, 72, 42, SoundPreset::Mechanical, 0.35, true)
        };
        assert_eq!(base("a", ImePhase::None).event, Some(SoundEvent::Key));
        assert_eq!(base("enter", ImePhase::None).event, Some(SoundEvent::Return));
        assert_eq!(base("tab", ImePhase::None).event, None);
        assert_eq!(base("a", ImePhase::Composing).event, Some(SoundEvent::ImeCompose));
        assert_eq!(base("a", ImePhase::Commit).event, Some(SoundEvent::ImeCommit));
        assert_eq!(base("space", ImePhase::SpaceSelect).event, None, "space-select must not double");
        assert_eq!(base("escape", ImePhase::Cancel).event, None);
        // fast typing merges, muted is silent, key-sound toggle honoured
        assert_eq!(decide_sound("a", ImePhase::None, 10, 1, 0, 72, 1, SoundPreset::Mechanical, 0.35, true).event, None);
        assert_eq!(decide_sound("a", ImePhase::None, 120, 1, 0, 72, 1, SoundPreset::Muted, 0.35, true).event, None);
        assert_eq!(decide_sound("a", ImePhase::None, 120, 1, 0, 72, 1, SoundPreset::Mechanical, 0.35, false).event, None);
        // registry: bundled sources are real recordings with licences
        assert!(SOUND_REGISTRY.iter().any(|s| s.bundled && s.licence.contains("CC BY")));
        assert!(SOUND_REGISTRY.iter().filter(|s| !s.bundled).all(|s| !s.note.is_empty()));
    }

    #[test]
    fn s6_folio_svg_escapes_and_wraps() {
        let f = Folio {
            title: "雾<港>".into(),
            body: "第一行\n第二行".into(),
            signature: "林晚舟".into(),
            paper: PaperKind::Parchment,
            seal_color: 0x8e2f2f,
            ribbon_color: 0x1e3a2c,
            stamp_scale: 1.0,
        };
        let svg = folio_svg(&f);
        assert!(svg.contains("雾&lt;港&gt;"));
        assert!(svg.contains("<svg"));
        assert_eq!(wrap_chars("一二三四五", 2).len(), 3);
    }

    #[test]
    fn s7_perf_tiers_downgrade_and_latency() {
        assert_eq!(PerfTier::Low.budget().0, 0);
        let mut fs = FrameStats::new(PerfTier::Auto);
        let mut msg = None;
        for _ in 0..60 {
            msg = fs.record(25.0, true).or(msg);
        }
        assert_eq!(fs.effective, PerfTier::Low);
        assert!(msg.is_some() && !fs.downgrade_log.is_empty());
        assert!(fs.fps() < 45.0);
        let mut lat = LatencyStats::default();
        for ms in [4.0, 6.0, 8.0, 15.0] {
            lat.record(ms);
        }
        assert!(lat.within_budget());
        lat.record(80.0);
        lat.record(90.0);
        assert!(!lat.within_budget() || lat.p95() > 16.0);
    }

    #[test]
    fn v120_body_contrast_and_material_tokens() {
        // Body ink >= 7:1 on every paper at lamp/temp extremes.
        for paper in PaperKind::ALL {
            if paper == PaperKind::None { continue; }
            let spec = paper_spec(paper);
            for lamp in LampKind::ALL {
                for illum in [0.0f32, 0.6, 1.2] {
                    for temp in [-1.0f32, 0.0, 1.0] {
                        let bg = lit_paper_base(paper, temp, lamp, illum);
                        let ratio = crate::a11y::contrast_ratio(spec.ink, bg);
                        assert!(ratio >= 7.0,
                            "{} {:?} illum {illum} temp {temp}: {ratio:.2}",
                            paper.id(), lamp);
                    }
                }
            }
            // micro-texture only: fibre alpha stays faint
            assert!(paper_fibers(paper, 2.0, 900).iter().all(|f| f.alpha <= 0.10));
        }
        assert!(vignette_alpha(2.0, 1.0) <= 0.14);
        // matte metal: brass token never a bright gold highlight
        for theme in DeskTheme::ALL {
            let p = desk_palette(theme);
            assert!(p.brass <= 0x9a8560, "{theme:?} brass {:#x} too bright", p.brass);
        }
        // telegraph preset migrated/renamed, gain restrained
        assert_eq!(SoundPreset::from_id("telegraph"), SoundPreset::Clear);
        assert_eq!(SoundPreset::Clear.id(), "clear");
        assert!(SoundPreset::Clear.gain_scale() <= 1.0);
        assert!(!SoundPreset::Clear.label().contains("电报"));
        // reading column clamp + softer defaults
        let cfg = NocturneConfig::default();
        assert_eq!(cfg.paper_w, 720.0);
        assert_eq!(cfg.volume, 0.30);
        assert_eq!(NocturneConfig { paper_w: 100.0, ..Default::default() }
            .clamped().paper_w, 600.0);
    }
}
