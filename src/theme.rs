//! Design tokens translated from UI_SPEC.md CSS variables into Rust constants.
//! No hardcoded colors in business components: everything goes through `Tokens`.

use gpui::{Hsla, rgb};
use std::sync::atomic::{AtomicU32, Ordering};

/// v2.0.0 whole-UI font scale (a11y ui_scale 0.8..=2.0),
/// stored as milli-units. Set once per render from settings;
/// every `text_size` token call site goes through
/// `scaled_text`, so the scale finally covers the whole UI
/// (v1.x only scaled the Professional page). Editor body size
/// is an independent setting and does not use these tokens.
static UI_SCALE_MILLI: AtomicU32 = AtomicU32::new(1000);
pub fn set_ui_scale(scale: f32) {
    UI_SCALE_MILLI.store((scale.clamp(0.8, 2.0) * 1000.0) as u32, Ordering::Relaxed);
}
pub fn ui_scale() -> f32 {
    UI_SCALE_MILLI.load(Ordering::Relaxed) as f32 / 1000.0
}
pub fn scaled_text(base: f32) -> f32 {
    // v3.0.0: density-linked, 11.5px floor, half-steps kept.
    crate::v3::scaled_text_px(base, ui_scale(), density())
}
pub fn density() -> crate::v2::Density {
    match DENSITY.load(Ordering::Relaxed) {
        1 => crate::v2::Density::Standard,
        2 => crate::v2::Density::Compact,
        _ => crate::v2::Density::Comfort,
    }
}

/// v2.0.0 density (0 comfort / 1 standard / 2 compact),
/// lists and cards only.
static DENSITY: AtomicU32 = AtomicU32::new(0);
pub fn set_density(d: crate::v2::Density) {
    DENSITY.store(match d {
        crate::v2::Density::Comfort => 0,
        crate::v2::Density::Standard => 1,
        crate::v2::Density::Compact => 2,
    }, Ordering::Relaxed);
}
/// v3.4.0 unified surface texture state (0 clean / 1 standard
/// / 2 rich + high-contrast flag), synced once per render like
/// ui_scale/density so stateless shared components (`card`,
/// floating surfaces) resolve the same SurfaceSpec without
/// changing hundreds of call-site signatures.
static TEXTURE: AtomicU32 = AtomicU32::new(1);
static HIGH_CONTRAST: AtomicU32 = AtomicU32::new(0);
pub fn set_texture(level: crate::v3::TextureLevel, high_contrast: bool) {
    TEXTURE.store(match level {
        crate::v3::TextureLevel::Clean => 0,
        crate::v3::TextureLevel::Standard => 1,
        crate::v3::TextureLevel::Rich => 2,
    }, Ordering::Relaxed);
    HIGH_CONTRAST.store(high_contrast as u32, Ordering::Relaxed);
}
pub fn texture_level() -> crate::v3::TextureLevel {
    match TEXTURE.load(Ordering::Relaxed) {
        0 => crate::v3::TextureLevel::Clean,
        2 => crate::v3::TextureLevel::Rich,
        _ => crate::v3::TextureLevel::Standard,
    }
}
pub fn surface(kind: crate::v3::SurfaceKind) -> crate::v3::SurfaceSpec {
    crate::v3::surface_spec(
        texture_level(),
        HIGH_CONTRAST.load(Ordering::Relaxed) != 0,
        kind,
    )
}

