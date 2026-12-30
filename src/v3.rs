//! v3.0.0 logic layer (docs/V3.0.0-工程指导.md).
//!
//! Font scale up one step with an 11.5px floor, density-linked
//! type, modern visual tokens (radius/shadow/motion), and the
//! three texture elements (micro grain/fibre, layered shadow,
//! edge thickness) at clean/standard/rich strength. Pure and
//! testable; persisted preference is layout.json `texture` only.
//! Material division is unchanged: paper = content, wood/modern
//! dark material = container, matte metal = structure, ink = text.

use crate::v2::Density;

// ---------------------------------------------------------- typography

/// Smallest functional text anywhere (v3.0: the 8px activity-bar
/// label and friends are gone; this floor is enforced in
/// `theme::scaled_text` for every density/scale combination).
pub const MIN_TEXT_PX: f32 = 11.5;

/// Type scale at 100% UI scale, comfort density. Hierarchy is
/// carried by weight (600/500/400) and ink concentration, so the
/// size steps stay narrow.
pub mod type_scale {
    pub const XS: f32 = 12.0; // small labels (was 11; 8px labels dead)
    pub const SM: f32 = 13.5; // secondary text (was 12)
    pub const BASE: f32 = 14.5; // UI body (was 13)
    pub const LG: f32 = 17.0; // sub-headings (was 15)
    pub const XL: f32 = 20.0; // page titles (was 18)
    pub const EDITOR: f32 = 17.0; // manuscript body, >= 16 (was 16)
    #[allow(dead_code)]
    pub const EDITOR_LINE_H: f32 = 1.8;
}

/// Font weights for the four hierarchy levels.
#[allow(dead_code)]
pub mod weight {
    pub const TITLE: f32 = 600.0;
    pub const EMPHASIS: f32 = 500.0;
    pub const BODY: f32 = 400.0;
}

/// Density is linked to type size (v3.0): comfort is the default
/// and the largest; standard/compact step down slightly but the
/// 11.5px floor still holds. Manuscript body size never follows
/// density — the writing surface stays stable.
pub fn density_font_factor(d: Density) -> f32 {
    match d {
        Density::Comfort => 1.0,
        Density::Standard => 0.96,
        Density::Compact => 0.92,
    }
}

/// Effective UI text size: base step x user UI scale (80–200%,
/// preference preserved) x density factor, floored at 11.5px.
/// No rounding, so the 13.5/14.5 half-steps survive.
pub fn scaled_text_px(base: f32, ui_scale: f32, density: Density) -> f32 {
    let scale = ui_scale.clamp(0.8, 2.0);
    (base * scale * density_font_factor(density)).max(MIN_TEXT_PX)
}

/// Canvas (graph/board) label size under view zoom: zoom is a
/// view transform, but labels still respect the floor.
pub fn canvas_label_px(base: f32, zoom: f32) -> f32 {
    (base * zoom.clamp(0.5, 2.0)).clamp(MIN_TEXT_PX, 20.0)
}

// ---------------------------------------------------------- modern tokens

/// Radius scale (modern 8–12px edges; was 4/6/9).
pub mod radius {
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 9.0;
    pub const LG: f32 = 12.0;
    pub const XL: f32 = 16.0;
}

/// Layered-shadow levels: card < floating < drag. GPUI shadow
/// helpers map 1:1 (shadow_sm/md/lg); high contrast uses none.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShadowLevel {
    None,
    Card,
    Floating,
    Drag,
}

#[allow(dead_code)]
pub fn shadow_level(high_contrast: bool, floating: bool, dragging: bool) -> ShadowLevel {
    if high_contrast {
        ShadowLevel::None
    } else if dragging {
        ShadowLevel::Drag
    } else if floating {
        ShadowLevel::Floating
    } else {
        ShadowLevel::Card
    }
}

/// Modern motion: fast-in slow-out, 150–250ms for panels;
/// micro stays <=120ms, ceremony (mechanical ritual) <=400ms.
/// Reduced/off tiers clamp through nocturne::MotionTier as before.
#[allow(dead_code)]
pub mod motion {
    pub const MICRO_MS: u32 = 110;
    pub const PANEL_MS: u32 = 200;
    pub const FLOATING_MS: u32 = 170;
    pub const CEREMONY_MS: u32 = 380;
    /// Cubic-bezier control points (fast-in, slow-out).
    pub const EASE: (f32, f32, f32, f32) = (0.22, 0.61, 0.21, 1.0);
    pub fn within_budget(ms: u32, kind: &str) -> bool {
        match kind {
            "micro" => ms <= 120,
            "panel" | "floating" => (150..=250).contains(&ms),
            "ceremony" => ms <= 400,
            _ => false,
        }
    }
    /// Eased progress for t in 0..=1 (cubic ease-out approx of
    /// EASE; monotonic, exact endpoints).
    pub fn ease_out(t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }
}

