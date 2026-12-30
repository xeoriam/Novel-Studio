//! v1.2.0 Nocturne Desk UI: walnut desk strip (platen/press-bar/
//! carriage/typehead/ribbon, clickable lamp toggles),
//! lamps/pull-cord), paper texture canvas, Studio parameter panel,
//! The Press folio panel, HUD. Decoration only: the text layer is
//! the existing gpui-component Textarea, never transformed, and
//! every decorative element is pointer-transparent except explicit
//! controls (pull cord, clip, Studio buttons).

use super::*;
use crate::nocturne as nd;
use std::time::Instant;

fn clip_bytes(stem: &str) -> Option<&'static [u8]> {
    Some(match stem {
        "key-1" => include_bytes!("../../assets/sounds/key-1.wav"),
        "key-2" => include_bytes!("../../assets/sounds/key-2.wav"),
        "key-3" => include_bytes!("../../assets/sounds/key-3.wav"),
        "key-4" => include_bytes!("../../assets/sounds/key-4.wav"),
        "key-5" => include_bytes!("../../assets/sounds/key-5.wav"),
        "key-6" => include_bytes!("../../assets/sounds/key-6.wav"),
        "space" => include_bytes!("../../assets/sounds/space.wav"),
        "backspace" => include_bytes!("../../assets/sounds/backspace.wav"),
        "return" => include_bytes!("../../assets/sounds/return.wav"),
        _ => return None,
    })
}

impl NovelStudio {
    pub(crate) fn desk_enabled(&self) -> bool {
        // v2.0.0: modern theme retired, desk is the appearance;
        // high contrast still kills paper/lamp decoration.
        self.appearance != crate::v2::Appearance::HighContrast
            && !self.a11y.high_contrast
    }
    pub(crate) fn motion_tier(&self) -> nd::MotionTier {
        self.nocturne.motion_tier(self.a11y.reduce_motion, self.a11y.high_contrast)
    }
    pub(crate) fn effective_perf(&self) -> nd::PerfTier {
        if nd::PerfTier::from_id(&self.nocturne.perf) == nd::PerfTier::Auto {
            self.frame_stats.effective
        } else {
            nd::PerfTier::from_id(&self.nocturne.perf)
        }
    }

    /// Mechanical + sound feedback for a body-text change. Runs
    /// after the text is already visible; sound spawns on a thread
    /// so input never waits on decoration (16ms budget).
    pub(crate) fn desk_feedback(&mut self, text: &str) {
        let started = Instant::now();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let interval = now_ms.saturating_sub(self.last_key_ms);
        self.last_key_ms = now_ms;
        let len = text.chars().count();
        let delta = len as i64 - self.last_body_len as i64;
        self.last_body_len = len;
        if !self.desk_enabled() {
            return;
        }
        // Column from the last line of the document (caret proxy;
        // Textarea does not expose caret column to us).
        let last_line = text.rsplit('\n').next().unwrap_or("");
        let col = last_line.chars().count() as i32;
        let mode = nd::feedback_mode(interval, delta.unsigned_abs() as usize);
        let tier = self.motion_tier();
        self.carriage.carriage.params = nd::SpringParams {
            stiffness: self.nocturne.spring_stiffness,
            damping: self.nocturne.spring_damping,
            mass: 1.0,
        }
        .clamped();
        let bell = if delta < 0 {
            self.carriage.backspace();
            false
        } else if text.ends_with('\n') && delta > 0 {
            self.carriage.carriage_return();
            false
        } else if delta > 0 {
            self.carriage.column = col.min(self.carriage.line_width);
            self.carriage.carriage.target = self.carriage.column as f32;
            if mode != nd::FeedbackMode::PositionOnly && tier.allows_overshoot() {
                self.carriage.typebar.velocity = 14.0;
            }
            col as f32 >= self.carriage.line_width as f32 * 0.85
                && !self.carriage.bell_rung_for_line
        } else {
            false
        };
        if bell {
            self.carriage.bell_rung_for_line = true;
            // Margin bell: no verified recording bundled -> silent
            // (registry in Studio panel), visual flash only.
            self.studio_msg = "行末铃（无已核实录音，静音；见 Studio 音效登记）".into();
        }
        self.carriage.step(1.0 / 60.0);
        // Sound decision (IME commit approximated by multi-char
        // insert of CJK; composing ticks are not observable through
        // gpui-component events — documented degradation).
        let key = if delta < 0 {
            "backspace"
        } else if text.ends_with('\n') && delta > 0 {
            "enter"
        } else if text.ends_with(' ') && delta == 1 {
            "space"
        } else {
            "a"
        };
        let ime = if delta > 1 && delta <= 8 {
            nd::ImePhase::Commit
        } else {
            nd::ImePhase::None
        };
        let decision = nd::decide_sound(
            key,
            ime,
            interval,
            delta.unsigned_abs() as usize,
            col,
            self.carriage.line_width,
            now_ms,
            nd::SoundPreset::from_id(&self.nocturne.sound_preset),
            self.nocturne.volume,
            self.nocturne.key_sound,
        );
        if let Some(event) = decision.event {
            if let Some(stem) = event.clip_stem(decision.variant) {
                self.play_clip(stem, decision.gain);
            }
        }
        self.latency_stats
            .record(started.elapsed().as_secs_f32() * 1000.0);
    }

