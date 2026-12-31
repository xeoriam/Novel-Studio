//! v4.0.0 editor-kernel pure logic (docs/V4.0.0-工程指导.md).
//!
//! Probe verdict: Textarea and Editor share one engine
//! (`InputBaseState<M>` in gpui-base 1.1.0); selection geometry
//! (`range_to_bounds`) and text decorations (`set_decorations`)
//! are public on the Textarea mode already in use, so v4.0 wires
//! those APIs instead of switching modes or self-drawing text.
//! This module is the testable logic half: markdown marker
//! scanning, focus-paragraph dim ranges, toolbar placement.

use std::ops::Range;

/// Decoration cap: a pathological document (e.g. every line a
/// heading) must not turn typing into decoration bookkeeping.
pub const MAX_DECORATIONS: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecoKind {
    /// Markdown syntax glyphs (`#`, `**`, `>`, backticks…):
    /// weakened colour, still occupying layout (honest: not
    /// truly invisible — that needs layout-layer folding).
    Marker,
    Bold,
    Italic,
    Heading,
    Quote,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deco {
    pub range: Range<usize>,
    pub kind: DecoKind,
}

fn push(out: &mut Vec<Deco>, range: Range<usize>, kind: DecoKind) {
    if range.start < range.end && out.len() < MAX_DECORATIONS {
        out.push(Deco { range, kind });
    }
}

/// Scan markdown markers line by line. Deliberately a small,
/// predictable subset (headings, quote, list bullet, bold,
/// italic, inline code) — novel manuscripts, not CommonMark.
pub fn markdown_decorations(text: &str) -> Vec<Deco> {
    let mut out = Vec::new();
    let mut line_start = 0usize;
    for line in text.split('\n') {
        let base = line_start;
        line_start += line.len() + 1;
        if out.len() >= MAX_DECORATIONS {
            break;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        // Heading: 1-6 '#' + space.
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            push(&mut out, base + indent..base + indent + hashes + 1, DecoKind::Marker);
            push(&mut out, base + indent + hashes + 1..base + line.len(), DecoKind::Heading);
            continue;
        }
        // Blockquote / list bullet marker.
        if trimmed.starts_with("> ") || trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            push(&mut out, base + indent..base + indent + 2, DecoKind::Marker);
            if trimmed.starts_with('>') {
                push(&mut out, base + indent + 2..base + line.len(), DecoKind::Quote);
            }
        }
        scan_inline(line, base, &mut out);
    }
    out
}

