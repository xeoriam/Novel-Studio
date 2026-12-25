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
    div()
        .id(id)
        .px(px(space::S3))
        .py(px(space::S1 + 2.0))
        .rounded(px(radius::MD))
        .bg(bg)
        .text_size(px(text_size::SM))
        .text_color(fg)
        .cursor_pointer()
        .hover(|s| s.bg(t.bg_hover))
        .child(label.into())
}

pub(crate) fn section_title(t: &Tokens, text: &str) -> Div {
    div()
        .text_size(px(text_size::XS))
        .text_color(t.text_muted)
        .child(text.to_uppercase())
}

pub(crate) fn field_label(t: &Tokens, text: &str) -> Div {
    div()
        .text_size(px(text_size::XS))
        .text_color(t.text_secondary)
        .child(text.to_string())
}

pub(crate) fn card(t: &Tokens) -> Div {
    div()
        .bg(t.bg_card)
        .border_1()
        .border_color(t.border)
        .rounded(px(radius::LG))
        .p(px(space::S3))
        .flex()
        .flex_col()
        .gap(px(space::S2))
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
        .child(div().text_size(px(text_size::XS)).text_color(t.text_muted)
            .child(win.label()))
        .child(btn(t, SharedString::from(format!("pager-{key}-next")), "下一页 ›", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                let p = this.list_pages.entry(k_next.clone()).or_insert(0);
                *p = (page + 1).min(total_pages.saturating_sub(1));
                cx.notify();
            })))
}
