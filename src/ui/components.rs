//! Small shared UI helpers (all colors via Tokens).

use super::*;

/// Render a Lucide SVG icon tinted with a theme color.
pub(crate) fn lucide(data: &'static [u8], color: Hsla, size: f32) -> Svg {
    svg().data(data).w(px(size)).h(px(size)).text_color(color)
}

/// Normalize a GPUI keystroke to the "ctrl+shift+f" binding format.
pub(crate) fn pressed_binding(ks: &Keystroke) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if ks.modifiers.control { parts.push("ctrl"); }
    if ks.modifiers.alt { parts.push("alt"); }
    if ks.modifiers.shift { parts.push("shift"); }
    if ks.modifiers.platform { parts.push("meta"); }
    parts.sort();
    let key = ks.key.to_lowercase();
    if parts.is_empty() { key } else { format!("{}+{}", parts.join("+"), key) }
}

pub(crate) fn btn(
    t: &Tokens,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    let (bg, fg) = if primary {
        (t.accent, t.bg_app)
    } else {
        (t.bg_card, t.text_primary)
    };
    let (_, _, btn_py, _) = crate::theme::density_metrics();
    div()
        .id(id)
        .px(px(space::S3))
        .py(px(btn_py))
        .rounded(px(radius::MD))
        .bg(bg)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(crate::theme::scaled_text(text_size::SM)))
        .text_color(fg)
        .cursor_pointer()
        .hover(|s| s.bg(t.bg_hover))
        .child(label.into())
}

pub(crate) fn section_title(t: &Tokens, text: &str) -> Div {
    // v3.0.0 hierarchy by weight + ink, not by shrinking.
    div()
        .text_size(px(crate::theme::scaled_text(text_size::XS)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
        .child(text.to_uppercase())
}

pub(crate) fn field_label(t: &Tokens, text: &str) -> Div {
    div()
        .text_size(px(crate::theme::scaled_text(text_size::XS)))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.text_secondary)
        .child(text.to_string())
}

/// v3.4.0 edge-thickness lines for a surface: 1px top
/// highlight + 1px bottom shade, alphas from SurfaceSpec
/// (zero under high contrast -> renders nothing).
pub(crate) fn edge_lines(spec: crate::v3::SurfaceSpec) -> Div {
    div().absolute().inset_0()
        .when(spec.edge_highlight > 0.0, |d| d.child(
            div().absolute().top(px(0.0)).left(px(radius::LG))
                .right(px(radius::LG)).h(px(1.0))
                .bg(gpui::white().opacity(spec.edge_highlight))))
        .when(spec.edge_shade > 0.0, |d| d.child(
            div().absolute().bottom(px(0.0)).left(px(radius::LG))
                .right(px(radius::LG)).h(px(1.0))
                .bg(gpui::black().opacity(spec.edge_shade))))
}

pub(crate) fn card(t: &Tokens) -> Div {
    let (pad, gap, _, _) = crate::theme::density_metrics();
    // v3.4.0 unified Card surface: edge highlight/shade +
    // card-level shadow from SurfaceSpec; high contrast gets
    // no shadow and no edge lines (v3.0 leftover closed).
    let spec = crate::theme::surface(crate::v3::SurfaceKind::Card);
    div()
        .relative()
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border)
        .rounded(px(radius::LG))
        .when(spec.shadow == crate::v3::ShadowLevel::Card, |d| d.shadow_sm())
        .p(px(pad))
        .flex()
        .flex_col()
        .gap(px(gap))
        .child(edge_lines(spec))
}

/// v3.4.0 unified Floating surface (menus, selection toolbar,
/// find bar, toasts): panel fill, LG radius, edge lines,
/// floating-level shadow; high contrast flattens it.
pub(crate) fn floating_surface(t: &Tokens) -> Div {
    let spec = crate::theme::surface(crate::v3::SurfaceKind::Floating);
    div()
        .relative()
        .bg(t.bg_panel)
        .border_1()
        .border_color(t.border)
        .rounded(px(radius::LG))
        .when(spec.shadow == crate::v3::ShadowLevel::Floating, |d| d.shadow_md())
        .child(edge_lines(spec))
}