// ---------------------------------------------------------- texture

/// Texture strength: clean / standard (default) / rich.
/// Persisted as layout.json `texture`; absent/unknown = standard,
/// so old configs migrate without dropping paper/lamp/sound/
/// font/density preferences. High contrast forces texture off
/// at render time; the stored choice is kept and restored.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextureLevel {
    Clean,
    #[default]
    Standard,
    Rich,
}

impl TextureLevel {
    #[allow(dead_code)]
    pub const ALL: [TextureLevel; 3] = [
        TextureLevel::Clean,
        TextureLevel::Standard,
        TextureLevel::Rich,
    ];
    pub fn from_id(s: &str) -> TextureLevel {
        match s {
            "clean" => TextureLevel::Clean,
            "rich" => TextureLevel::Rich,
            _ => TextureLevel::Standard, // "", "standard", junk, old configs
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            TextureLevel::Clean => "clean",
            TextureLevel::Standard => "standard",
            TextureLevel::Rich => "rich",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TextureLevel::Clean => "素净",
            TextureLevel::Standard => "标准",
            TextureLevel::Rich => "浓郁",
        }
    }
    pub fn next(self) -> TextureLevel {
        match self {
            TextureLevel::Clean => TextureLevel::Standard,
            TextureLevel::Standard => TextureLevel::Rich,
            TextureLevel::Rich => TextureLevel::Clean,
        }
    }
    /// Container grain strength (sidebar/card surfaces): the
    /// visible texture lives on containers and paper edges.
    pub fn container_strength(self) -> f32 {
        match self {
            TextureLevel::Clean => 0.15,
            TextureLevel::Standard => 0.55,
            TextureLevel::Rich => 1.0,
        }
    }
    /// Paper-fibre multiplier for the manuscript surface. The
    /// body area has a hard cap: never above 0.6x the standard
    /// container strength, so rich texture cannot press on
    /// reading text (ink/paper >= 7:1 audit unchanged).
    pub fn body_fiber_factor(self) -> f32 {
        match self {
            TextureLevel::Clean => 0.25,
            TextureLevel::Standard => 0.6,
            TextureLevel::Rich => 0.6, // capped: rich adds to edges/containers only
        }
    }
    /// 1px top highlight (edge thickness element).
    pub fn edge_highlight_alpha(self) -> f32 {
        match self {
            TextureLevel::Clean => 0.10,
            TextureLevel::Standard => 0.22,
            TextureLevel::Rich => 0.34,
        }
    }
    /// Effective level at render time: high contrast kills
    /// texture (existing behaviour), choice itself is preserved.
    pub fn effective(self, high_contrast: bool) -> Option<TextureLevel> {
        if high_contrast { None } else { Some(self) }
    }
}

/// One deterministic container-grain speck in unit coordinates.
/// Same seed = same grain every launch (procedural, cached
/// semantics; count capped so texture cost is bounded).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrainSpeck {
    pub x: f32,
    pub y: f32,
    pub len: f32,
    pub angle: f32,
    pub alpha: f32,
    pub dark: bool,
}

pub const GRAIN_CAP: usize = 420;

