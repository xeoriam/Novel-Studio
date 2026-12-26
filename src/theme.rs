//! Design tokens translated from UI_SPEC.md CSS variables into Rust constants.
//! No hardcoded colors in business components: everything goes through `Tokens`.

use gpui::{Hsla, rgb};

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
        match kind {
            ThemeKind::Dark => Self::dark(),
            ThemeKind::Light => Self::light(),
        }
    }
}

/// Layout sizes from UI_SPEC 2.2 / 2.3 (px).
pub mod layout {
    pub const ACTIVITY_BAR_W: f32 = 52.0;
    pub const EXPLORER_W: f32 = 220.0;
    pub const INSPECTOR_W: f32 = 260.0;
    pub const STATUS_BAR_H: f32 = 26.0;
    pub const TAB_BAR_H: f32 = 34.0;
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
}

pub mod radius {
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 6.0;
    pub const LG: f32 = 9.0;
}

pub mod text_size {
    pub const XS: f32 = 11.0;
    pub const SM: f32 = 12.0;
    pub const BASE: f32 = 13.0;
    pub const LG: f32 = 15.0;
    pub const XL: f32 = 18.0;
    pub const EDITOR: f32 = 16.0;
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
    let dark = vec![
        ("primary on app", 0xe5e7eb, 0x17191f),
        ("primary on panel", 0xe5e7eb, 0x20232b),
        ("primary on card", 0xe5e7eb, 0x272b35),
        ("secondary on app", 0xa0a6b4, 0x17191f),
        ("secondary on card", 0xa0a6b4, 0x272b35),
        ("muted on app", 0x8b93a5, 0x17191f),
        ("muted on card", 0x8b93a5, 0x272b35),
        ("accent on app", 0x9288e8, 0x17191f),
        ("accent on card", 0x9288e8, 0x272b35),
    ];
    let light = vec![
        ("primary on app", 0x20232b, 0xf4f5f7),
        ("primary on panel", 0x20232b, 0xffffff),
        ("primary on card", 0x20232b, 0xf8f9fb),
        ("secondary on app", 0x4c5361, 0xf4f5f7),
        ("secondary on card", 0x4c5361, 0xf8f9fb),
        ("muted on app", 0x646c7a, 0xf4f5f7),
        ("muted on card", 0x646c7a, 0xf8f9fb),
        ("accent on app", 0x695bd4, 0xf4f5f7),
        ("accent on card", 0x695bd4, 0xf8f9fb),
    ];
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
        ("dark", dark), ("light", light),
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