/// v2.0.0 empty state: one human sentence + one button.
/// `on_action` is wired by the caller (navigation / creation).
pub(crate) fn empty_state(
    t: &Tokens,
    cx: &mut Context<NovelStudio>,
    key: &'static str,
    action: impl Fn(&mut NovelStudio, &mut Window, &mut Context<NovelStudio>) + 'static,
) -> Div {
    let spec = crate::v2::empty_state(key);
    let (message, label) = match spec {
        Some(e) => (e.message, e.action),
        None => ("这里还是空的。", "开始"),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(space::S3))
        .py(px(space::S6))
        .child(
            div()
                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                .text_color(t.text_secondary)
                .child(message),
        )
        .child(
            btn(t, SharedString::from(format!("empty-{key}")), label, true)
                .on_click(cx.listener(move |this, _, window, cx| {
                    action(this, window, cx);
                    cx.notify();
                })),
        )
}

/// Pagination bar (v0.7.0): 上一页 / 第 x/y 页 · 共 N 条 / 下一页.
/// Page state lives in `NovelStudio::list_pages` keyed by `key`;
/// only rendered when the list spans more than one page. The list
/// itself renders only `crate::paging::page_slice` items.
pub(crate) fn pager(
    t: &Tokens,
    cx: &mut Context<NovelStudio>,
    key: &str,
    win: crate::paging::PageWindow,
) -> Div {
    if win.total_pages <= 1 {
        return div();
    }
    let (k_prev, k_next) = (key.to_string(), key.to_string());
    let (page, total_pages) = (win.page, win.total_pages);
    div().flex().items_center().gap(px(space::S2)).py(px(space::S1))
        .child(btn(t, SharedString::from(format!("pager-{key}-prev")), "‹ 上一页", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                let p = this.list_pages.entry(k_prev.clone()).or_insert(0);
                *p = page.saturating_sub(1);
                cx.notify();
            })))
        .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
            .child(win.label()))
        .child(btn(t, SharedString::from(format!("pager-{key}-next")), "下一页 ›", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                let p = this.list_pages.entry(k_next.clone()).or_insert(0);
                *p = (page + 1).min(total_pages.saturating_sub(1));
                cx.notify();
            })))
}

/// Unified page header (v1.3.0 stage 4): one title size and one
/// optional muted subtitle line on every page, so the toolbar
/// hierarchy reads the same from page to page.
pub(crate) fn page_header(t: &Tokens, title: &str, subtitle: &str) -> Div {
    let mut head = div().flex().flex_col().gap(px(space::S1)).child(
        div()
            .text_size(px(crate::theme::scaled_text(text_size::XL)))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.text_primary)
            .child(title.to_string()),
    );
    if !subtitle.is_empty() {
        head = head.child(
            div()
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_muted)
                .child(subtitle.to_string()),
        );
    }
    head
}

/// Fold header for a registered presentation section (v1.3.0):
/// `▸ 标题 · 提示` while folded, `▾ 标题` while open. Clicking
/// toggles and persists via layout.json. The section content is
/// rendered by the caller only when `section_open(key)`.
/// `active_note` (e.g. "3 处问题") replaces the hint so folded
/// sections with live state never hide it silently.
pub(crate) fn fold_header(
    t: &Tokens,
    cx: &mut Context<NovelStudio>,
    key: &'static str,
    open: bool,
    active_note: Option<String>,
) -> Stateful<Div> {
    let spec = crate::presentation::spec(key);
    let title = spec.map(|s| s.title).unwrap_or(key);
    let hint = active_note
        .unwrap_or_else(|| spec.map(|s| s.hint.to_string()).unwrap_or_default());
    // v2.0.0 fold-noise reduction: no card fill/border, smaller
    // type and padding; the header reads as a quiet row, not a
    // panel. Sections and palette reachability are unchanged.
    div()
        .id(SharedString::from(format!("fold-{key}")))
        .flex()
        .items_center()
        .gap(px(space::S2))
        .px(px(space::S2))
        .py(px(space::S1))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(|s| s.bg(t.bg_hover))
        .tooltip(move |window, cx| {
            Tooltip::new(if open { "折叠此区（状态会被记住）" } else { "展开此区（状态会被记住）" })
                .build(window, cx)
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.toggle_section(key);
            cx.notify();
        }))
        .child(
            div()
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.accent)
                .child(if open { "▾" } else { "▸" }),
        )
        .child(
            div()
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_primary)
                .child(title),
        )
        .child(
            div()
                .flex_1()
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child(hint),
        )
        .child(
            div()
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child(if open { "折叠" } else { "展开" }),
        )
}
