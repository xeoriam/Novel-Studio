//! PDF builder (v0.7.0): A4 layout with the embedded subset CJK font
//! from [`super::font`], cover page, table of contents with real page
//! numbers, running header (book + chapter) and footer page numbers,
//! chapter bookmarks (outlines), and inline images (JPEG embedded
//! directly, PNG decoded to raw RGB; GIF is DOCX/ODT-only).
//! All streams are Flate-compressed. [`verify_pdf`] self-checks the
//! result before it is written to disk.

use super::font::{embed_subset, EmbeddedFont};
use super::model::*;
use super::zip::zlib_compress;
use anyhow::Result;
use std::io::Read;

#[derive(Clone, Debug)]
pub struct PdfCheck {
    pub pages: usize,
    pub has_embedded_font: bool,
    pub has_tounicode: bool,
    pub uses_identity_h: bool,
    pub file_bytes: usize,
}

/// Parse-check a generated PDF: embedded font stream present,
/// ToUnicode present, Identity-H encoding, page count consistent,
/// and definitely no leftover Adobe-GB1 reader-substituted font.
pub fn verify_pdf(bytes: &[u8]) -> Result<PdfCheck> {
    let text = String::from_utf8_lossy(bytes);
    anyhow::ensure!(bytes.starts_with(b"%PDF-"), "PDF 自检失败：缺少 %PDF 头");
    anyhow::ensure!(text.trim_end().ends_with("%%EOF"), "PDF 自检失败：缺少 %%EOF");
    anyhow::ensure!(
        !text.contains("STSong-Light") && !text.contains("Adobe-GB1"),
        "PDF 自检失败：仍在引用未嵌入的 Adobe-GB1 字体"
    );
    let has_embedded_font = text.contains("/FontFile2") || text.contains("/FontFile3");
    anyhow::ensure!(has_embedded_font, "PDF 自检失败：没有嵌入字体流（FontFile2/FontFile3）");
    // The ToUnicode CMap stream is Flate-compressed: locate the
    // referenced object, inflate it, and check for bfchar entries.
    let has_tounicode = (|| -> bool {
        let Some(pos) = text.find("/ToUnicode ") else { return false };
        let obj_id: String = text[pos + 11..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        // Search in the raw bytes: lossy-text offsets do not match
        // byte offsets once binary streams are present.
        let marker = format!("\n{obj_id} 0 obj\n");
        let Some(obj_pos) = bytes
            .windows(marker.len())
            .position(|w| w == marker.as_bytes())
        else {
            return false;
        };
        let rest = &bytes[obj_pos + marker.len()..];
        let Some(stream_rel) = rest.windows(7).position(|w| w == b"stream\n") else {
            return false;
        };
        let stream_start = stream_rel + 7;
        let Some(stream_end) = rest[stream_start..]
            .windows(10)
            .position(|w| w == b"\nendstream")
        else {
            return false;
        };
        let packed = &rest[stream_start..stream_start + stream_end];
        let mut cmap = String::new();
        flate2::read::ZlibDecoder::new(packed)
            .read_to_string(&mut cmap)
            .is_ok()
            && cmap.contains("beginbfchar")
    })();
    anyhow::ensure!(has_tounicode, "PDF 自检失败：缺少 ToUnicode 映射，文本不可提取");
    let uses_identity_h = text.contains("/Identity-H");
    anyhow::ensure!(uses_identity_h, "PDF 自检失败：编码不是 Identity-H");
    // Count page objects ("/Type /Page" not followed by 's').
    let mut pages = 0usize;
    let mut search = text.as_ref();
    while let Some(pos) = search.find("/Type /Page") {
        let after = &search[pos + "/Type /Page".len()..];
        if !after.starts_with('s') {
            pages += 1;
        }
        search = after;
    }
    anyhow::ensure!(pages >= 1, "PDF 自检失败：没有页面对象");
    if let Some(pos) = text.find("/Count ") {
        let declared: usize = text[pos + 7..]
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        anyhow::ensure!(
            declared == pages,
            "PDF 自检失败：/Count {declared} 与页面对象数 {pages} 不一致"
        );
    }
    Ok(PdfCheck {
        pages,
        has_embedded_font,
        has_tounicode,
        uses_identity_h,
        file_bytes: bytes.len(),
    })
}

enum Draw {
    Text { size: f32, x: f32, y: f32, text: String, gray: bool },
    Image { img_index: usize, x: f32, y: f32, w: f32, h: f32 },
}

#[derive(Clone, Copy, PartialEq)]
enum PageKind {
    Cover,
    Toc,
    Body,
}

struct Page {
    kind: PageKind,
    chapter: Option<String>,
    items: Vec<Draw>,
    /// Internal link annotations (TOC entries): (x, y, w, h, target page idx)
    links: Vec<(f32, f32, f32, f32, usize)>,
    footnotes: Vec<String>,
}
impl Page {
    fn new(kind: PageKind, chapter: Option<String>) -> Self {
        Self { kind, chapter, items: Vec::new(), links: Vec::new(), footnotes: Vec::new() }
    }
}

/// Greedy line wrapping with real glyph advances. Breaks prefer
/// spaces / CJK boundaries; closing punctuation never starts a line
/// （禁则）, opening punctuation never ends one.
fn wrap(font: &EmbeddedFont, text: &str, size: f32, max_w: f32, first_indent: f32) -> Vec<String> {
    const CLOSING: &str = "，。、；：？！）】」』〉》…·,.!?;:)]}%";
    const OPENING: &str = "（【「『〈《([{";
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0.0f32;
    let mut limit = max_w - first_indent;
    // (byte index in cur after the break char, width up to there)
    let mut last_break: Option<(usize, f32)> = None;
    for c in text.chars() {
        if c == '\n' {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0.0;
            limit = max_w;
            last_break = None;
            continue;
        }
        let w = font.char_width_pt(c, size);
        if cur_w + w > limit && !cur.is_empty() {
            if CLOSING.contains(c) {
                // Keep closing punctuation on this line (slight overflow
                // is better than a line starting with 。).
                cur.push(c);
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
                limit = max_w;
                last_break = None;
                continue;
            }
            match last_break {
                Some((idx, _)) if idx > 0 && idx < cur.len() => {
                    let rest = cur[idx..].trim_start_matches(' ').to_string();
                    cur.truncate(idx);
                    lines.push(std::mem::take(&mut cur));
                    cur = rest;
                    cur_w = font.text_width_pt(&cur, size);
                    limit = max_w;
                    last_break = None;
                }
                _ => {
                    // Opening punctuation must not end the line: move it down.
                    if cur.chars().last().map(|l| OPENING.contains(l)).unwrap_or(false) && cur.chars().count() > 1 {
                        let open = cur.pop().unwrap();
                        lines.push(std::mem::take(&mut cur));
                        cur.push(open);
                        cur_w = font.char_width_pt(open, size);
                    } else {
                        lines.push(std::mem::take(&mut cur));
                        cur_w = 0.0;
                    }
                    limit = max_w;
                    last_break = None;
                }
            }
            if c == ' ' {
                continue;
            }
        }
        cur.push(c);
        cur_w += w;
        if c == ' ' || crate::store::util::is_cjk(c) {
            last_break = Some((cur.len(), cur_w));
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

struct Layout<'a> {
    font: &'a EmbeddedFont,
    m: TemplateMetrics,
    pages: Vec<Page>,
    y_top: f32, // cursor: top edge of the next line box, from page top
    chapter: Option<String>,
}

impl<'a> Layout<'a> {
    fn new_page(&mut self, kind: PageKind) {
        self.pages.push(Page::new(kind, self.chapter.clone()));
        self.y_top = self.m.margin_top;
    }
    fn remaining(&self) -> f32 {
        self.m.page_h - self.m.margin_bottom - self.y_top
    }
    fn page_empty(&self) -> bool {
        self.pages.last().map(|p| p.items.is_empty()).unwrap_or(true)
    }
    fn push_text(&mut self, size: f32, x: f32, text: String, gray: bool) {
        // y_top is measured from the top; PDF origin is bottom-left.
        let baseline = self.m.page_h - self.y_top - size;
        if let Some(page) = self.pages.last_mut() {
            page.items.push(Draw::Text { size, x, y: baseline, text, gray });
        }
    }
    /// Flow a paragraph; returns nothing. `indent` applies to line 1.
    fn paragraph(&mut self, text: &str, size: f32, line_h: f32, indent_em: f32, align_center: bool) {
        self.paragraph_indented(text, size, line_h, indent_em, align_center, 0.0);
    }
    /// Widow/orphan control (R-20): never leave a single line of a
    /// multi-line paragraph alone at a page bottom (orphan) or top
    /// (widow) when it can be moved with its neighbour.
    fn paragraph_indented(&mut self, text: &str, size: f32, line_h: f32,
                          indent_em: f32, align_center: bool, left_indent: f32) {
        let indent = indent_em * size;
        let lines = wrap(self.font, text, size,
                         self.m.text_width() - left_indent, indent);
        let total = lines.len();
        // Orphan: only one line fits here but paragraph continues.
        if total > 1 && !self.page_empty() {
            let fits = (self.remaining() / line_h).floor() as usize;
            if fits == 1 {
                self.new_page(PageKind::Body);
            }
        }
        for (i, line) in lines.into_iter().enumerate() {
            let left = total - i;
            // Widow: exactly one line would spill to the next page;
            // break one line earlier so two lines travel together.
            if left == 2 && total > 2 && !self.page_empty()
                && self.remaining() < line_h * 2.0 && self.remaining() >= line_h {
                self.new_page(PageKind::Body);
            }
            if self.remaining() < line_h && !self.page_empty() {
                self.new_page(PageKind::Body);
            }
            let line_indent = if i == 0 { indent } else { 0.0 };
            let x = if align_center {
                self.m.margin_left + (self.m.text_width() - self.font.text_width_pt(&line, size)) / 2.0
            } else {
                self.m.margin_left + left_indent + line_indent
            };
            if !line.trim().is_empty() {
                self.push_text(size, x.max(self.m.margin_left), line, false);
            }
            self.y_top += line_h;
        }
    }
}

pub fn build_pdf_book(doc: &BookDoc, opts: &ExportOptions) -> Result<(Vec<u8>, PdfCheck, String)> {
    let used = doc.used_chars(opts);
    let font = embed_subset(&used)?;
    let m = opts.metrics();

    // ---- collect images (cover first, then body in order) ----
    let mut images: Vec<BookImage> = Vec::new();
    if let Some(cover) = &doc.cover_image {
        images.push(cover.clone());
    }
    for ch in &doc.chapters {
        for block in &ch.blocks {
            if let Block::Image(img) = block {
                images.push(img.clone());
            }
        }
    }
    let cover_img_index = if doc.cover_image.is_some() { Some(0usize) } else { None };
    let mut body_img_cursor = usize::from(doc.cover_image.is_some());

    // ---- cover page ----
    let mut front_pages: Vec<Page> = Vec::new();
    if opts.cover {
        let mut page = Page::new(PageKind::Cover, None);
        let mut y = m.margin_top + m.text_height() * 0.16;
        if let Some(idx) = cover_img_index {
            let (w, h) = image_display_pt(&images[idx], &m);
            let x = m.margin_left + (m.text_width() - w) / 2.0;
            page.items.push(Draw::Image {
                img_index: idx, x, y: m.page_h - y - h, w, h,
            });
            y += h + 36.0;
        }
        let title_lines = wrap(&font, &doc.title, m.title_pt, m.text_width(), 0.0);
        for line in title_lines {
            let x = m.margin_left + (m.text_width() - font.text_width_pt(&line, m.title_pt)) / 2.0;
            page.items.push(Draw::Text {
                size: m.title_pt, x: x.max(m.margin_left),
                y: m.page_h - y - m.title_pt, text: line, gray: false,
            });
            y += m.title_pt * 1.5;
        }
        let cover_author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
        if opts.cover_template != "title-only" && !cover_author.is_empty() {
            y += 12.0;
            let size = m.body_pt + 2.0;
            let x = m.margin_left + (m.text_width() - font.text_width_pt(cover_author, size)) / 2.0;
            page.items.push(Draw::Text {
                size, x: x.max(m.margin_left), y: m.page_h - y - size,
                text: cover_author.to_string(), gray: false,
            });
            y += size * 1.8;
        }
        if opts.cover_template == "classic" && !doc.description.trim().is_empty() {
            y += 24.0;
            for line in wrap(&font, doc.description.trim(), m.body_pt + 1.0, m.text_width() * 0.8, 0.0) {
                let size = m.body_pt + 1.0;
                let x = m.margin_left + (m.text_width() - font.text_width_pt(&line, size)) / 2.0;
                page.items.push(Draw::Text {
                    size, x: x.max(m.margin_left), y: m.page_h - y - size, text: line, gray: true,
                });
                y += size * 1.8;
            }
        }
        front_pages.push(page);
    }

    // ---- body layout (before TOC so chapter start pages are known) ----
    let mut layout = Layout {
        font: &font, m, pages: Vec::new(),
        y_top: m.margin_top, chapter: None,
    };
    layout.new_page(PageKind::Body);
    if !opts.cover {
        // Title block at the top of the first page (legacy behaviour).
        layout.paragraph(&doc.title, m.title_pt * 0.8, m.title_pt * 1.2, 0.0, true);
        layout.y_top += 6.0;
        if !doc.description.trim().is_empty() {
            layout.paragraph(doc.description.trim(), m.body_pt, m.line_height(), 0.0, true);
        }
        layout.y_top += 12.0;
    }
    let mut endnotes: Vec<String> = Vec::new();
    let mut chapter_start: Vec<usize> = Vec::new(); // index into layout.pages
    for ch in &doc.chapters {
        if opts.chapter_page_break && !layout.page_empty() {
            layout.new_page(PageKind::Body);
        }
        // Keep heading with at least two body lines.
        let heading_h = m.heading_pt * 1.6 + 14.0;
        if layout.remaining() < heading_h + m.line_height() * 2.0 && !layout.page_empty() {
            layout.new_page(PageKind::Body);
        }
        layout.chapter = Some(ch.title.clone());
        if let Some(page) = layout.pages.last_mut() {
            page.chapter = Some(ch.title.clone());
        }
        chapter_start.push(layout.pages.len() - 1);
        layout.y_top += 8.0;
        layout.paragraph(&ch.title, m.heading_pt, m.heading_pt * 1.5, 0.0, false);
        layout.y_top += 10.0;
        for block in &ch.blocks {
            match block {
                Block::Para(text) => {
                    layout.paragraph(
                        text, m.body_pt, m.line_height(),
                        m.first_line_indent_em, false,
                    );
                    layout.y_top += m.para_space_after_pt;
                }
                Block::SceneHeading(text) => {
                    if opts.scene_page_break && !layout.page_empty() {
                        layout.new_page(PageKind::Body);
                    }
                    // keep heading with following lines
                    if layout.remaining() < m.heading_pt * 1.5 + m.line_height() * 2.0
                        && !layout.page_empty() {
                        layout.new_page(PageKind::Body);
                    }
                    layout.y_top += 6.0;
                    layout.paragraph(text, m.heading_pt - 2.0,
                        (m.heading_pt - 2.0) * 1.5, 0.0, false);
                    layout.y_top += 6.0;
                }
                Block::Quote(text) => {
                    layout.paragraph_indented(text, m.body_pt, m.line_height(),
                        0.0, false, m.body_pt * 2.0);
                    layout.y_top += m.para_space_after_pt;
                }
                Block::Separator(text) => {
                    layout.y_top += 6.0;
                    layout.paragraph(
                        if text.trim().is_empty() { "* * *" } else { text },
                        m.body_pt, m.line_height(), 0.0, true);
                    layout.y_top += 6.0;
                }
                Block::Table(rows) => {
                    for row in rows {
                        layout.paragraph(&row.join(" | "), m.body_pt - 1.0,
                            m.line_height(), 0.0, false);
                    }
                    layout.y_top += 6.0;
                }
                Block::Footnote { label, text } => {
                    match opts.footnote_mode.as_str() {
                        "footnote" => {
                            if let Some(page) = layout.pages.last_mut() {
                                page.footnotes.push(format!("[{label}] {text}"));
                            }
                        }
                        "endnote" => endnotes.push(format!("[{label}] {text}")),
                        _ => {}
                    }
                }
                Block::Image(img) => {
                    let idx = body_img_cursor;
                    body_img_cursor += 1;
                    if opts.image_mode == "omit" {
                        layout.paragraph(&format!("[图片：{}]", img.alt),
                            m.body_pt - 2.0, m.line_height(), 0.0, true);
                        continue;
                    }
                    let (w, h) = image_display_pt(img, &m);
                    if layout.remaining() < h + 8.0 && !layout.page_empty() {
                        layout.new_page(PageKind::Body);
                    }
                    let x = m.margin_left + (m.text_width() - w) / 2.0;
                    let y = m.page_h - layout.y_top - h;
                    if let Some(page) = layout.pages.last_mut() {
                        page.items.push(Draw::Image { img_index: idx, x, y, w, h });
                    }
                    layout.y_top += h + 6.0;
                    if !img.alt.trim().is_empty() {
                        layout.paragraph(img.alt.trim(), m.body_pt - 2.0, (m.body_pt - 2.0) * 1.5, 0.0, true);
                    }
                    layout.y_top += 6.0;
                }
            }
        }
        layout.y_top += 10.0;
    }
    if !endnotes.is_empty() {
        if !layout.page_empty() { layout.new_page(PageKind::Body); }
        layout.chapter = Some("尾注".into());
        layout.paragraph("尾注", m.heading_pt, m.heading_pt * 1.5, 0.0, false);
        layout.y_top += 10.0;
        for note in &endnotes {
            layout.paragraph(note, m.body_pt - 1.0, m.line_height(), 0.0, false);
        }
    }
    // Footnotes at page bottoms (above footer), small gray text.
    let mut body_pages = layout.pages;
    for page in body_pages.iter_mut() {
        if page.footnotes.is_empty() { continue; }
        let size = (m.body_pt - 2.5).max(7.0);
        let mut y = m.margin_bottom + 6.0
            + size * 1.4 * page.footnotes.len() as f32;
        for note in page.footnotes.clone() {
            for line in wrap(&font, &note, size, m.text_width(), 0.0) {
                page.items.push(Draw::Text {
                    size, x: m.margin_left, y, text: line, gray: true,
                });
                y -= size * 1.4;
            }
        }
    }

    // ---- TOC pages (now that chapter start pages are known) ----
    let toc_line_h = m.body_pt * 1.9;
    let toc_lines_per_page = (m.text_height() / toc_line_h).floor().max(1.0) as usize;
    let toc_page_count = if opts.toc && !doc.chapters.is_empty() {
        doc.chapters.len().div_ceil(toc_lines_per_page)
    } else {
        0
    };
    let front_count = front_pages.len() + toc_page_count;
    let mut toc_pages: Vec<Page> = Vec::new();
    if toc_page_count > 0 {
        for chunk_start in (0..doc.chapters.len()).step_by(toc_lines_per_page) {
            let mut page = Page::new(PageKind::Toc, None);
            let mut y = m.margin_top;
            if chunk_start == 0 {
                let size = m.heading_pt;
                let x = m.margin_left + (m.text_width() - font.text_width_pt("目录", size)) / 2.0;
                page.items.push(Draw::Text {
                    size, x, y: m.page_h - y - size, text: "目录".into(), gray: false,
                });
                y += size * 2.2;
            }
            for (i, ch) in doc.chapters.iter().enumerate().skip(chunk_start).take(toc_lines_per_page) {
                let page_no = front_count + chapter_start[i] + 1;
                let num = page_no.to_string();
                let num_w = font.text_width_pt(&num, m.body_pt);
                // Title left, dotted leader, page number right.
                let title_w = font.text_width_pt(&ch.title, m.body_pt);
                let dots_w = m.text_width() - title_w - num_w - 12.0;
                let dot_w = font.char_width_pt('·', m.body_pt).max(1.0);
                let dots = "·".repeat((dots_w / dot_w).max(0.0) as usize);
                let baseline = m.page_h - y - m.body_pt;
                page.items.push(Draw::Text {
                    size: m.body_pt, x: m.margin_left, y: baseline,
                    text: format!("{} {}", ch.title, dots), gray: false,
                });
                page.items.push(Draw::Text {
                    size: m.body_pt, x: m.margin_left + m.text_width() - num_w,
                    y: baseline, text: num, gray: false,
                });
                page.links.push((m.margin_left, baseline - 2.0,
                    m.text_width(), m.body_pt + 4.0,
                    front_count + chapter_start[i]));
                y += toc_line_h;
                if opts.toc_depth >= 2 {
                    for block in &ch.blocks {
                        if let Block::SceneHeading(t) = block {
                            let b2 = m.page_h - y - m.body_pt;
                            page.items.push(Draw::Text {
                                size: m.body_pt - 1.0,
                                x: m.margin_left + m.body_pt * 2.0, y: b2,
                                text: t.clone(), gray: true,
                            });
                            page.links.push((m.margin_left, b2 - 2.0,
                                m.text_width(), m.body_pt + 4.0,
                                front_count + chapter_start[i]));
                            y += toc_line_h;
                        }
                    }
                }
            }
            toc_pages.push(page);
        }
    }

    let mut pages: Vec<Page> = Vec::new();
    pages.extend(front_pages);
    pages.extend(toc_pages);
    pages.extend(body_pages);

    // ---- header/footer (not on cover: cover has no page number) ----
    if opts.header_footer {
        for (i, page) in pages.iter_mut().enumerate() {
            if page.kind == PageKind::Cover {
                continue;
            }
            let size = 9.0f32;
            let header_y = m.page_h - m.margin_top + 22.0;
            let chapter = match page.kind {
                PageKind::Toc => "目录".to_string(),
                _ => page.chapter.clone().unwrap_or_default(),
            };
            let ctx = super::compile::PlaceholderCtx {
                project_title: doc.title.clone(),
                author: opts.effective_author().to_string(),
                chapter_title: chapter.clone(),
                page: i + 1,
                date: super::compile::date_string(crate::store::util::now_secs_pub()),
                version: opts.version_label.clone(),
                word_count: doc.total_chars(),
                ..Default::default()
            };
            let header_text = super::compile::expand_placeholders(&opts.header_template, &ctx);
            let even = (i + 1) % 2 == 0;
            // Odd/even: even pages mirror header alignment and show
            // chapter title when the template is just the book title.
            let (left, right) = if opts.odd_even_header && even {
                (chapter.clone(), header_text.clone())
            } else {
                (header_text.clone(),
                 if chapter != header_text { chapter.clone() } else { String::new() })
            };
            if !left.is_empty() {
                page.items.push(Draw::Text {
                    size, x: m.margin_left, y: header_y, text: left, gray: true,
                });
            }
            if !right.is_empty() {
                let w = font.text_width_pt(&right, size);
                page.items.push(Draw::Text {
                    size, x: m.margin_left + m.text_width() - w, y: header_y,
                    text: right, gray: true,
                });
            }
            let footer_text = super::compile::expand_placeholders(&opts.footer_template, &ctx);
            if !footer_text.trim().is_empty() {
                let w = font.text_width_pt(&footer_text, size);
                let x = if opts.odd_even_header {
                    if even { m.margin_left } else { m.margin_left + m.text_width() - w }
                } else { (m.page_w - w) / 2.0 };
                page.items.push(Draw::Text {
                    size, x, y: m.margin_bottom - 30.0,
                    text: footer_text, gray: true,
                });
            }
        }
    }

    let bytes = assemble_pdf(doc, &font, &m, &pages, &images, &chapter_start, front_count);
    let check = verify_pdf(&bytes)?;
    let mut note = format!(
        "{} 子集 {} 字节 / {} 字形（源字体 {}）",
        font.family,
        font.subset_bytes.len(),
        font.glyph_count(),
        font.source
    );
    if !font.missing.is_empty() {
        note.push_str(&format!(
            "；{} 个字符字体无字形已用 □ 代替：{}",
            font.missing.len(),
            font.missing.iter().take(20).collect::<String>()
        ));
    }
    Ok((bytes, check, note))
}

fn hex_cids(font: &EmbeddedFont, text: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for c in text.chars() {
        let cid = font.cid_of.get(&c).copied().unwrap_or(0);
        for shift in [12, 8, 4, 0] {
            out.push(HEX[((cid >> shift) & 0xF) as usize] as char);
        }
    }
}

fn pdf_string_utf16be(s: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in s.encode_utf16() {
        out.push_str(&format!("{unit:04X}"));
    }
    out.push('>');
    out
}

/// Decode a PNG to raw RGB (8-bit, non-interlaced; gray/RGB/palette/
/// gray+alpha/RGBA, alpha composited on white). Returns None for
/// anything else — the caller then skips the image in PDF only.
fn decode_png_rgb(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut w, mut h) = (0u32, 0u32);
    let (mut bit_depth, mut color_type, mut interlace) = (0u8, 0u8, 0u8);
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data = bytes.get(pos + 8..pos + 8 + len)?;
        match kind {
            b"IHDR" => {
                w = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                h = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                bit_depth = data[8];
                color_type = data[9];
                interlace = data[12];
            }
            b"PLTE" => {
                palette = data.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    if bit_depth != 8 || interlace != 0 || w == 0 || h == 0 {
        return None;
    }
    let channels = match color_type {
        0 => 1, // gray
        2 => 3, // rgb
        3 => 1, // palette
        4 => 2, // gray+alpha
        6 => 4, // rgba
        _ => return None,
    };
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&idat[..]).read_to_end(&mut raw).ok()?;
    let stride = w as usize * channels;
    if raw.len() < (stride + 1) * h as usize {
        return None;
    }
    // Unfilter.
    let mut img = vec![0u8; stride * h as usize];
    for row in 0..h as usize {
        let filter = raw[row * (stride + 1)];
        let src = &raw[row * (stride + 1) + 1..(row + 1) * (stride + 1)];
        let (prev, cur) = img.split_at_mut(row * stride);
        let cur = &mut cur[..stride];
        let prev: &[u8] = if row == 0 { &[] } else { &prev[(row - 1) * stride..] };
        for i in 0..stride {
            let left = if i >= channels { cur[i - channels] } else { 0 };
            let up = if row == 0 { 0 } else { prev[i] };
            let up_left = if row == 0 || i < channels { 0 } else { prev[i - channels] };
            let recon = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(left),
                2 => src[i].wrapping_add(up),
                3 => src[i].wrapping_add(((left as u16 + up as u16) / 2) as u8),
                4 => {
                    let p = left as i32 + up as i32 - up_left as i32;
                    let (pa, pb, pc) = ((p - left as i32).abs(), (p - up as i32).abs(), (p - up_left as i32).abs());
                    let pred = if pa <= pb && pa <= pc { left } else if pb <= pc { up } else { up_left };
                    src[i].wrapping_add(pred)
                }
                _ => return None,
            };
            cur[i] = recon;
        }
    }
    // Convert to RGB.
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    match color_type {
        0 => for &g in &img { rgb.extend_from_slice(&[g, g, g]); },
        2 => rgb = img,
        3 => for &idx in &img {
            rgb.extend_from_slice(&palette.get(idx as usize).copied().unwrap_or([255, 255, 255]));
        },
        4 => for pair in img.chunks_exact(2) {
            let (g, a) = (pair[0] as u16, pair[1] as u16);
            let v = ((g * a + 255 * (255 - a)) / 255) as u8;
            rgb.extend_from_slice(&[v, v, v]);
        },
        6 => for px in img.chunks_exact(4) {
            let a = px[3] as u16;
            for &c in &px[0..3] {
                rgb.push(((c as u16 * a + 255 * (255 - a)) / 255) as u8);
            }
        },
        _ => return None,
    }
    Some((w, h, rgb))
}

fn assemble_pdf(
    doc: &BookDoc,
    font: &EmbeddedFont,
    m: &TemplateMetrics,
    pages: &[Page],
    images: &[BookImage],
    chapter_start: &[usize],
    front_count: usize,
) -> Vec<u8> {
    // Object plan:
    //  1 catalog, 2 pages, 3 Type0 font, 4 CIDFont, 5 descriptor,
    //  6 font file, 7 ToUnicode, 8 info, 9 outlines root,
    //  10.. outline items (one per chapter), then image XObjects,
    //  then per page: page + content.
    let outline_first = 10usize;
    let image_first = outline_first + doc.chapters.len();
    let page_first = image_first + images.len();
    let page_obj = |i: usize| page_first + i * 2;

    let mut objects: Vec<Vec<u8>> = Vec::new();
    let push = |objects: &mut Vec<Vec<u8>>, body: Vec<u8>| objects.push(body);

    // 1 catalog (+ outlines when there are chapters)
    let outlines_ref = if doc.chapters.is_empty() {
        String::new()
    } else {
        " /Outlines 9 0 R /PageMode /UseOutlines".to_string()
    };
    push(&mut objects, format!(
        "<< /Type /Catalog /Pages 2 0 R /Lang (zh-CN){outlines_ref} >>"
    ).into_bytes());
    // 2 pages
    let kids = (0..pages.len()).map(|i| format!("{} 0 R", page_obj(i))).collect::<Vec<_>>().join(" ");
    push(&mut objects, format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes());
    // 3 Type0
    push(&mut objects, format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H \
         /DescendantFonts [4 0 R] /ToUnicode 7 0 R >>",
        font.base_font
    ).into_bytes());
    // 4 CIDFont
    let subtype = if font.is_cff { "CIDFontType0" } else { "CIDFontType2" };
    let cid_to_gid = if font.is_cff { "" } else { " /CIDToGIDMap /Identity" };
    let widths = font.widths.iter().map(|w| format!("{:.0}", w)).collect::<Vec<_>>().join(" ");
    push(&mut objects, format!(
        "<< /Type /Font /Subtype /{subtype} /BaseFont /{} \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
         /FontDescriptor 5 0 R /DW 1000 /W [0 [{widths}]]{cid_to_gid} >>",
        font.base_font
    ).into_bytes());
    // 5 descriptor
    let font_file_key = if font.is_cff { "FontFile3" } else { "FontFile2" };
    push(&mut objects, format!(
        "<< /Type /FontDescriptor /FontName /{} /Flags 6 \
         /FontBBox [{} {} {} {}] /Ascent {} /Descent {} /CapHeight {} \
         /ItalicAngle 0 /StemV 80 /{font_file_key} 6 0 R >>",
        font.base_font, font.bbox[0], font.bbox[1], font.bbox[2], font.bbox[3],
        font.ascent, font.descent, font.cap_height
    ).into_bytes());
    // 6 font file stream (compressed subset)
    {
        let packed = zlib_compress(&font.subset_bytes);
        let subtype_entry = if font.is_cff { " /Subtype /OpenType" } else { "" };
        let length1 = if font.is_cff {
            String::new()
        } else {
            format!(" /Length1 {}", font.subset_bytes.len())
        };
        let mut obj = format!(
            "<< /Length {} /Filter /FlateDecode{subtype_entry}{length1} >>\nstream\n",
            packed.len()
        ).into_bytes();
        obj.extend_from_slice(&packed);
        obj.extend_from_slice(b"\nendstream");
        push(&mut objects, obj);
    }
    // 7 ToUnicode
    {
        let mut cmap = String::with_capacity(font.glyph_count() * 24 + 512);
        cmap.push_str(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
             /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
             /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
             1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        let entries: Vec<(u16, char)> = font
            .unicode_of_cid
            .iter()
            .enumerate()
            .skip(1)
            .map(|(cid, &c)| (cid as u16, c))
            .collect();
        for chunk in entries.chunks(100) {
            cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
            for (cid, c) in chunk {
                let mut utf16 = String::new();
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    utf16.push_str(&format!("{unit:04X}"));
                }
                cmap.push_str(&format!("<{cid:04X}> <{utf16}>\n"));
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        let packed = zlib_compress(cmap.as_bytes());
        let mut obj = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", packed.len()).into_bytes();
        obj.extend_from_slice(&packed);
        obj.extend_from_slice(b"\nendstream");
        push(&mut objects, obj);
    }
    // 8 info (metadata; author omitted when anonymous — doc.author
    // is already stripped by the compile layer in that case)
    push(&mut objects, format!(
        "<< /Title {} /Author {} /Subject {} /Keywords {} \
         /Producer (Novel Studio) /Creator (Novel Studio) >>",
        pdf_string_utf16be(&doc.title),
        pdf_string_utf16be(&doc.author),
        pdf_string_utf16be(&doc.description),
        pdf_string_utf16be(&doc.keywords)
    ).into_bytes());
    // 9 outlines root
    if doc.chapters.is_empty() {
        push(&mut objects, b"<< /Type /Outlines /Count 0 >>".to_vec());
    } else {
        push(&mut objects, format!(
            "<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>",
            outline_first,
            outline_first + doc.chapters.len() - 1,
            doc.chapters.len()
        ).into_bytes());
        for (i, ch) in doc.chapters.iter().enumerate() {
            let page_idx = front_count + chapter_start[i];
            let prev = if i > 0 { format!(" /Prev {} 0 R", outline_first + i - 1) } else { String::new() };
            let next = if i + 1 < doc.chapters.len() {
                format!(" /Next {} 0 R", outline_first + i + 1)
            } else {
                String::new()
            };
            push(&mut objects, format!(
                "<< /Title {} /Parent 9 0 R{prev}{next} \
                 /Dest [{} 0 R /XYZ 0 {:.0} 0] >>",
                pdf_string_utf16be(&ch.title),
                page_obj(page_idx),
                m.page_h
            ).into_bytes());
        }
    }
    // image XObjects
    let mut image_obj_ids: Vec<Option<usize>> = Vec::new();
    for (i, img) in images.iter().enumerate() {
        let obj_id = image_first + i;
        let body: Option<Vec<u8>> = match img.ext.as_str() {
            "jpg" | "jpeg" => {
                // Embed the JPEG stream as-is (DCTDecode).
                let comps = jpeg_components(&img.bytes).unwrap_or(3);
                let space = match comps {
                    1 => "/DeviceGray",
                    3 => "/DeviceRGB",
                    _ => "",
                };
                if space.is_empty() {
                    None
                } else {
                    let mut obj = format!(
                        "<< /Type /XObject /Subtype /Image /Width {} /Height {} \
                         /ColorSpace {space} /BitsPerComponent 8 /Filter /DCTDecode \
                         /Length {} >>\nstream\n",
                        img.width_px, img.height_px, img.bytes.len()
                    ).into_bytes();
                    obj.extend_from_slice(&img.bytes);
                    obj.extend_from_slice(b"\nendstream");
                    Some(obj)
                }
            }
            "png" => decode_png_rgb(&img.bytes).map(|(w, h, rgb)| {
                let packed = zlib_compress(&rgb);
                let mut obj = format!(
                    "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
                     /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode \
                     /Length {} >>\nstream\n",
                    packed.len()
                ).into_bytes();
                obj.extend_from_slice(&packed);
                obj.extend_from_slice(b"\nendstream");
                obj
            }),
            _ => None, // GIF etc.: DOCX/ODT only (documented)
        };
        match body {
            Some(b) => {
                push(&mut objects, b);
                image_obj_ids.push(Some(obj_id));
            }
            None => {
                // Placeholder object keeps numbering stable; the draw
                // item is skipped because image_obj_ids is None.
                push(&mut objects, b"<< /Type /XObject /Subtype /Form /BBox [0 0 0 0] /Length 0 >>\nstream\n\nendstream".to_vec());
                image_obj_ids.push(None);
            }
        }
    }
    // pages + contents
    for (i, page) in pages.iter().enumerate() {
        let content_id = page_obj(i) + 1;
        let xobjects = image_obj_ids
            .iter()
            .enumerate()
            .filter_map(|(idx, id)| id.map(|id| format!("/Im{idx} {id} 0 R")))
            .collect::<Vec<_>>()
            .join(" ");
        let annots = if page.links.is_empty() {
            String::new()
        } else {
            let items: Vec<String> = page.links.iter().map(|(x, y, w, h, target)| {
                format!("<< /Type /Annot /Subtype /Link \
                         /Rect [{x:.1} {y:.1} {:.1} {:.1}] /Border [0 0 0] \
                         /Dest [{} 0 R /XYZ 0 {:.0} 0] >>",
                        x + w, y + h, page_obj(*target), m.page_h)
            }).collect();
            format!(" /Annots [{}]", items.join(" "))
        };
        push(&mut objects, format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] \
             /Resources << /Font << /F1 3 0 R >> /XObject << {xobjects} >> >> \
             /Contents {content_id} 0 R{annots} >>",
            m.page_w, m.page_h
        ).into_bytes());
        let mut content = String::with_capacity(page.items.len() * 96);
        for item in &page.items {
            match item {
                Draw::Text { size, x, y, text, gray } => {
                    if text.is_empty() {
                        continue;
                    }
                    if *gray {
                        content.push_str("0.45 g\n");
                    }
                    content.push_str(&format!("BT /F1 {size:.1} Tf 1 0 0 1 {x:.1} {y:.1} Tm <"));
                    hex_cids(font, text, &mut content);
                    content.push_str("> Tj ET\n");
                    if *gray {
                        content.push_str("0 g\n");
                    }
                }
                Draw::Image { img_index, x, y, w, h } => {
                    if image_obj_ids.get(*img_index).copied().flatten().is_some() {
                        content.push_str(&format!(
                            "q {w:.1} 0 0 {h:.1} {x:.1} {y:.1} cm /Im{img_index} Do Q\n"
                        ));
                    }
                }
            }
        }
        let packed = zlib_compress(content.as_bytes());
        let mut obj = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", packed.len()).into_bytes();
        obj.extend_from_slice(&packed);
        obj.extend_from_slice(b"\nendstream");
        push(&mut objects, obj);
    }

    // assemble with xref
    let mut out = Vec::with_capacity(objects.iter().map(|o| o.len() + 24).sum());
    out.extend_from_slice(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!(
        "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
        objects.len() + 1
    ).as_bytes());
    out
}

fn jpeg_components(bytes: &[u8]) -> Option<u8> {
    let mut i = 2usize;
    while i + 9 <= bytes.len() {
        if bytes[i] != 0xFF {
            return None;
        }
        let marker = bytes[i + 1];
        let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
            return Some(bytes[i + 9]);
        }
        i += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> BookDoc {
        BookDoc {
            title: "雾港来信".into(),
            description: "一封迟到了十年的信。".into(),
            cover_image: None,
            chapters: vec![
                BookChapter {
                    title: "第1章 雾港".into(),
                    blocks: vec![
                        Block::Para("雾从海面上漫过来的时候，林晚舟正站在防波堤的尽头。她数了数口袋里的船票，一共三张。".into()),
                        Block::Para("远处，灯塔的光一明一灭，像谁在雾里眨眼睛。".repeat(30)),
                    ],
                },
                BookChapter {
                    title: "第2章 灯塔".into(),
                    blocks: vec![Block::Para("灯塔守夜人老陈说，雾里有人喊他的名字。".repeat(20))],
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn pdf_embeds_subset_font_and_passes_self_check() {
        let doc = sample_doc();
        let opts = ExportTemplate::Submission.default_options();
        match build_pdf_book(&doc, &opts) {
            Ok((bytes, check, note)) => {
                assert!(check.has_embedded_font && check.has_tounicode && check.uses_identity_h);
                // cover + toc + >=2 body pages (chapter break)
                assert!(check.pages >= 4, "pages={} note={note}", check.pages);
                let text = String::from_utf8_lossy(&bytes);
                assert!(!text.contains("STSong-Light"));
                assert!(text.contains("/FontFile3") || text.contains("/FontFile2"));
                assert!(text.contains("/Outlines"));
                // Whole file (incl. subset) stays small for a short book.
                assert!(bytes.len() < 300_000, "pdf too large: {}", bytes.len());
                // verify_pdf is the same check the exporter runs.
                assert_eq!(verify_pdf(&bytes).unwrap().pages, check.pages);
            }
            Err(e) => {
                // Only acceptable failure: no CJK font on this machine.
                assert!(e.to_string().contains("中文字体"), "{e}");
            }
        }
    }

    #[test]
    fn verify_pdf_rejects_unembedded_font() {
        let fake = b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\n\
                     << /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H >>\n%%EOF";
        assert!(verify_pdf(fake).is_err());
    }

    #[test]
    fn png_decode_rgb_and_rgba() {
        // Build tiny PNGs with flate2 zlib + stored filter-0 rows.
        fn make_png(w: u32, h: u32, color_type: u8, rows: &[u8]) -> Vec<u8> {
            fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
                let mut out = (data.len() as u32).to_be_bytes().to_vec();
                out.extend_from_slice(kind);
                out.extend_from_slice(data);
                let mut crc_data = kind.to_vec();
                crc_data.extend_from_slice(data);
                out.extend_from_slice(&crate::export::zip::crc32(&crc_data).to_be_bytes());
                out
            }
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&w.to_be_bytes());
            ihdr.extend_from_slice(&h.to_be_bytes());
            ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]);
            let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
            png.extend(chunk(b"IHDR", &ihdr));
            png.extend(chunk(b"IDAT", &zlib_compress(rows)));
            png.extend(chunk(b"IEND", &[]));
            png
        }
        // 2x1 RGB red, green
        let png = make_png(2, 1, 2, &[0, 255, 0, 0, 0, 255, 0]);
        let (w, h, rgb) = decode_png_rgb(&png).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgb, vec![255, 0, 0, 0, 255, 0]);
        // 1x1 RGBA half-transparent black on white -> mid gray
        let png = make_png(1, 1, 6, &[0, 0, 0, 0, 128]);
        let (_, _, rgb) = decode_png_rgb(&png).unwrap();
        assert!(rgb.iter().all(|&v| (120..=135).contains(&v)), "{rgb:?}");
        // Sub filter: second pixel stored as delta.
        let png = make_png(2, 1, 2, &[1, 10, 20, 30, 5, 5, 5]);
        let (_, _, rgb) = decode_png_rgb(&png).unwrap();
        assert_eq!(rgb, vec![10, 20, 30, 15, 25, 35]);
    }
}