pub fn density_metrics() -> (f32, f32, f32, f32) {
    match DENSITY.load(Ordering::Relaxed) {
        1 => crate::v2::Density::Standard.metrics(),
        2 => crate::v2::Density::Compact.metrics(),
        _ => crate::v2::Density::Comfort.metrics(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Dark,
    Light,
}

#[derive(Clone, Copy)]
pub struct Tokens {
    pub bg_app: Hsla,
    pub bg_sidebar: Hsla,
    pub bg_panel: Hsla,
    pub bg_card: Hsla,
    pub bg_hover: Hsla,
    pub border: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub green: Hsla,
    pub amber: Hsla,
    pub red: Hsla,
    pub blue: Hsla,
    pub gray: Hsla,
}

impl Tokens {
    pub fn dark() -> Self {
        Self {
            bg_app: rgb(0x17191f).into(),
            bg_sidebar: rgb(0x1c1f27).into(),
            bg_panel: rgb(0x20232b).into(),
            bg_card: rgb(0x272b35).into(),
            bg_hover: rgb(0x303541).into(),
            border: rgb(0x343945).into(),
            text_primary: rgb(0xe5e7eb).into(),
            text_secondary: rgb(0xa0a6b4).into(),
            text_muted: rgb(0x8b93a5).into(),
            accent: rgb(0x9288e8).into(),
            green: rgb(0x4cc38a).into(),
            amber: rgb(0xe0a458).into(),
            red: rgb(0xe5534b).into(),
            blue: rgb(0x5b9bd5).into(),
            gray: rgb(0x8b93a5).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_app: rgb(0xf4f5f7).into(),
            bg_sidebar: rgb(0xeceef2).into(),
            bg_panel: rgb(0xffffff).into(),
            bg_card: rgb(0xf8f9fb).into(),
            bg_hover: rgb(0xe9ebf0).into(),
            border: rgb(0xdfe2e8).into(),
            text_primary: rgb(0x20232b).into(),
            text_secondary: rgb(0x4c5361).into(),
            text_muted: rgb(0x646c7a).into(),
            accent: rgb(0x695bd4).into(),
            green: rgb(0x2e9e62).into(),
            amber: rgb(0xb97a1e).into(),
            red: rgb(0xd23c31).into(),
            blue: rgb(0x2f6fb4).into(),
            gray: rgb(0x646c7a).into(),
        }
    }

    /// v1.0 R-37 high-contrast variants: pure black/white grounds,
    /// no decorative translucency, every text colour ≥ 7:1.
    pub fn high_contrast(kind: ThemeKind) -> Self {
        match kind {
            ThemeKind::Dark => Self {
                bg_app: rgb(0x000000).into(),
                bg_sidebar: rgb(0x0a0a0a).into(),
                bg_panel: rgb(0x111111).into(),
                bg_card: rgb(0x1a1a1a).into(),
                bg_hover: rgb(0x2a2a2a).into(),
                border: rgb(0x8a8a8a).into(),
                text_primary: rgb(0xffffff).into(),
                text_secondary: rgb(0xe8e8e8).into(),
                text_muted: rgb(0xc8c8c8).into(),
                accent: rgb(0xbdb2ff).into(),
                green: rgb(0x7ee2a8).into(),
                amber: rgb(0xffc46b).into(),
                red: rgb(0xff8a80).into(),
                blue: rgb(0x8ec5ff).into(),
                gray: rgb(0xc8c8c8).into(),
            },
            ThemeKind::Light => Self {
                bg_app: rgb(0xffffff).into(),
                bg_sidebar: rgb(0xf2f2f2).into(),
                bg_panel: rgb(0xffffff).into(),
                bg_card: rgb(0xf7f7f7).into(),
                bg_hover: rgb(0xe6e6e6).into(),
                border: rgb(0x595959).into(),
                text_primary: rgb(0x000000).into(),
                text_secondary: rgb(0x1a1a1a).into(),
                text_muted: rgb(0x333333).into(),
                accent: rgb(0x3d2bb3).into(),
                green: rgb(0x146c2e).into(),
                amber: rgb(0x7a4d00).into(),
                red: rgb(0xa50e0e).into(),
                blue: rgb(0x0b4f8a).into(),
                gray: rgb(0x333333).into(),
            },
        }
    }

    /// v1.1.0 Nocturne Desk theme tokens (S1).
    pub fn desk(theme: crate::nocturne::DeskTheme) -> Self {
        let p = crate::nocturne::desk_palette(theme);
        Self {
            bg_app: rgb(p.bg_app).into(), bg_sidebar: rgb(p.bg_sidebar).into(),
            bg_panel: rgb(p.bg_panel).into(), bg_card: rgb(p.bg_card).into(),
            bg_hover: rgb(p.bg_hover).into(), border: rgb(p.border).into(),
            text_primary: rgb(p.text_primary).into(),
            text_secondary: rgb(p.text_secondary).into(),
            text_muted: rgb(p.text_muted).into(), accent: rgb(p.accent).into(),
            green: rgb(p.green).into(), amber: rgb(p.amber).into(),
            red: rgb(p.red).into(), blue: rgb(p.blue).into(), gray: rgb(p.gray).into(),
        }
    }

    pub fn of(kind: ThemeKind) -> Self {
        // v2.0.0: modern theme retired; legacy kinds map onto
        // the converged appearances.
        match kind {
            ThemeKind::Dark => Self::desk(crate::nocturne::DeskTheme::MidnightStudy),
            ThemeKind::Light => Self::day_study(),
        }
    }

    /// v2.0.0 default appearance: 日间书房 (paper/wood/metal/ink).
    pub fn day_study() -> Self {
        let p = &crate::v2::DAY_PALETTE;
        Self {
            bg_app: rgb(p.bg_app).into(), bg_sidebar: rgb(p.bg_sidebar).into(),
            bg_panel: rgb(p.bg_panel).into(), bg_card: rgb(p.bg_card).into(),
            bg_hover: rgb(p.bg_hover).into(), border: rgb(p.border).into(),
            text_primary: rgb(p.text_primary).into(),
            text_secondary: rgb(p.text_secondary).into(),
            text_muted: rgb(p.text_muted).into(), accent: rgb(p.accent).into(),
            green: rgb(p.green).into(), amber: rgb(p.amber).into(),
            red: rgb(p.red).into(), blue: rgb(p.blue).into(),
            gray: rgb(p.gray).into(),
        }
    }

    pub fn appearance(a: crate::v2::Appearance) -> Self {
        match a {
            crate::v2::Appearance::DayStudy => Self::day_study(),
            crate::v2::Appearance::NightStudy => {
                Self::desk(crate::nocturne::DeskTheme::MidnightStudy)
            }
            crate::v2::Appearance::HighContrast => {
                Self::high_contrast(ThemeKind::Dark)
            }
        }
    }
}

/// Layout sizes from UI_SPEC 2.2 / 2.3 (px).
pub mod layout {
    pub const ACTIVITY_BAR_W: f32 = 60.0;
    pub const EXPLORER_W: f32 = 232.0;
    pub const INSPECTOR_W: f32 = 272.0;
    pub const STATUS_BAR_H: f32 = 30.0;
    pub const TAB_BAR_H: f32 = 38.0;
}

/// 4px spacing grid.
#[allow(dead_code)]
pub mod space {
    pub const S1: f32 = 4.0;
    pub const S2: f32 = 8.0;
    pub const S3: f32 = 12.0;
    pub const S4: f32 = 16.0;
    pub const S5: f32 = 20.0;
    pub const S6: f32 = 24.0;
    pub const S7: f32 = 32.0;
}

#[allow(dead_code)]
pub mod radius {
    // v3.0.0 modern radius scale (src/v3.rs is the source).
    pub const SM: f32 = crate::v3::radius::SM;
    pub const MD: f32 = crate::v3::radius::MD;
    pub const LG: f32 = crate::v3::radius::LG;
    pub const XL: f32 = crate::v3::radius::XL;
}

pub mod text_size {
    // v3.0.0: one step up, comfort default (src/v3.rs).
    pub const XS: f32 = crate::v3::type_scale::XS;
    pub const SM: f32 = crate::v3::type_scale::SM;
    pub const BASE: f32 = crate::v3::type_scale::BASE;
    pub const LG: f32 = crate::v3::type_scale::LG;
    pub const XL: f32 = crate::v3::type_scale::XL;
    pub const EDITOR: f32 = crate::v3::type_scale::EDITOR;
}

/// Font stacks from UI_SPEC 2.3/2.4. GPUI falls back to system fonts when a
/// named family is not installed; README lists the recommended packages.
#[allow(dead_code)]
pub mod font {
    pub const UI: &str = "Inter";
    pub const UI_CJK: &str = "Noto Sans SC";
    pub const EDITOR: &str = "Source Serif 4";
    pub const EDITOR_CJK: &str = "Noto Serif SC";
    pub const MONO: &str = "JetBrains Mono";
}

/// v1.0 R-37 contrast-audit pairs: (theme, [(label, fg, bg)]).
/// Mirrors the token values above; `a11y::audit_palette` computes
/// WCAG ratios and tests assert every pair ≥ 4.5:1. Keep in sync
/// when tokens change — the audit test is the guard.
pub fn audit_pairs() -> Vec<(&'static str, Vec<(&'static str, u32, u32)>)> {
    // v2.0.0: modern dark/light retired; audit covers the
    // converged appearances (day / night via desk / high contrast).
    let day = crate::v2::day_audit_pairs();
    let hc_dark = vec![
        ("primary on app", 0xffffff, 0x000000),
        ("secondary on card", 0xe8e8e8, 0x1a1a1a),
        ("muted on card", 0xc8c8c8, 0x1a1a1a),
        ("accent on app", 0xbdb2ff, 0x000000),
    ];
    let hc_light = vec![
        ("primary on app", 0x000000, 0xffffff),
        ("secondary on card", 0x1a1a1a, 0xf7f7f7),
        ("muted on card", 0x333333, 0xf7f7f7),
        ("accent on app", 0x3d2bb3, 0xffffff),
    ];
    let mut out: Vec<(&'static str, Vec<(&'static str, u32, u32)>)> = vec![
        ("day-study 日间书房", day),
        ("high-contrast dark", hc_dark), ("high-contrast light", hc_light)];
    // v1.1.0: desk themes x papers (labels leaked once, bounded set)
    for (theme, pairs) in crate::nocturne::desk_audit_pairs() {
        let theme: &'static str = Box::leak(theme.into_boxed_str());
        let pairs = pairs.into_iter().map(|(label, fg, bg)| {
            (Box::leak(label.into_boxed_str()) as &'static str, fg, bg)
        }).collect();
        out.push((theme, pairs));
    }
    out
}