    fn play_clip(&self, stem: &'static str, gain: f32) {
        let Some(bytes) = clip_bytes(stem) else { return };
        let dir = self.root.join("cache").join("sounds");
        let path = dir.join(format!("{stem}.wav"));
        std::thread::spawn(move || {
            // Rewrite when the bundled clip changed (v1.2.0
            // re-cut return.wav must not play the v1.1.0 cache).
            let stale = std::fs::metadata(&path)
                .map(|m| m.len() != bytes.len() as u64).unwrap_or(true);
            if stale {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(&path, bytes);
            }
            // System players only; pan is computed/logged in the
            // decision but no bundled player exposes stereo pan —
            // documented degradation, gain is honoured where the
            // player supports it.
            let vol = (gain.clamp(0.0, 1.0) * 100.0) as u32;
            for (prog, args) in [
                ("paplay", vec![format!("--volume={}", vol * 655), path.display().to_string()]),
                ("pw-play", vec![path.display().to_string()]),
                ("ffplay", vec!["-nodisp".into(), "-autoexit".into(), "-loglevel".into(), "quiet".into(),
                                "-volume".into(), vol.to_string(), path.display().to_string()]),
                ("aplay", vec!["-q".into(), path.display().to_string()]),
            ] {
                if std::process::Command::new(prog)
                    .args(&args)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    break;
                }
            }
        });
    }

    /// Lit paper background colour for the editor surface.
    pub(crate) fn paper_bg(&self) -> u32 {
        let cfg = &self.nocturne;
        let paper = cfg.paper_kind();
        if !self.desk_enabled() || paper == nd::PaperKind::None {
            return nd::paper_spec(paper).base;
        }
        // Combined illumination of enabled lamps (focus lamp tracks
        // the carriage column, hence distance varies with column).
        let col_frac = self.carriage.column as f32 / self.carriage.line_width.max(1) as f32;
        let mut illum = 0.0f32;
        let mut dominant = nd::LampKind::Focus;
        for lamp in nd::LampKind::ALL {
            if !cfg.lamp_on(lamp) {
                continue;
            }
            let dist = match lamp {
                nd::LampKind::Focus => 0.45 + (col_frac - 0.5).abs() * 0.5,
                nd::LampKind::Carriage => 0.7,
                nd::LampKind::Desk => 0.9,
                nd::LampKind::Window => 1.3,
            };
            let cos = (cfg.beam_deg / 80.0).clamp(0.25, 1.0);
            let i = nd::illumination(dist, cos, cfg.brightness);
            if i > illum {
                illum = i;
                dominant = lamp;
            }
        }
        nd::lit_paper_base(paper, cfg.color_temp, dominant, illum)
    }

    /// v3.0.0 container grain: deterministic micro-noise / wood
    /// flecks on container surfaces (sidebar/activity/desk strip).
    /// Pointer-transparent canvas behind the controls; count is
    /// capped in v3::container_grain, strength follows the
    /// texture level, high contrast turns it off entirely.
    pub(crate) fn container_grain_canvas(&self, seed: u64) -> AnyElement {
        let Some(level) = self.texture.effective(self.a11y.high_contrast) else {
            return div().into_any_element();
        };
        if !self.desk_enabled() {
            return div().into_any_element();
        }
        let specks = crate::v3::container_grain(level, seed);
        // v3.4.0: edge alphas from the unified Container spec.
        let cspec = crate::v3::surface_spec(
            level, false, crate::v3::SurfaceKind::Container);
        let highlight = cspec.edge_highlight;
        let shade = cspec.edge_shade;
        gpui::canvas(
            move |bounds, _, _| (bounds, specks),
            move |_, (bounds, specks), window, _| {
                let (ox, oy) = (bounds.origin.x, bounds.origin.y);
                let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                // 1px top highlight: edge-thickness element.
                let mut b = PathBuilder::stroke(px(1.0));
                b.move_to(point(ox, oy + px(0.5)));
                b.line_to(point(ox + px(w), oy + px(0.5)));
                if let Ok(p) = b.build() {
                    window.paint_path(p, gpui::white().opacity(highlight));
                }
                // 1px bottom shade: the other half of edge thickness.
                let mut b = PathBuilder::stroke(px(1.0));
                b.move_to(point(ox, oy + px(h - 0.5)));
                b.line_to(point(ox + px(w), oy + px(h - 0.5)));
                if let Ok(p) = b.build() {
                    window.paint_path(p, gpui::black().opacity(shade));
                }
                for g in &specks {
                    let (x, y) = (g.x * w, g.y * h);
                    let dx = g.angle.cos() * g.len * w;
                    let dy = g.angle.sin() * g.len * w;
                    let mut b = PathBuilder::stroke(px(1.0));
                    b.move_to(point(ox + px(x), oy + px(y)));
                    b.line_to(point(ox + px(x + dx), oy + px(y + dy)));
                    if let Ok(p) = b.build() {
                        let c: Hsla = if g.dark {
                            rgb(0x3a2c1c).into()
                        } else {
                            rgb(0xffffff).into()
                        };
                        window.paint_path(p, c.opacity(g.alpha));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// Procedural paper texture + lamp glow + window panes + dust,
    /// painted on a canvas behind the text (pointer-transparent).
    pub(crate) fn paper_canvas(&self) -> AnyElement {
        if !self.desk_enabled() {
            return div().into_any_element();
        }
        let cfg = self.nocturne.clone();
        let tier = self.motion_tier();
        let (fiber_cap, dust_cap, _fps, lamp_layers) = self.effective_perf().budget();
        // v3.0.0 texture: body fibre factor is capped (rich adds
        // to containers/edges only, never presses on reading).
        let fiber_strength = cfg.fiber
            * self.texture.effective(self.a11y.high_contrast)
                .map(|l| l.body_fiber_factor() / 0.6)
                .unwrap_or(0.0);
        let fibers = nd::paper_fibers(cfg.paper_kind(), fiber_strength, fiber_cap);
        let spec = nd::paper_spec(cfg.paper_kind());
        let aging = cfg.aging * spec.aging;
        let lamps: Vec<nd::LampKind> = nd::LampKind::ALL
            .into_iter()
            .filter(|l| cfg.lamp_on(*l))
            .take(lamp_layers)
            .collect();
        let brightness = cfg.brightness;
        let cols = cfg.window_cols;
        let tilt = cfg.window_tilt;
        let dust = if tier.allows_particles() {
            nd::dust_motes(cfg.dust_rate, 3.0, dust_cap)
        } else {
            Vec::new()
        };
        let ruled = spec.ruled;
        let line_color: Hsla = rgb(spec.line_color).into();
        // v3.4.0 stacked-paper edge: layers/alphas from the
        // unified Paper spec (0 under high contrast). Edge
        // lines only, never over the reading column.
        let pspec = crate::theme::surface(crate::v3::SurfaceKind::Paper);
        let paper_layers = pspec.paper_edge_layers;
        let paper_highlight = pspec.edge_highlight;
        let paper_shade = pspec.edge_shade;
        gpui::canvas(
            move |bounds, _, _| (bounds, fibers, lamps, dust),
            move |_, (bounds, fibers, lamps, dust), window, _| {
                let (ox, oy) = (bounds.origin.x, bounds.origin.y);
                let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                // ruled guide lines
                if ruled {
                    let mut y = 36.0;
                    while y < h {
                        let mut b = PathBuilder::stroke(px(1.0));
                        b.move_to(point(ox + px(12.0), oy + px(y)));
                        b.line_to(point(ox + px(w - 12.0), oy + px(y)));
                        if let Ok(p) = b.build() {
                            window.paint_path(p, line_color.opacity(0.32));
                        }
                        y += 29.0;
                    }
                }
                // fibres
                for f in &fibers {
                    let (x, y) = (f.x * w, f.y * h);
                    let (dx, dy) = (f.angle.cos() * f.len * w, f.angle.sin() * f.len * w);
                    let mut b = PathBuilder::stroke(px(1.0));
                    b.move_to(point(ox + px(x), oy + px(y)));
                    b.line_to(point(ox + px(x + dx), oy + px(y + dy)));
                    if let Ok(p) = b.build() {
                        let c: Hsla = if f.dark { rgb(0x8a7a5c).into() } else { rgb(0xffffff).into() };
                        window.paint_path(p, c.opacity(f.alpha));
                    }
                }
                // lamp glows: layered translucent ellipses (2.5D
                // substitute for shader light; contrast floor is
                // enforced in lit_paper_base, glow stays subtle)
                for (i, lamp) in lamps.iter().enumerate() {
                    let cx = match lamp {
                        nd::LampKind::Focus => w * 0.5,
                        nd::LampKind::Carriage => w * 0.5,
                        nd::LampKind::Desk => w * 0.82,
                        nd::LampKind::Window => w * 0.18,
                    };
                    let cy = if *lamp == nd::LampKind::Window { h * 0.3 } else { h * 0.22 };
                    // v1.2.0: barely-there wash, never a blotch
                    // crossing body text (doc 5.2.1).
                    for ring in 0..2 {
                        let r = (0.30 + ring as f32 * 0.25) * w.max(h);
                        let alpha = (0.035 - ring as f32 * 0.015) * brightness;
                        let mut b = PathBuilder::fill();
                        // approximate ellipse with a circle path
                        let steps = 24;
                        for s in 0..=steps {
                            let a = s as f32 / steps as f32 * std::f32::consts::TAU;
                            let p = point(ox + px(cx + a.cos() * r), oy + px(cy + a.sin() * r * 0.62));
                            if s == 0 { b.move_to(p); } else { b.line_to(p); }
                        }
                        if let Ok(p) = b.build() {
                            let c: Hsla = rgb(lamp.color()).into();
                            window.paint_path(p, c.opacity(alpha.max(0.0)));
                        }
                    }
                    let _ = i;
                    // window pane shadows
                    if *lamp == nd::LampKind::Window {
                        for gx in 0..24 {
                            for gy in 0..12 {
                                let (fx, fy) = (gx as f32 / 24.0, gy as f32 / 12.0);
                                let mask = nd::window_pane_mask(fx, fy, cols, tilt);
                                if mask < 0.85 {
                                    let mut b = PathBuilder::fill();
                                    let (x0, y0) = (fx * w, fy * h);
                                    let (x1, y1) = ((fx + 1.0 / 24.0) * w, (fy + 1.0 / 12.0) * h);
                                    b.move_to(point(ox + px(x0), oy + px(y0)));
                                    b.line_to(point(ox + px(x1), oy + px(y0)));
                                    b.line_to(point(ox + px(x1), oy + px(y1)));
                                    b.line_to(point(ox + px(x0), oy + px(y1)));
                                    if let Ok(p) = b.build() {
                                        window.paint_path(p, gpui::black().opacity((1.0 - mask) * 0.07));
                                    }
                                }
                            }
                        }
                    }
                }
                // dust motes
                for (x, y, a) in &dust {
                    let mut b = PathBuilder::fill();
                    let (cx, cy, r) = (x * w, y * h, 1.4);
                    b.move_to(point(ox + px(cx - r), oy + px(cy)));
                    b.line_to(point(ox + px(cx + r), oy + px(cy)));
                    b.line_to(point(ox + px(cx), oy + px(cy + r)));
                    if let Ok(p) = b.build() {
                        window.paint_path(p, gpui::white().opacity(*a * 0.5));
                    }
                }
                // v3.4.0 stacked-paper edge lines: inset
                // rectangles fading inward + stronger bottom
                // shade, giving the sheet visible thickness.
                for layer in 0..paper_layers {
                    let inset = 1.0 + layer as f32 * 1.5;
                    let fade = 1.0 - layer as f32 * 0.3;
                    let mut b = PathBuilder::stroke(px(1.0));
                    b.move_to(point(ox + px(inset), oy + px(inset)));
                    b.line_to(point(ox + px(w - inset), oy + px(inset)));
                    b.line_to(point(ox + px(w - inset), oy + px(h - inset)));
                    b.line_to(point(ox + px(inset), oy + px(h - inset)));
                    b.line_to(point(ox + px(inset), oy + px(inset)));
                    if let Ok(p) = b.build() {
                        window.paint_path(p,
                            gpui::white().opacity(paper_highlight * fade));
                    }
                    let mut b = PathBuilder::stroke(px(1.0));
                    b.move_to(point(ox + px(inset), oy + px(h - inset - 0.5)));
                    b.line_to(point(ox + px(w - inset), oy + px(h - inset - 0.5)));
                    if let Ok(p) = b.build() {
                        window.paint_path(p,
                            gpui::black().opacity(paper_shade * fade));
                    }
                }
                // ageing vignette corners
                if aging > 0.0 {
                    for (cx, cy) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
                        let mut b = PathBuilder::fill();
                        let r = w.max(h) * 0.45;
                        for s in 0..=16 {
                            let a = s as f32 / 16.0 * std::f32::consts::TAU;
                            let p = point(ox + px(cx + a.cos() * r), oy + px(cy + a.sin() * r));
                            if s == 0 { b.move_to(p); } else { b.line_to(p); }
                        }
                        if let Ok(p) = b.build() {
                            window.paint_path(p, rgb(0x6b5322).opacity(nd::vignette_alpha(aging, 1.0) * 0.35));
                        }
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// Desk strip above the paper: platen roller, carriage with
    /// typehead, ink-drop caret indicator, pull-cord lamp switch,
    /// paper-clip scroll indicator. Hidden in Hidden scene mode;
    /// pull cord hidden in Focus (ritual rule).
    pub(crate) fn desk_strip(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        // v1.2.0 (doc 4.2): quiet walnut tool strip, not a brass HUD.
        // Mechanical structure stays legible and restrained: platen
        // roller + end knobs, press bar, carriage rail, typehead
        // block tracking the column, two-tone ribbon. Matte metal
        // only on structural parts; no gold borders / deco dots.
        // Lamp chips are real toggles (short labels); brightness and
        // the rest of the parameters live folded in Studio.
        if !self.desk_enabled()
            || nd::DeskScene::from_id(&self.nocturne.desk_scene) == nd::DeskScene::Hidden
        {
            return div().into_any_element();
        }
        let palette = nd::desk_palette(self.nocturne.theme_kind());
        let platen_only = nd::DeskScene::from_id(&self.nocturne.desk_scene) == nd::DeskScene::PlatenOnly;
        let col_frac = (self.carriage.carriage.value / self.carriage.line_width.max(1) as f32).clamp(0.0, 1.0);
        let strike = self.carriage.typebar.value.clamp(-0.4, 1.0);
        let cursor_label = match nd::CursorStyle::from_id(&self.nocturne.cursor) {
            nd::CursorStyle::InkDrop => "●",
            nd::CursorStyle::Quill => "🪶",
            nd::CursorStyle::Bar => "|",
            nd::CursorStyle::Block => "▮",
        };
        let mut strip = div()
            .relative()
            .h(px(if platen_only { 28.0 } else { 54.0 }))
            .rounded(px(radius::LG))
            .bg(rgb(palette.wood))
            .border_1()
            .border_color(rgb(palette.border))
            .when(crate::theme::surface(crate::v3::SurfaceKind::Card).shadow
                != crate::v3::ShadowLevel::None, |d| d.shadow_sm())
            .overflow_hidden()
            .child(self.container_grain_canvas(0xde57))
            // platen roller (dark rubber) + matte end knobs
            .child(
                div().absolute().left(px(22.0)).right(px(22.0)).top(px(6.0)).h(px(11.0))
                    .rounded(px(6.0)).bg(rgb(0x26221e)),
            )
            .child(div().absolute().left(px(8.0)).top(px(5.0)).w(px(13.0)).h(px(13.0))
                .rounded(px(7.0)).bg(rgb(palette.brass)))
            .child(div().absolute().right(px(8.0)).top(px(5.0)).w(px(13.0)).h(px(13.0))
                .rounded(px(7.0)).bg(rgb(palette.brass)))
            // press bar under the platen
            .child(
                div().absolute().left(px(22.0)).right(px(22.0)).top(px(19.0)).h(px(2.0))
                    .bg(rgb(palette.brass).opacity(0.7)),
            );
        if !platen_only {
            // carriage rail (single matte line, no teeth deco)
            strip = strip.child(
                div().absolute().left(px(14.0)).right(px(14.0)).top(px(25.0)).h(px(2.0))
                    .bg(rgb(palette.border)),
            );
            // two-tone ribbon, low saturation
            strip = strip.child(
                div().absolute().left(px(14.0)).right(px(14.0)).top(px(28.0)).h(px(3.0))
                    .flex()
                    .child(div().flex_1().bg(rgb(0x4a2c2c).opacity(0.8)))
                    .child(div().flex_1().bg(rgb(0x2c2c30).opacity(0.8))),
            );
            // typehead carriage block tracking the column
            strip = strip.child(
                div().absolute().top(px(28.0 + strike * 3.0))
                    .left(relative(0.04 + col_frac * 0.88))
                    .w(px(52.0)).h(px(22.0)).rounded(px(radius::SM))
                    .bg(rgb(palette.leather)).border_1().border_color(rgb(palette.brass))
                    .flex().items_center().justify_center()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary)
                    .child(format!("{cursor_label} {}", self.carriage.column)),
            );
            // lamp toggles: short labels, wood-tone active state
            let mut lamps = div().absolute().left(px(14.0)).top(px(28.0))
                .flex().gap(px(4.0))
                .text_size(px(crate::theme::scaled_text(text_size::XS)));
            for lamp in nd::LampKind::ALL {
                let on = self.nocturne.lamp_on(lamp);
                lamps = lamps.child(
                    div().id(SharedString::from(format!("strip-lamp-{}", lamp.id())))
                        .px(px(8.0)).py(px(3.0)).rounded(px(radius::SM))
                        .bg(if on { rgb(palette.bg_hover) } else { rgb(palette.wood) })
                        .border_1()
                        .border_color(if on { rgb(palette.brass) } else { rgb(palette.border) })
                        .text_color(if on { t.text_primary } else { t.text_muted })
                        .cursor_pointer()
                        .tooltip(move |window, cx| {
                            Tooltip::new(format!("{}：点击开关（亮度等参数在 Studio）", lamp.label()))
                                .build(window, cx)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = this.nocturne.lamp_on(lamp);
                            this.nocturne.set_lamp(lamp, !cur);
                            this.persist_layout();
                            cx.notify();
                        }))
                        .child(lamp.label()),
                );
            }
            strip = strip.child(lamps);
            // pull cord (hidden in Focus), matte and thin
            if !self.focus_mode {
                let desk_on = self.nocturne.lamp_desk;
                strip = strip.child(
                    div().id("pull-cord").absolute().right(px(16.0)).top(px(0.0))
                        .flex().flex_col().items_center().cursor_pointer()
                        .tooltip(|window, cx| Tooltip::new("拉绳台灯：点击开关台灯").build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.nocturne.lamp_desk = !this.nocturne.lamp_desk;
                            this.persist_layout();
                            cx.notify();
                        }))
                        .child(div().w(px(1.0)).h(px(24.0)).bg(rgb(palette.brass).opacity(0.8)))
                        .child(div().w(px(9.0)).h(px(9.0)).rounded(px(5.0))
                            .bg(if desk_on { rgb(nd::LampKind::Desk.color()) } else { rgb(0x4a4238) })
                            .border_1().border_color(rgb(palette.brass))),
                );
            }
        }
        strip.into_any_element()
    }

    /// FPS / input-latency HUD (developer toggle in Studio).
    pub(crate) fn desk_hud(&self, t: &Tokens) -> AnyElement {
        if !self.nocturne.hud {
            return div().into_any_element();
        }
        div()
            .text_size(px(crate::theme::scaled_text(text_size::XS)))
            .text_color(t.text_muted)
            .font_family(font::MONO)
            .child(format!(
                "HUD 帧 {:.0}fps p95 {:.1}ms · 输入延迟 p95 {:.2}ms（预算 ≤16ms{}）· 画质 {} · 动效 {}",
                self.frame_stats.fps(),
                self.frame_stats.p95_ms(),
                self.latency_stats.p95(),
                if self.latency_stats.within_budget() { "，达标" } else { "，超预算" },
                self.effective_perf().id(),
                self.motion_tier().id(),
            ))
            .into_any_element()
    }

    fn studio_cycle(&mut self, what: &str) {
        let cfg = &mut self.nocturne;
        match what {
            "theme" => {
                let next = match cfg.theme_kind() {
                    nd::DeskTheme::PaperInk => nd::DeskTheme::MidnightStudy,
                    nd::DeskTheme::MidnightStudy => nd::DeskTheme::MoonlitPoetry,
                    nd::DeskTheme::MoonlitPoetry => nd::DeskTheme::PaperInk,
                };
                cfg.apply_theme_bundle(next);
            }
            "paper" => {
                let all = nd::PaperKind::ALL;
                let i = all.iter().position(|p| *p == cfg.paper_kind()).unwrap_or(0);
                cfg.paper = all[(i + 1) % all.len()].id().into();
            }
            "paper-w" => cfg.paper_w = if cfg.paper_w >= 820.0 { 600.0 } else { cfg.paper_w + 40.0 },
            "line-h" => cfg.line_height = if cfg.line_height >= 1.9 { 1.75 } else { cfg.line_height + 0.05 },
            "temp" => cfg.color_temp = if cfg.color_temp >= 1.0 { -1.0 } else { cfg.color_temp + 0.5 },
            "fiber" => cfg.fiber = if cfg.fiber >= 2.0 { 0.0 } else { cfg.fiber + 0.5 },
            "aging" => cfg.aging = if cfg.aging >= 2.0 { 0.0 } else { cfg.aging + 0.5 },
            "brightness" => cfg.brightness = if cfg.brightness >= 1.2 { 0.2 } else { cfg.brightness + 0.2 },
            "beam" => cfg.beam_deg = if cfg.beam_deg >= 80.0 { 20.0 } else { cfg.beam_deg + 15.0 },
            "direction" => cfg.direction_deg = (cfg.direction_deg + 45.0) % 360.0,
            "cols" => cfg.window_cols = if cfg.window_cols >= 6 { 1 } else { cfg.window_cols + 1 },
            "tilt" => cfg.window_tilt = if cfg.window_tilt >= 35.0 { -35.0 } else { cfg.window_tilt + 7.0 },
            "dust" => cfg.dust_rate = if cfg.dust_rate >= 20.0 { 0.0 } else { cfg.dust_rate + 4.0 },
            "motion" => {
                cfg.motion = match nd::MotionTier::from_id(&cfg.motion) {
                    nd::MotionTier::Full => "reduced",
                    nd::MotionTier::Reduced => "off",
                    nd::MotionTier::Off => "full",
                }
                .into()
            }
            "scene" => {
                cfg.desk_scene = match nd::DeskScene::from_id(&cfg.desk_scene) {
                    nd::DeskScene::Full => "platen",
                    nd::DeskScene::PlatenOnly => "hidden",
                    nd::DeskScene::Hidden => "full",
                }
                .into()
            }
            "cursor" => {
                cfg.cursor = match nd::CursorStyle::from_id(&cfg.cursor) {
                    nd::CursorStyle::InkDrop => "quill",
                    nd::CursorStyle::Quill => "bar",
                    nd::CursorStyle::Bar => "block",
                    nd::CursorStyle::Block => "ink-drop",
                }
                .into()
            }
            "preset" => {
                cfg.sound_preset = match nd::SoundPreset::from_id(&cfg.sound_preset) {
                    nd::SoundPreset::Mechanical => "soft",
                    nd::SoundPreset::Soft => "clear",
                    nd::SoundPreset::Clear => "night-study",
                    nd::SoundPreset::NightStudy => "muted",
                    nd::SoundPreset::Muted => "mechanical",
                }
                .into()
            }
            "volume" => cfg.volume = if cfg.volume >= 1.0 { 0.0 } else { cfg.volume + 0.15 },
            "perf" => {
                cfg.perf = match nd::PerfTier::from_id(&cfg.perf) {
                    nd::PerfTier::Auto => "high",
                    nd::PerfTier::High => "balanced",
                    nd::PerfTier::Balanced => "low",
                    nd::PerfTier::Low => "auto",
                }
                .into();
                self.frame_stats = nd::FrameStats::new(nd::PerfTier::from_id(&cfg.perf));
            }
            "stiffness" => cfg.spring_stiffness = if cfg.spring_stiffness >= 900.0 { 160.0 } else { cfg.spring_stiffness + 140.0 },
            "damping" => cfg.spring_damping = if cfg.spring_damping >= 60.0 { 10.0 } else { cfg.spring_damping + 8.0 },
            "seal" => {
                cfg.press_seal = match cfg.press_seal.as_str() {
                    "wax-red" => "brass",
                    "brass" => "ink-blue",
                    _ => "wax-red",
                }
                .into()
            }
            "ribbon" => {
                cfg.press_ribbon = match cfg.press_ribbon.as_str() {
                    "deep-green" => "oxblood",
                    "oxblood" => "midnight-blue",
                    _ => "deep-green",
                }
                .into()
            }
            _ => {}
        }
        self.nocturne = self.nocturne.clone().clamped();
        self.persist_layout();
    }

    /// Studio parameter panel (S6): paper/lamp/font/sound/theme/
    /// quality with live preview strip, restore-defaults, config
    /// export/import via layout.json-adjacent file, sound registry.
    pub(crate) fn studio_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let cfg = &self.nocturne;
        let cyc = |this: &mut NovelStudio, what: &'static str| this.studio_cycle(what);
        let mut panel = card(t)
            .child(section_title(t, "Studio 参数台 · Nocturne Desk"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(
                "内容优先：纸面满版、正文栏居中，纸纹/灯光只做背景；正文对比度 ≥7:1。高级参数默认折叠。外观三档（日间书房/夜间书房/高对比）在上方切换，现代主题已退役。配置只存 layout.json，不进项目库。",
            ))
            .child(self.desk_strip(t, cx))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "desk-appearance",
                    format!("外观：{}", self.appearance.label()), true)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let next = this.appearance.next();
                        this.set_appearance(next);
                        this.sync_component_theme(window, cx);
                        cx.notify();
                    })))
                .child(btn(t, "desk-paper", format!("纸张：{}", cfg.paper_kind().label()), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "paper"); cx.notify(); })))
                .child(btn(t, "desk-paper-w", format!("正文栏宽 {:.0}", cfg.paper_w), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "paper-w"); cx.notify(); })))
                .child(btn(t, "desk-line-h", format!("行高 {:.2}", cfg.line_height), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "line-h"); cx.notify(); })))
            );
        // lamps
        let mut lamp_row = div().flex().flex_wrap().gap(px(space::S2));
        for lamp in nd::LampKind::ALL {
            let on = cfg.lamp_on(lamp);
            lamp_row = lamp_row.child(
                btn(t, SharedString::from(format!("lamp-{}", lamp.id())),
                    format!("{}：{}", lamp.label(), if on { "开" } else { "关" }), on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let cur = this.nocturne.lamp_on(lamp);
                        this.nocturne.set_lamp(lamp, !cur);
                        this.persist_layout(); cx.notify();
                    })),
            );
        }
        panel = panel.child(lamp_row);
        // v1.2.0: advanced parameters folded by default (doc 4.2/7);
        // first screen keeps theme/paper/lamps/sound only.
        panel = panel.child(fold_header(t, cx, "studio:advanced",
            self.studio_advanced, None));
        if self.studio_advanced {
            panel = panel.child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "desk-temp", format!("色温 {:+.1}", cfg.color_temp), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "temp"); cx.notify(); })))
                .child(btn(t, "desk-fiber", format!("纤维 {:.1}", cfg.fiber), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "fiber"); cx.notify(); })))
                .child(btn(t, "desk-aging", format!("做旧 {:.1}", cfg.aging), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "aging"); cx.notify(); }))));
            panel = panel
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "desk-brightness", format!("亮度 {:.0}", cfg.brightness * 100.0), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "brightness"); cx.notify(); })))
                .child(btn(t, "desk-beam", format!("光束角 {:.0}°", cfg.beam_deg), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "beam"); cx.notify(); })))
                .child(btn(t, "desk-direction", format!("方向 {:.0}°", cfg.direction_deg), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "direction"); cx.notify(); })))
                .child(btn(t, "desk-cols", format!("窗格列数 {}", cfg.window_cols), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "cols"); cx.notify(); })))
                .child(btn(t, "desk-tilt", format!("窗格倾斜 {:.0}°", cfg.window_tilt), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "tilt"); cx.notify(); })))
                .child(btn(t, "desk-dust", format!("浮尘 {:.0}/秒", cfg.dust_rate), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "dust"); cx.notify(); })))
                .child(btn(t, "desk-lamps-off", "关全部灯（退回纸面）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        for l in nd::LampKind::ALL { this.nocturne.set_lamp(l, false); }
                        this.persist_layout(); cx.notify();
                    }))),
            )
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "desk-motion", format!("动效：{}", match self.motion_tier() {
                    nd::MotionTier::Full => "完整", nd::MotionTier::Reduced => "减少（≤120ms 透明度）", nd::MotionTier::Off => "关闭" }), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "motion"); cx.notify(); })))
                .child(btn(t, "desk-scene", format!("桌景：{}", match nd::DeskScene::from_id(&cfg.desk_scene) {
                    nd::DeskScene::Full => "Full", nd::DeskScene::PlatenOnly => "Platen only", nd::DeskScene::Hidden => "Hidden" }), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "scene"); cx.notify(); })))
                .child(btn(t, "desk-cursor", format!("光标：{}", match nd::CursorStyle::from_id(&cfg.cursor) {
                    nd::CursorStyle::InkDrop => "墨滴", nd::CursorStyle::Quill => "羽毛笔",
                    nd::CursorStyle::Bar => "竖线（无障碍）", nd::CursorStyle::Block => "块状（无障碍）" }), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "cursor"); cx.notify(); })))
                .child(btn(t, "desk-ink", if cfg.ink_settle { "墨迹沉降：开" } else { "墨迹沉降：关" }, cfg.ink_settle)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nocturne.ink_settle = !this.nocturne.ink_settle;
                        this.persist_layout(); cx.notify();
                    })))
                .child(btn(t, "desk-stiffness", format!("字车弹簧 k={:.0}", cfg.spring_stiffness), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "stiffness"); cx.notify(); })))
                .child(btn(t, "desk-damping", format!("阻尼 c={:.0}", cfg.spring_damping), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "damping"); cx.notify(); }))),
            );
        }
        panel = panel
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "desk-preset", format!("音色：{}", nd::SoundPreset::from_id(&cfg.sound_preset).label()), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "preset"); cx.notify(); })))
                .child(btn(t, "desk-volume", format!("音量 {:.0}", cfg.volume * 100.0), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "volume"); cx.notify(); })))
                .child(btn(t, "desk-key-sound", if cfg.key_sound { "按键音：开" } else { "按键音：关" }, cfg.key_sound)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nocturne.key_sound = !this.nocturne.key_sound;
                        this.persist_layout(); cx.notify();
                    })))
                .child(btn(t, "desk-bell-sound", if cfg.bell_sound { "回车铃：开（无录音，静音）" } else { "回车铃：关" }, cfg.bell_sound)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nocturne.bell_sound = !this.nocturne.bell_sound;
                        this.persist_layout(); cx.notify();
                    })))
                .child(btn(t, "desk-perf", format!("画质：{}（生效 {}）", cfg.perf, self.effective_perf().id()), false)
                    .on_click(cx.listener(move |this, _, _, cx| { cyc(this, "perf"); cx.notify(); }))))
            .when(self.studio_advanced, |d| d.child(self.desk_hud(t)))
            .when(self.studio_advanced, |d| d.child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "desk-hud", if cfg.hud { "帧率/延迟 HUD：开" } else { "帧率/延迟 HUD：关" }, cfg.hud)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nocturne.hud = !this.nocturne.hud;
                        this.persist_layout(); cx.notify();
                    })))
                .child(btn(t, "desk-reset", "恢复 Studio 默认", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nocturne = nd::NocturneConfig::default();
                        this.persist_layout();
                        this.studio_msg = "Studio 已恢复默认（Paper & Ink / 葱皮纸）".into();
                        cx.notify();
                    })))
                .child(btn(t, "desk-export-cfg", "导出 Studio 配置 JSON", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.root.join("studio-config.json");
                        this.studio_msg = match std::fs::write(&path, this.nocturne.export_json()) {
                            Ok(()) => format!("Studio 配置已导出: {}", path.display()),
                            Err(e) => format!("导出失败: {e}"),
                        };
                        cx.notify();
                    })))
                .child(btn(t, "desk-import-cfg", "导入 Studio 配置 JSON", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.root.join("studio-config.json");
                        this.studio_msg = match std::fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|s| nd::NocturneConfig::import_json(&s))
                        {
                            Ok(cfg) => {
                                this.nocturne = cfg;
                                this.persist_layout();
                                "Studio 配置已导入并生效".into()
                            }
                            Err(e) => format!("导入失败: {e}"),
                        };
                        cx.notify();
                    })))));
        panel = panel.child(fold_header(t, cx, "press:open",
            self.press_open, None));
        if !self.studio_msg.is_empty() {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.accent)
                .child(self.studio_msg.clone()));
        }
        // sound registry (licence audit, honest silent events)
        let mut reg = div().flex().flex_col().gap(px(2.0))
            .child(field_label(t, "音效来源登记（真实录音；无核实录音的事件静音，绝不合成）"));
        for s in nd::SOUND_REGISTRY {
            reg = reg.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(format!(
                "{} {}《{}》{} · {} · {}",
                if s.bundled { "已接入" } else { "未接入（静音）" },
                s.event, s.title, s.author, s.licence, s.note,
            )));
        }
        if self.studio_advanced {
            panel = panel.child(reg);
        }
        if self.press_open {
            panel = panel.child(self.press_panel(t, cx));
        }
        panel
    }

    /// The Press (S6): folio preview + local SVG/PDF export +
    /// Archive list. Existing Compile export is untouched.
    pub(crate) fn press_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let cfg = &self.nocturne;
        let title = self.editor_title.read(cx).value().to_string();
        let body = self.body_zh.read(cx).value().to_string();
        let preview: String = body.chars().take(220).collect();
        let spec = nd::paper_spec(cfg.paper_kind());
        let mut panel = card(t)
            .child(section_title(t, "The Press · Folio 仪式导出（本地生成）"))
            .child(div().flex().gap(px(space::S3))
                .child(div().w(px(26.0)).rounded(px(3.0)).bg(rgb(cfg.ribbon_color())))
                .child(div().flex_1().rounded(px(radius::MD)).p(px(space::S3))
                    .bg(rgb(self.paper_bg())).text_color(rgb(spec.ink))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::LG))).child(
                        if title.trim().is_empty() { "（未命名场景）".into() } else { title.clone() }))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).child(preview))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).child(format!(
                        "纸 {} · 蜡封 {} · 缎带 {} · 署名 {}",
                        cfg.paper_kind().label(), cfg.press_seal, cfg.press_ribbon,
                        if cfg.press_signature.is_empty() { "（未设，在配置 JSON 中填 press_signature）" } else { &cfg.press_signature },
                    )))),
            )
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "press-seal", format!("蜡封：{}", cfg.press_seal), false)
                    .on_click(cx.listener(|this, _, _, cx| { this.studio_cycle("seal"); cx.notify(); })))
                .child(btn(t, "press-ribbon", format!("缎带：{}", cfg.press_ribbon), false)
                    .on_click(cx.listener(|this, _, _, cx| { this.studio_cycle("ribbon"); cx.notify(); })))
                .child(btn(t, "press-export-svg", "盖章导出 Folio SVG", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.press_export(cx, "svg");
                        cx.notify();
                    })))
                .child(btn(t, "press-export-png", "导出 Folio PNG", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.press_export(cx, "png");
                        cx.notify();
                    })))
                .child(btn(t, "press-export-pdf", "导出 Folio PDF（现有 PDF 引擎）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.press_export(cx, "pdf");
                        cx.notify();
                    }))),
            )
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(
                "SVG 为矢量可打印，PNG 为 2x 光栅（文字用系统字体），PDF 走既有子集字体引擎；Archive 在项目 Exports/press/。",
            ));
        // Archive list, folded by default (v1.3.0)
        panel = panel.child(fold_header(t, cx, "press:archive",
            self.section_open("press:archive"), None));
        if self.section_open("press:archive") {
        if let Some(p) = &self.project {
            let dir = p.dir.join("Exports").join("press");
            let mut entries: Vec<String> = std::fs::read_dir(&dir)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.path().is_file())
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            entries.sort();
            if entries.is_empty() {
                panel = panel.child(field_label(t, "Archive：暂无 Folio"));
            } else {
                for name in entries.iter().take(12) {
                    let del_name = name.clone();
                    panel = panel.child(div().flex().items_center().gap(px(space::S2))
                        .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_secondary)
                            .child(name.clone()))
                        .child(btn(t, SharedString::from(format!("press-del-{name}")), "删除", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = &this.project {
                                    let path = p.dir.join("Exports").join("press").join(&del_name);
                                    this.studio_msg = match std::fs::remove_file(&path) {
                                        Ok(()) => format!("Archive 已删除 {del_name}"),
                                        Err(e) => format!("删除失败: {e}"),
                                    };
                                }
                                cx.notify();
                            }))));
                }
            }
        }
        }
        panel
    }

    fn press_export(&mut self, cx: &mut Context<Self>, format: &str) {
        let Some(p) = &self.project else {
            self.studio_msg = "无项目，无法导出 Folio".into();
            return;
        };
        if p.is_read_only() {
            self.studio_msg = "只读打开（另一实例持有锁），The Press 不写盘".into();
            return;
        }
        let title = self.editor_title.read(cx).value().to_string();
        let body = self.body_zh.read(cx).value().to_string();
        let dir = p.dir.join("Exports").join("press");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.studio_msg = format!("创建 Archive 目录失败: {e}");
            return;
        }
        let stamp = store::now_secs_pub();
        let safe: String = title.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).take(24).collect();
        let base = if safe.trim().is_empty() { "folio".into() } else { safe };
        let result = if format == "png" {
            let folio = nd::Folio {
                title: title.clone(),
                body: body.clone(),
                signature: self.nocturne.press_signature.clone(),
                paper: self.nocturne.paper_kind(),
                seal_color: self.nocturne.seal_color(),
                ribbon_color: self.nocturne.ribbon_color(),
                stamp_scale: 1.0,
            };
            let path = dir.join(format!("{base}-{stamp}.png"));
            crate::export::svg_to_png(&nd::folio_svg(&folio), 2.0)
                .and_then(|png| std::fs::write(&path, png).map_err(anyhow::Error::from))
                .map(|_| path)
                .map_err(|e| std::io::Error::other(format!("{e}")))
        } else if format == "svg" {
            let folio = nd::Folio {
                title: title.clone(),
                body: body.clone(),
                signature: self.nocturne.press_signature.clone(),
                paper: self.nocturne.paper_kind(),
                seal_color: self.nocturne.seal_color(),
                ribbon_color: self.nocturne.ribbon_color(),
                stamp_scale: 1.0,
            };
            let path = dir.join(format!("{base}-{stamp}.svg"));
            std::fs::write(&path, nd::folio_svg(&folio)).map(|_| path)
        } else {
            let paras = vec![(Some(title.as_str()), body.clone())];
            match crate::export::build_pdf(&paras) {
                Ok(bytes) => {
                    let path = dir.join(format!("{base}-{stamp}.pdf"));
                    std::fs::write(&path, bytes).map(|_| path)
                }
                Err(e) => Err(std::io::Error::other(format!("{e}"))),
            }
        };
        self.studio_msg = match result {
            Ok(path) => format!("Folio 已盖章导出: {}", path.display()),
            Err(e) => format!("Folio 导出失败: {e}"),
        };
    }
}