pub fn container_grain(level: TextureLevel, seed: u64) -> Vec<GrainSpeck> {
    let strength = level.container_strength();
    let count = ((GRAIN_CAP as f32) * strength) as usize;
    let mut state = seed ^ 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        // xorshift64* — deterministic, no per-frame randomness.
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    };
    let mut unit = move || (next() >> 40) as f32 / (1u64 << 24) as f32;
    (0..count)
        .map(|i| GrainSpeck {
            x: unit(),
            y: unit(),
            // short wood-grain-ish strokes, mostly horizontal
            len: 0.01 + unit() * 0.05,
            angle: (unit() - 0.5) * 0.35,
            alpha: (0.04 + unit() * 0.10) * strength,
            dark: i % 3 != 0,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_scale_up_one_step_and_floor() {
        assert_eq!(type_scale::BASE, 14.5);
        assert_eq!(type_scale::SM, 13.5);
        assert!(type_scale::XS >= MIN_TEXT_PX);
        assert!(type_scale::EDITOR >= 16.0);
        // floor holds at smallest scale + compact density
        for base in [type_scale::XS, type_scale::SM, type_scale::BASE] {
            assert!(scaled_text_px(base, 0.8, Density::Compact) >= MIN_TEXT_PX);
        }
        // half-steps survive at 100% comfort (no rounding)
        assert_eq!(scaled_text_px(type_scale::BASE, 1.0, Density::Comfort), 14.5);
        assert_eq!(scaled_text_px(type_scale::SM, 1.0, Density::Comfort), 13.5);
        // user scale preference still multiplies through
        assert_eq!(scaled_text_px(type_scale::BASE, 2.0, Density::Comfort), 29.0);
    }

    #[test]
    fn density_linked_to_type_comfort_default_largest() {
        assert_eq!(Density::from_id(""), Density::Comfort);
        let c = scaled_text_px(type_scale::BASE, 1.0, Density::Comfort);
        let s = scaled_text_px(type_scale::BASE, 1.0, Density::Standard);
        let k = scaled_text_px(type_scale::BASE, 1.0, Density::Compact);
        assert!(c > s && s > k);
        // comfort click target / row height >= 32
        assert!(Density::Comfort.metrics().3 >= 32.0);
        // canvas labels respect the floor under zoom-out
        assert_eq!(canvas_label_px(type_scale::XS, 0.5), MIN_TEXT_PX);
        assert!(canvas_label_px(type_scale::SM, 2.0) <= 20.0);
    }

    #[test]
    fn texture_levels_default_standard_and_body_cap() {
        assert_eq!(TextureLevel::from_id(""), TextureLevel::Standard);
        assert_eq!(TextureLevel::from_id("junk"), TextureLevel::Standard);
        assert_eq!(TextureLevel::default(), TextureLevel::Standard);
        assert_eq!(TextureLevel::from_id("clean"), TextureLevel::Clean);
        assert_eq!(TextureLevel::from_id("rich"), TextureLevel::Rich);
        // rich never presses harder on body text than standard
        assert_eq!(
            TextureLevel::Rich.body_fiber_factor(),
            TextureLevel::Standard.body_fiber_factor()
        );
        assert!(TextureLevel::Rich.body_fiber_factor() <= 0.6);
        assert!(
            TextureLevel::Rich.container_strength()
                > TextureLevel::Standard.container_strength()
        );
        // high contrast: off at render, choice preserved
        assert_eq!(TextureLevel::Rich.effective(true), None);
        assert_eq!(TextureLevel::Rich.effective(false), Some(TextureLevel::Rich));
        assert_eq!(TextureLevel::Standard.next(), TextureLevel::Rich);
    }

    #[test]
    fn grain_deterministic_and_capped() {
        let a = container_grain(TextureLevel::Standard, 7);
        let b = container_grain(TextureLevel::Standard, 7);
        assert_eq!(a, b);
        assert!(!a.is_empty() && a.len() <= GRAIN_CAP);
        assert!(
            container_grain(TextureLevel::Rich, 7).len()
                > container_grain(TextureLevel::Clean, 7).len()
        );
        for g in &a {
            assert!((0.0..=1.0).contains(&g.x) && (0.0..=1.0).contains(&g.y));
            assert!(g.alpha <= 0.14);
        }
    }

    #[test]
    fn modern_tokens_radius_shadow_motion() {
        assert!(radius::MD >= 8.0 && radius::LG <= 12.0);
        assert_eq!(shadow_level(true, true, true), ShadowLevel::None);
        assert_eq!(shadow_level(false, false, false), ShadowLevel::Card);
        assert_eq!(shadow_level(false, true, false), ShadowLevel::Floating);
        assert_eq!(shadow_level(false, true, true), ShadowLevel::Drag);
        assert!(motion::within_budget(motion::PANEL_MS, "panel"));
        assert!(motion::within_budget(motion::MICRO_MS, "micro"));
        assert_eq!(motion::ease_out(0.0), 0.0);
        assert_eq!(motion::ease_out(1.0), 1.0);
        assert!(motion::ease_out(0.5) > 0.5); // fast-in, slow-out
    }
}