fn scan_inline(line: &str, base: usize, out: &mut Vec<Deco>) {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && out.len() < MAX_DECORATIONS {
        // Inline code `…`
        if bytes[i] == b'`' {
            if let Some(rel) = line[i + 1..].find('`') {
                let end = i + 1 + rel;
                push(out, base + i..base + i + 1, DecoKind::Marker);
                push(out, base + i + 1..base + end, DecoKind::Code);
                push(out, base + end..base + end + 1, DecoKind::Marker);
                i = end + 1;
                continue;
            }
        }
        // Bold **…**
        if line[i..].starts_with("**") {
            if let Some(rel) = line[i + 2..].find("**") {
                if rel > 0 {
                    let end = i + 2 + rel;
                    push(out, base + i..base + i + 2, DecoKind::Marker);
                    push(out, base + i + 2..base + end, DecoKind::Bold);
                    push(out, base + end..base + end + 2, DecoKind::Marker);
                    i = end + 2;
                    continue;
                }
            }
        }
        // Italic *…* (single star, non-space neighbours)
        if bytes[i] == b'*' && !line[i..].starts_with("**") {
            if let Some(rel) = line[i + 1..].find('*') {
                if rel > 0 {
                    let end = i + 1 + rel;
                    let inner = &line[i + 1..end];
                    if !inner.starts_with(' ') && !inner.ends_with(' ') {
                        push(out, base + i..base + i + 1, DecoKind::Marker);
                        push(out, base + i + 1..base + end, DecoKind::Italic);
                        push(out, base + end..base + end + 1, DecoKind::Marker);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        i += line[i..].chars().next().map_or(1, |c| c.len_utf8());
    }
}

/// Paragraph (blank-line separated block) containing `offset`.
pub fn paragraph_range(text: &str, offset: usize) -> Range<usize> {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let mut start = 0usize;
    for (idx, _) in text.match_indices("\n\n") {
        if idx + 2 <= offset {
            start = idx + 2;
        } else {
            break;
        }
    }
    let end = text[offset..]
        .find("\n\n")
        .map(|rel| offset + rel)
        .unwrap_or(text.len());
    // Caret exactly on the blank separator: keep the block above.
    if start > end {
        return end..end;
    }
    start..end
}

/// Ranges to dim in focus mode: everything outside the current
/// paragraph. Empty when the whole text is one paragraph.
pub fn dim_ranges(text: &str, caret: usize) -> Vec<Range<usize>> {
    let cur = paragraph_range(text, caret);
    let mut out = Vec::new();
    if cur.start > 0 {
        out.push(0..cur.start);
    }
    if cur.end < text.len() {
        out.push(cur.end..text.len());
    }
    out
}

/// Toolbar placement from selection bounds (window coords):
/// centred above the selection; flips below when too close to
/// the window top. Returns (x_centre, y_top, above).
pub fn toolbar_anchor(
    sel_x: f32, sel_y: f32, sel_w: f32, sel_h: f32, bar_h: f32,
) -> (f32, f32, bool) {
    let gap = 8.0;
    let centre = sel_x + sel_w / 2.0;
    if sel_y >= bar_h + gap + 4.0 {
        (centre, sel_y - bar_h - gap, true)
    } else {
        (centre, sel_y + sel_h + gap, false)
    }
}

/// Last inserted character range ending at `caret` (ink effect),
/// None at document start or after a newline.
pub fn ink_range(text: &str, caret: usize) -> Option<Range<usize>> {
    if caret == 0 || caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let prev = text[..caret].chars().last()?;
    if prev == '\n' {
        return None;
    }
    Some(caret - prev.len_utf8()..caret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_and_bold_chinese_offsets() {
        let text = "# 第一章\n雾**很浓**，*灯塔*亮着。";
        let d = markdown_decorations(text);
        assert!(d.iter().any(|x| x.kind == DecoKind::Heading
            && &text[x.range.clone()] == "第一章"));
        assert!(d.iter().any(|x| x.kind == DecoKind::Bold
            && &text[x.range.clone()] == "很浓"));
        assert!(d.iter().any(|x| x.kind == DecoKind::Italic
            && &text[x.range.clone()] == "灯塔"));
        assert!(d.iter().filter(|x| x.kind == DecoKind::Marker).count() >= 5);
    }

    #[test]
    fn quote_code_and_unclosed_markers_pass() {
        let text = "> 引文\n用 `code` 和 **未闭合";
        let d = markdown_decorations(text);
        assert!(d.iter().any(|x| x.kind == DecoKind::Quote));
        assert!(d.iter().any(|x| x.kind == DecoKind::Code
            && &text[x.range.clone()] == "code"));
        assert!(!d.iter().any(|x| x.kind == DecoKind::Bold));
    }

    #[test]
    fn paragraph_and_dim_ranges() {
        let text = "第一段。\n\n第二段在这里。\n\n第三段。";
        let caret = text.find("第二段").unwrap() + 3;
        let cur = paragraph_range(text, caret);
        assert_eq!(&text[cur.clone()], "第二段在这里。");
        let dim = dim_ranges(text, caret);
        assert_eq!(dim.len(), 2);
        assert!(dim_ranges("只有一段。", 3).is_empty());
    }

    #[test]
    fn toolbar_flips_below_near_top() {
        let (_, y, above) = toolbar_anchor(100.0, 300.0, 80.0, 20.0, 36.0);
        assert!(above && y < 300.0);
        let (_, y, above) = toolbar_anchor(100.0, 10.0, 80.0, 20.0, 36.0);
        assert!(!above && y > 30.0);
    }

    #[test]
    fn ink_range_chinese_and_newline() {
        assert_eq!(ink_range("雾浓", 6), Some(3..6));
        assert_eq!(ink_range("雾\n", 4), None);
        assert_eq!(ink_range("", 0), None);
    }

    #[test]
    fn decoration_cap_holds() {
        let text = "**x** ".repeat(5000);
        assert!(markdown_decorations(&text).len() <= MAX_DECORATIONS);
    }
}
