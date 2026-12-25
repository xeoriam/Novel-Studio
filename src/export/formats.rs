//! Additional formats (v0.9.0 upper, R-21): EPUB 3 export/import,
//! RTF export/import, HTML export (single-file / per-chapter) and
//! import, Fountain export/import, the Markdown extension syntax
//! (docs/MARKDOWN-EXT.md) parser/serializer, and post-export
//! structural validation for DOCX/ODT/EPUB (R-20).

use super::import::{ImportedBook, ImportedChapter, ImportedScene};
use super::model::*;
use super::zip::{read_zip, xml_escape, zip_write, ZipEntry};
use anyhow::{Context, Result};

fn esc(s: &str) -> String { xml_escape(s) }

fn block_html(block: &Block, opts: &ExportOptions, img_src: &dyn Fn(&BookImage) -> String) -> String {
    match block {
        Block::Para(t) => format!("<p>{}</p>", esc(t)),
        Block::SceneHeading(t) => format!("<h2>{}</h2>", esc(t)),
        Block::Quote(t) => format!("<blockquote><p>{}</p></blockquote>", esc(t)),
        Block::Separator(t) => {
            if t.trim().is_empty() { "<hr/>".into() }
            else { format!("<p class=\"separator\">{}</p>", esc(t)) }
        }
        Block::Table(rows) => {
            let mut s = String::from("<table>");
            for (i, row) in rows.iter().enumerate() {
                s.push_str("<tr>");
                for cell in row {
                    if i == 0 { s.push_str(&format!("<th>{}</th>", esc(cell))); }
                    else { s.push_str(&format!("<td>{}</td>", esc(cell))); }
                }
                s.push_str("</tr>");
            }
            s.push_str("</table>");
            s
        }
        Block::Image(img) => {
            if opts.image_mode == "omit" {
                return format!("<!-- image omitted: {} -->", esc(&img.alt));
            }
            format!("<figure><img src=\"{}\" alt=\"{}\"/>{}</figure>",
                esc(&img_src(img)), esc(&img.alt),
                if img.alt.trim().is_empty() { String::new() }
                else { format!("<figcaption>{}</figcaption>", esc(img.alt.trim())) })
        }
        Block::Footnote { label, text } => match opts.footnote_mode.as_str() {
            "none" => String::new(),
            "endnote" => format!("<aside class=\"endnote\" id=\"en-{}\"><p>[{}] {}</p></aside>",
                esc(label), esc(label), esc(text)),
            _ => format!("<aside class=\"footnote\" id=\"fn-{}\"><p>[{}] {}</p></aside>",
                esc(label), esc(label), esc(text)),
        },
    }
}

fn css(opts: &ExportOptions) -> String {
    let m = opts.metrics();
    format!(
        "body{{font-family:'{}','{}',serif;font-size:{:.1}pt;line-height:{:.2};}}\
         h1{{font-size:{:.0}pt;}}h2{{font-size:{:.0}pt;}}\
         p{{text-indent:{}em;margin:0 0 {:.0}pt 0;text-align:justify;}}\
         blockquote{{margin-left:2em;color:#444;}}\
         .separator{{text-align:center;text-indent:0;}}\
         figure{{text-align:center;}}img{{max-width:100%;}}\
         table{{border-collapse:collapse;}}td,th{{border:1px solid #999;padding:4px;}}\
         .footnote,.endnote{{font-size:0.85em;color:#444;}}",
        opts.font_family, opts.latin_font_family, m.body_pt, m.line_spacing,
        m.heading_pt + 4.0, m.heading_pt, m.first_line_indent_em, m.para_space_after_pt)
}

// ------------------------------------------------------------------ EPUB

pub struct EpubFont {
    pub bytes: Vec<u8>,
    pub family: String,
    pub note: String,
}

/// Build an EPUB 3 package: mimetype first + stored, container.xml,
/// OPF with metadata/cover, nav.xhtml (TOC depth honoured), one
/// XHTML per chapter, embedded images and (when supplied) an
/// embedded subset CJK font with @font-face. Font subsetting itself
/// lives in `font.rs`; licence note goes to the manifest.
pub fn build_epub(doc: &BookDoc, opts: &ExportOptions, font: Option<&EpubFont>) -> Vec<u8> {
    let lang = if doc.language.is_empty() { &opts.language } else { &doc.language };
    let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    // deterministic identifier from title+author
    let mut h: u64 = 0xcbf29ce484222325;
    for b in format!("{}|{}", doc.title, author).bytes() {
        h ^= b as u64; h = h.wrapping_mul(0x100000001b3);
    }
    let ident = format!("urn:novel-studio:{h:016x}");
    let mut images: Vec<&BookImage> = Vec::new();
    if let Some(c) = &doc.cover_image { images.push(c); }
    for ch in &doc.chapters {
        for b in &ch.blocks { if let Block::Image(i) = b { images.push(i); } }
    }
    let img_name = |idx: usize, img: &BookImage| format!("images/image{}.{}", idx + 1, img.ext);
    let mut img_cursor = usize::from(doc.cover_image.is_some());

    let mut chapter_files: Vec<(String, String)> = Vec::new();
    for (ci, ch) in doc.chapters.iter().enumerate() {
        let mut body = format!("<h1 id=\"ch{}\">{}</h1>", ci + 1, esc(&ch.title));
        for block in &ch.blocks {
            if let Block::Image(img) = block {
                let idx = img_cursor; img_cursor += 1;
                body.push_str(&block_html(block, opts, &|_| img_name(idx, img)));
            } else {
                body.push_str(&block_html(block, opts, &|_| String::new()));
            }
        }
        chapter_files.push((format!("chapter{:03}.xhtml", ci + 1), format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\" lang=\"{lang}\">\
             <head><title>{}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/></head>\
             <body>{body}</body></html>", esc(&ch.title))));
    }

    let cover_xhtml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\" lang=\"{lang}\">\
         <head><title>{}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/></head><body>{}\
         <h1 class=\"title\">{}</h1>{}{}</body></html>",
        esc(&doc.title),
        doc.cover_image.as_ref().map(|c| format!(
            "<figure><img src=\"{}\" alt=\"{}\"/></figure>", img_name(0, c), esc(&c.alt)))
            .unwrap_or_default(),
        esc(&doc.title),
        if author.is_empty() { String::new() } else { format!("<p class=\"author\">{}</p>", esc(author)) },
        if doc.description.trim().is_empty() { String::new() }
            else { format!("<p class=\"description\">{}</p>", esc(doc.description.trim())) },
    );

    // nav (TOC depth 2 includes scene headings)
    let mut nav_items = String::new();
    for (ci, ch) in doc.chapters.iter().enumerate() {
        nav_items.push_str(&format!("<li><a href=\"chapter{:03}.xhtml\">{}</a>",
            ci + 1, esc(&ch.title)));
        if opts.toc_depth >= 2 {
            let scenes: Vec<&String> = ch.blocks.iter().filter_map(|b| match b {
                Block::SceneHeading(t) => Some(t), _ => None }).collect();
            if !scenes.is_empty() {
                nav_items.push_str("<ol>");
                for t in scenes {
                    nav_items.push_str(&format!(
                        "<li><a href=\"chapter{:03}.xhtml\">{}</a></li>", ci + 1, esc(t)));
                }
                nav_items.push_str("</ol>");
            }
        }
        nav_items.push_str("</li>");
    }
    let nav = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" \
         xml:lang=\"{lang}\" lang=\"{lang}\"><head><title>目录</title></head><body>\
         <nav epub:type=\"toc\"><h1>目录</h1><ol>{nav_items}</ol></nav></body></html>");

    let mut style = css(opts);
    if let Some(f) = font {
        style = format!(
            "@font-face{{font-family:'{}';src:url('fonts/subset.otf');}}\n{}",
            f.family, style);
    }

    let mut manifest_items = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\
         <item id=\"cover\" href=\"cover.xhtml\" media-type=\"application/xhtml+xml\"/>\
         <item id=\"style\" href=\"style.css\" media-type=\"text/css\"/>");
    if font.is_some() {
        manifest_items.push_str(
            "<item id=\"font\" href=\"fonts/subset.otf\" media-type=\"font/otf\"/>");
    }
    for (i, img) in images.iter().enumerate() {
        let mt = match img.ext.as_str() { "png" => "image/png", "gif" => "image/gif", _ => "image/jpeg" };
        let props = if i == 0 && doc.cover_image.is_some() { " properties=\"cover-image\"" } else { "" };
        manifest_items.push_str(&format!(
            "<item id=\"img{}\" href=\"{}\" media-type=\"{mt}\"{props}/>", i + 1, img_name(i, img)));
    }
    let mut spine = String::from("<itemref idref=\"cover\"/><itemref idref=\"nav\"/>");
    for (i, (name, _)) in chapter_files.iter().enumerate() {
        manifest_items.push_str(&format!(
            "<item id=\"ch{}\" href=\"{name}\" media-type=\"application/xhtml+xml\"/>", i + 1));
        spine.push_str(&format!("<itemref idref=\"ch{}\"/>", i + 1));
    }
    let keywords = if doc.keywords.is_empty() { &opts.keywords } else { &doc.keywords };
    let subjects: String = keywords.split(['，', ',', ';', '；'])
        .map(|k| k.trim()).filter(|k| !k.is_empty())
        .map(|k| format!("<dc:subject>{}</dc:subject>", esc(k))).collect();
    let copyright = if doc.copyright.is_empty() { &opts.copyright } else { &doc.copyright };
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\">\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:identifier id=\"bookid\">{ident}</dc:identifier>\
         <dc:title>{}</dc:title><dc:language>{lang}</dc:language>{}{}{}{}\
         <meta property=\"dcterms:modified\">2026-01-01T00:00:00Z</meta></metadata>\
         <manifest>{manifest_items}</manifest><spine>{spine}</spine></package>",
        esc(&doc.title),
        if author.is_empty() { String::new() } else { format!("<dc:creator>{}</dc:creator>", esc(author)) },
        if doc.description.trim().is_empty() { String::new() }
            else { format!("<dc:description>{}</dc:description>", esc(doc.description.trim())) },
        subjects,
        if copyright.is_empty() { String::new() } else { format!("<dc:rights>{}</dc:rights>", esc(copyright)) },
    );
    let container = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\
        <rootfiles><rootfile full-path=\"OEBPS/content.opf\" \
        media-type=\"application/oebps-package+xml\"/></rootfiles></container>";

    let mut entries: Vec<ZipEntry<'_>> = vec![
        // EPUB spec: mimetype first and stored (uncompressed).
        ZipEntry { name: "mimetype", data: b"application/epub+zip", compress: false },
        ZipEntry { name: "META-INF/container.xml", data: container.as_bytes(), compress: true },
        ZipEntry { name: "OEBPS/content.opf", data: opf.as_bytes(), compress: true },
        ZipEntry { name: "OEBPS/nav.xhtml", data: nav.as_bytes(), compress: true },
        ZipEntry { name: "OEBPS/cover.xhtml", data: cover_xhtml.as_bytes(), compress: true },
        ZipEntry { name: "OEBPS/style.css", data: style.as_bytes(), compress: true },
    ];
    if let Some(f) = font {
        entries.push(ZipEntry { name: "OEBPS/fonts/subset.otf", data: &f.bytes, compress: true });
    }
    // chapter + image entries need owned names; leak-free approach:
    // build a second zip segment via owned storage kept alive here.
    let owned: Vec<(String, Vec<u8>)> = chapter_files.into_iter()
        .map(|(n, t)| (format!("OEBPS/{n}"), t.into_bytes()))
        .chain(images.iter().enumerate()
            .map(|(i, img)| (format!("OEBPS/{}", img_name(i, img)), img.bytes.clone())))
        .collect();
    for (name, data) in &owned {
        entries.push(ZipEntry { name, data, compress: true });
    }
    zip_write(&entries)
}

/// Structural EPUB validation (used when epubcheck is unavailable;
/// the manifest records which validation ran).
pub fn validate_epub(bytes: &[u8]) -> Result<String> {
    // mimetype must be the first local file header and stored.
    anyhow::ensure!(bytes.len() > 38 && &bytes[0..4] == b"PK\x03\x04",
        "EPUB 校验失败：不是 zip");
    let method = u16::from_le_bytes([bytes[8], bytes[9]]);
    let name_len = u16::from_le_bytes([bytes[26], bytes[27]]) as usize;
    let first_name = String::from_utf8_lossy(&bytes[30..30 + name_len]).into_owned();
    anyhow::ensure!(first_name == "mimetype" && method == 0,
        "EPUB 校验失败：mimetype 必须是首文件且未压缩（实际 {first_name}, method={method}）");
    let entries = read_zip(bytes).context("EPUB 校验失败：zip 读取失败")?;
    let get = |n: &str| entries.iter().find(|(name, _)| name == n).map(|(_, d)| d);
    let mimetype = get("mimetype").context("EPUB 缺少 mimetype")?;
    anyhow::ensure!(mimetype == b"application/epub+zip", "EPUB mimetype 内容错误");
    let container = String::from_utf8_lossy(
        get("META-INF/container.xml").context("EPUB 缺少 META-INF/container.xml")?).into_owned();
    let opf_path = extract_attr(&container, "full-path")
        .context("EPUB container.xml 缺少 rootfile full-path")?;
    let opf = String::from_utf8_lossy(
        get(&opf_path).with_context(|| format!("EPUB 缺少 OPF: {opf_path}"))?).into_owned();
    check_xml_balanced(&opf, "content.opf")?;
    let base = opf_path.rsplit_once('/').map(|(b, _)| format!("{b}/")).unwrap_or_default();
    // every manifest href must exist; nav must be present
    let mut checked = 0usize;
    let mut rest = opf.as_str();
    while let Some(pos) = rest.find("href=\"") {
        let tail = &rest[pos + 6..];
        let Some(end) = tail.find('"') else { break };
        let href = &tail[..end];
        anyhow::ensure!(get(&format!("{base}{href}")).is_some(),
            "EPUB manifest 引用不存在的文件: {href}");
        checked += 1;
        rest = &tail[end..];
    }
    anyhow::ensure!(opf.contains("properties=\"nav\""), "EPUB 缺少 nav（目录）");
    let nav = String::from_utf8_lossy(
        get(&format!("{base}nav.xhtml")).context("EPUB 缺少 nav.xhtml")?).into_owned();
    check_xml_balanced(&nav, "nav.xhtml")?;
    Ok(format!("EPUB 结构校验通过（mimetype 首文件未压缩、container/OPF/nav 合法、{checked} 个 manifest 引用完整）"))
}

fn extract_attr(xml: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    let pos = xml.find(&pat)?;
    let tail = &xml[pos + pat.len()..];
    let end = tail.find('"')?;
    Some(tail[..end].to_string())
}

/// Minimal XML well-formedness check: tag balance (ignoring
/// declarations/comments/CDATA/self-closing). Not a full parser —
/// recorded as structural validation, not schema validation.
pub fn check_xml_balanced(xml: &str, name: &str) -> Result<()> {
    let mut stack: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find('<') {
        rest = &rest[pos..];
        if rest.starts_with("<!--") {
            rest = &rest[rest.find("-->").map(|e| e + 3).unwrap_or(rest.len())..];
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            rest = &rest[rest.find("]]>").map(|e| e + 3).unwrap_or(rest.len())..];
            continue;
        }
        let Some(end) = rest.find('>') else {
            anyhow::bail!("{name} XML 不完整：未闭合的 <");
        };
        let inside = &rest[1..end];
        rest = &rest[end + 1..];
        if inside.starts_with('?') || inside.starts_with('!') { continue; }
        if let Some(close) = inside.strip_prefix('/') {
            let tag = close.trim().to_string();
            match stack.pop() {
                Some(open) if open == tag => {}
                other => anyhow::bail!(
                    "{name} XML 标签不配对：</{tag}> 对应 {:?}", other),
            }
        } else if !inside.trim_end().ends_with('/') {
            let tag = inside.split_whitespace().next().unwrap_or("").to_string();
            if !tag.is_empty() { stack.push(tag); }
        }
    }
    anyhow::ensure!(stack.is_empty(), "{name} XML 未闭合标签: {stack:?}");
    Ok(())
}

/// DOCX/ODT post-export structural validation (R-20): zip readable,
/// required parts present, XML balanced, relationship targets exist.
pub fn validate_office(bytes: &[u8], format: &str) -> Result<String> {
    let entries = read_zip(bytes).with_context(|| format!("{format} 校验失败：zip 读取失败"))?;
    let get = |n: &str| entries.iter().find(|(name, _)| name == n).map(|(_, d)| d);
    match format {
        "docx" => {
            for part in ["[Content_Types].xml", "_rels/.rels", "word/document.xml",
                         "word/styles.xml", "word/_rels/document.xml.rels"] {
                anyhow::ensure!(get(part).is_some(), "DOCX 缺少 {part}");
            }
            for part in ["word/document.xml", "word/styles.xml"] {
                check_xml_balanced(&String::from_utf8_lossy(get(part).unwrap()), part)?;
            }
            let rels = String::from_utf8_lossy(get("word/_rels/document.xml.rels").unwrap()).into_owned();
            let mut checked = 0usize;
            let mut rest = rels.as_str();
            while let Some(pos) = rest.find("Target=\"") {
                let tail = &rest[pos + 8..];
                let Some(end) = tail.find('"') else { break };
                let target = &tail[..end];
                if !target.starts_with("http") {
                    anyhow::ensure!(get(&format!("word/{target}")).is_some(),
                        "DOCX 关系目标不存在: {target}");
                    checked += 1;
                }
                rest = &tail[end..];
            }
            Ok(format!("DOCX 结构校验通过（zip/XML 合法、{checked} 个关系目标完整）"))
        }
        "odt" => {
            anyhow::ensure!(entries.first().map(|e| e.0.as_str()) == Some("mimetype"),
                "ODT mimetype 必须是首文件");
            for part in ["content.xml", "styles.xml", "META-INF/manifest.xml"] {
                anyhow::ensure!(get(part).is_some(), "ODT 缺少 {part}");
                check_xml_balanced(&String::from_utf8_lossy(get(part).unwrap()), part)?;
            }
            Ok("ODT 结构校验通过（mimetype 首文件、content/styles/manifest XML 合法）".into())
        }
        _ => Ok(format!("{format} 无结构校验器")),
    }
}

// ------------------------------------------------------------------- RTF

fn rtf_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            c if (c as u32) < 128 => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{}?", *unit as i16));
                }
            }
        }
    }
    out
}

pub fn build_rtf(doc: &BookDoc, opts: &ExportOptions) -> Vec<u8> {
    let m = opts.metrics();
    let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    let mut s = String::new();
    s.push_str("{\\rtf1\\ansi\\ansicpg936\\deff0\n");
    s.push_str(&format!(
        "{{\\fonttbl{{\\f0 {};}}{{\\f1 {};}}}}\n",
        rtf_escape(&opts.font_family), rtf_escape(&opts.latin_font_family)));
    s.push_str("{\\stylesheet{\\s1 heading 1;}{\\s2 heading 2;}{\\s3 Quote;}{\\s4 Footnote;}}\n");
    s.push_str(&format!("{{\\info{{\\title {}}}{{\\author {}}}}}\n",
        rtf_escape(&doc.title), rtf_escape(author)));
    if opts.header_footer {
        s.push_str(&format!("{{\\header\\pard\\qc {}\\par}}\n",
            rtf_escape(&opts.header_template.replace("{project_title}", &doc.title))));
        s.push_str("{\\footer\\pard\\qc \\chpgn\\par}\n");
    }
    let body_half = (m.body_pt * 2.0).round() as i32;
    let head_half = (m.heading_pt * 2.0).round() as i32;
    if opts.cover {
        s.push_str(&format!("\\pard\\qc\\fs{} {}\\par\n",
            (m.title_pt * 2.0).round() as i32, rtf_escape(&doc.title)));
        if !author.is_empty() {
            s.push_str(&format!("\\pard\\qc\\fs{body_half} {}\\par\n", rtf_escape(author)));
        }
        if !doc.description.trim().is_empty() {
            s.push_str(&format!("\\pard\\qc\\fs{body_half} {}\\par\n",
                rtf_escape(doc.description.trim())));
        }
        s.push_str("\\page\n");
    }
    if opts.toc {
        s.push_str(&format!("\\pard\\qc\\fs{head_half} {}\\par\n", rtf_escape("目录")));
        for ch in &doc.chapters {
            s.push_str(&format!("\\pard\\fs{body_half} {}\\par\n", rtf_escape(&ch.title)));
        }
        s.push_str("\\page\n");
    }
    for ch in &doc.chapters {
        if opts.chapter_page_break { s.push_str("\\page\n"); }
        s.push_str(&format!("\\pard\\s1\\fs{head_half} {}\\par\n", rtf_escape(&ch.title)));
        for block in &ch.blocks {
            match block {
                Block::Para(t) => s.push_str(&format!(
                    "\\pard\\fi{} \\fs{body_half} {}\\par\n",
                    (m.first_line_indent_em * m.body_pt * 20.0).round() as i32, rtf_escape(t))),
                Block::SceneHeading(t) => s.push_str(&format!(
                    "\\pard\\s2\\fs{} {}\\par\n", head_half - 4, rtf_escape(t))),
                Block::Quote(t) => s.push_str(&format!(
                    "\\pard\\s3\\li720\\fs{body_half} {}\\par\n", rtf_escape(t))),
                Block::Separator(t) => s.push_str(&format!(
                    "\\pard\\qc\\fs{body_half} {}\\par\n",
                    rtf_escape(if t.trim().is_empty() { "* * *" } else { t }))),
                Block::Table(rows) => {
                    for row in rows {
                        s.push_str(&format!("\\pard\\fs{body_half} {}\\par\n",
                            rtf_escape(&row.join(" | "))));
                    }
                }
                Block::Image(img) => s.push_str(&format!(
                    "\\pard\\qc\\fs{body_half} [{}: {}]\\par\n",
                    rtf_escape("图片"), rtf_escape(&img.alt))),
                Block::Footnote { label, text } => {
                    if opts.footnote_mode != "none" {
                        s.push_str(&format!("\\pard\\s4\\fs{} [{}] {}\\par\n",
                            body_half - 4, rtf_escape(label), rtf_escape(text)));
                    }
                }
            }
        }
    }
    s.push_str("}\n");
    s.into_bytes()
}

/// Minimal RTF import: paragraphs, \s1/\s2 headings, \uN unicode.
pub fn parse_rtf(text: &str, fallback_title: &str) -> Result<ImportedBook> {
    let mut book = ImportedBook::default();
    let mut cur = String::new();
    let mut cur_style = 0i32;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut skip_group = 0i32; // fonttbl/info/header/footer/stylesheet
    let mut depth = 0i32;
    let mut flush = |book: &mut ImportedBook, cur: &mut String, style: i32| {
        let t = cur.trim().to_string();
        cur.clear();
        if t.is_empty() { return; }
        match style {
            1 => book.chapters.push(ImportedChapter {
                title: super::import::strip_chapter_prefix(&t),
                scenes: vec![ImportedScene { title: "场景 1".into(), paras: vec![] }],
            }),
            2 => {
                if let Some(ch) = book.chapters.last_mut() {
                    if ch.scenes.len() == 1 && ch.scenes[0].paras.is_empty() {
                        ch.scenes[0].title = t;
                    } else {
                        ch.scenes.push(ImportedScene { title: t, paras: vec![] });
                    }
                }
            }
            _ => {
                if book.chapters.is_empty() {
                    if book.title.is_none() { book.title = Some(t); }
                    else { book.preface.push(t); }
                } else if let Some(ch) = book.chapters.last_mut() {
                    if ch.scenes.is_empty() {
                        ch.scenes.push(ImportedScene { title: "场景 1".into(), paras: vec![] });
                    }
                    ch.scenes.last_mut().unwrap().paras.push(t);
                }
            }
        }
    };
    while i < chars.len() {
        match chars[i] {
            '{' => { depth += 1; i += 1; }
            '}' => {
                depth -= 1;
                if skip_group > 0 && depth < skip_group { skip_group = 0; }
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() { break; }
                if matches!(chars[i], '\\' | '{' | '}') {
                    if skip_group == 0 { cur.push(chars[i]); }
                    i += 1;
                    continue;
                }
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() { i += 1; }
                let word: String = chars[start..i].iter().collect();
                let mut num = String::new();
                if i < chars.len() && chars[i] == '-' { num.push('-'); i += 1; }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    num.push(chars[i]); i += 1;
                }
                if i < chars.len() && chars[i] == ' ' { i += 1; }
                match word.as_str() {
                    "fonttbl" | "info" | "header" | "footer" | "stylesheet"
                    | "colortbl" | "pict" => { skip_group = depth; }
                    "par" | "page" => {
                        if skip_group == 0 { flush(&mut book, &mut cur, cur_style); cur_style = 0; }
                    }
                    "s" => { cur_style = num.parse().unwrap_or(0); }
                    "u" => {
                        if skip_group == 0 {
                            if let Ok(n) = num.parse::<i32>() {
                                if let Some(c) = char::from_u32((n as i16) as u16 as u32) {
                                    cur.push(c);
                                }
                            }
                            if i < chars.len() && chars[i] == '?' { i += 1; }
                        }
                    }
                    "line" | "tab" => { if skip_group == 0 { cur.push(' '); } }
                    _ => {}
                }
            }
            '\n' | '\r' => { i += 1; }
            c => {
                if skip_group == 0 { cur.push(c); }
                i += 1;
            }
        }
    }
    flush(&mut book, &mut cur, cur_style);
    if book.chapters.is_empty() && !book.preface.is_empty() {
        let paras = std::mem::take(&mut book.preface);
        book.chapters.push(ImportedChapter {
            title: fallback_title.to_string(),
            scenes: vec![ImportedScene { title: "场景 1".into(), paras }],
        });
    }
    anyhow::ensure!(!book.chapters.is_empty(), "RTF 里没有可导入的正文");
    Ok(book)
}

// ------------------------------------------------------------------ HTML

pub fn build_html(doc: &BookDoc, opts: &ExportOptions) -> Vec<u8> {
    let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    let lang = if doc.language.is_empty() { &opts.language } else { &doc.language };
    let mut body = String::new();
    if opts.cover {
        body.push_str(&format!("<header><h1 class=\"title\">{}</h1>", esc(&doc.title)));
        if !author.is_empty() { body.push_str(&format!("<p class=\"author\">{}</p>", esc(author))); }
        if !doc.description.trim().is_empty() {
            body.push_str(&format!("<p class=\"description\">{}</p>", esc(doc.description.trim())));
        }
        body.push_str("</header>");
    }
    if opts.toc {
        body.push_str("<nav><h2>目录</h2><ol>");
        for (i, ch) in doc.chapters.iter().enumerate() {
            body.push_str(&format!("<li><a href=\"#ch{}\">{}</a></li>", i + 1, esc(&ch.title)));
        }
        body.push_str("</ol></nav>");
    }
    for (i, ch) in doc.chapters.iter().enumerate() {
        body.push_str(&format!("<section><h1 id=\"ch{}\">{}</h1>", i + 1, esc(&ch.title)));
        for block in &ch.blocks {
            body.push_str(&block_html(block, opts, &|img| {
                // single-file: embed small images as data URI
                let mt = match img.ext.as_str() { "png" => "image/png", "gif" => "image/gif", _ => "image/jpeg" };
                format!("data:{mt};base64,{}", base64_encode(&img.bytes))
            }));
        }
        body.push_str("</section>");
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"/>\
         <title>{}</title><meta name=\"author\" content=\"{}\"/>\
         <meta name=\"keywords\" content=\"{}\"/><style>{}</style></head>\
         <body>{body}</body></html>",
        esc(&doc.title), esc(author),
        esc(if doc.keywords.is_empty() { &opts.keywords } else { &doc.keywords }),
        css(opts)).into_bytes()
}

/// Per-chapter HTML: index.html + chapterNNN.html (+ images/ files).
pub fn build_html_split(doc: &BookDoc, opts: &ExportOptions) -> Vec<(String, Vec<u8>)> {
    let lang = if doc.language.is_empty() { &opts.language } else { &doc.language };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut img_cursor = 0usize;
    let mut index_items = String::new();
    for (i, ch) in doc.chapters.iter().enumerate() {
        index_items.push_str(&format!(
            "<li><a href=\"chapter{:03}.html\">{}</a></li>", i + 1, esc(&ch.title)));
        let mut body = format!("<h1>{}</h1>", esc(&ch.title));
        for block in &ch.blocks {
            if let Block::Image(img) = block {
                img_cursor += 1;
                let name = format!("images/image{}.{}", img_cursor, img.ext);
                files.push((name.clone(), img.bytes.clone()));
                body.push_str(&block_html(block, opts, &|_| name.clone()));
            } else {
                body.push_str(&block_html(block, opts, &|_| String::new()));
            }
        }
        let prev = if i > 0 { format!("<a href=\"chapter{:03}.html\">上一章</a> ", i) } else { String::new() };
        let next = if i + 1 < doc.chapters.len() {
            format!("<a href=\"chapter{:03}.html\">下一章</a>", i + 2) } else { String::new() };
        files.push((format!("chapter{:03}.html", i + 1), format!(
            "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"/>\
             <title>{}</title><style>{}</style></head><body>{body}\
             <nav>{prev}<a href=\"index.html\">目录</a> {next}</nav></body></html>",
            esc(&ch.title), css(opts)).into_bytes()));
    }
    files.push(("index.html".into(), format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\"><head><meta charset=\"utf-8\"/>\
         <title>{}</title><style>{}</style></head><body><h1>{}</h1><ol>{index_items}</ol></body></html>",
        esc(&doc.title), css(opts), esc(&doc.title)).into_bytes()));
    files
}

pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 { T[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(b[2] & 63) as usize] as char } else { '=' });
    }
    out
}

/// HTML import: h1=chapter (first h1 before chapters = title when
/// class title / in header), h2=scene, p/blockquote/li/table rows,
/// img -> markdown image reference, a -> [text](href).
pub fn parse_html(text: &str, fallback_title: &str) -> Result<ImportedBook> {
    let mut book = ImportedBook::default();
    // strip head/style/script
    let mut cleaned = text.to_string();
    for tag in ["head", "style", "script"] {
        loop {
            let lower = cleaned.to_lowercase();
            let Some(start) = lower.find(&format!("<{tag}")) else { break };
            let Some(end_rel) = lower[start..].find(&format!("</{tag}>")) else { break };
            cleaned.replace_range(start..start + end_rel + tag.len() + 3, "");
        }
    }
    let mut cur_tag = String::new();
    let mut cur_text = String::new();
    let mut rest = cleaned.as_str();
    let push_block = |book: &mut ImportedBook, tag: &str, text: &str| {
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let t = t.trim().to_string();
        if t.is_empty() || t == "目录" { return; }
        match tag {
            "h1" => {
                if book.title.is_none() && book.chapters.is_empty()
                    && !t.starts_with('第') {
                    // Heuristic: first h1 is the book title only when
                    // more h1s follow — handled by caller fallback:
                    // treat as title, chapters come from later h1s.
                    book.title = Some(t);
                } else {
                    book.chapters.push(ImportedChapter {
                        title: super::import::strip_chapter_prefix(&t),
                        scenes: vec![ImportedScene { title: "场景 1".into(), paras: vec![] }],
                    });
                }
            }
            "h2" => {
                if book.chapters.is_empty() {
                    book.chapters.push(ImportedChapter {
                        title: super::import::strip_chapter_prefix(&t),
                        scenes: vec![ImportedScene { title: "场景 1".into(), paras: vec![] }],
                    });
                } else {
                    let ch = book.chapters.last_mut().unwrap();
                    if ch.scenes.len() == 1 && ch.scenes[0].paras.is_empty() {
                        ch.scenes[0].title = t;
                    } else {
                        ch.scenes.push(ImportedScene { title: t, paras: vec![] });
                    }
                }
            }
            _ => {
                if book.chapters.is_empty() { book.preface.push(t); }
                else {
                    let ch = book.chapters.last_mut().unwrap();
                    if ch.scenes.is_empty() {
                        ch.scenes.push(ImportedScene { title: "场景 1".into(), paras: vec![] });
                    }
                    ch.scenes.last_mut().unwrap().paras.push(t);
                }
            }
        }
    };
    while let Some(pos) = rest.find('<') {
        let before = &rest[..pos];
        if !cur_tag.is_empty() {
            cur_text.push_str(&decode_html_entities(before));
        }
        rest = &rest[pos..];
        let Some(end) = rest.find('>') else { break };
        let inside = rest[1..end].trim().to_string();
        rest = &rest[end + 1..];
        if let Some(close) = inside.strip_prefix('/') {
            let tag = close.trim().to_lowercase();
            if tag == cur_tag {
                push_block(&mut book, &tag, &cur_text);
                cur_tag.clear(); cur_text.clear();
            }
            continue;
        }
        let tag = inside.split_whitespace().next().unwrap_or("")
            .trim_end_matches('/').to_lowercase();
        match tag.as_str() {
            "h1" | "h2" | "p" | "blockquote" | "li" | "figcaption" => {
                if cur_tag.is_empty() { cur_tag = tag; cur_text.clear(); }
            }
            "img" => {
                let alt = extract_attr(&inside, "alt").unwrap_or_default();
                let src = extract_attr(&inside, "src").unwrap_or_default();
                if !src.starts_with("data:") {
                    let md = format!("![{alt}]({src})");
                    push_block(&mut book, "p", &md);
                }
            }
            "a" => {
                if let Some(href) = extract_attr(&inside, "href") {
                    if !href.starts_with('#') && !cur_tag.is_empty() {
                        cur_text.push_str(&format!(" [{href}] "));
                    }
                }
            }
            "br" => { if !cur_tag.is_empty() { cur_text.push(' '); } }
            _ => {}
        }
    }
    // If the "title" was actually the only chapter heading, restore.
    if book.chapters.is_empty() {
        if let Some(title) = book.title.take() {
            let paras = std::mem::take(&mut book.preface);
            book.chapters.push(ImportedChapter {
                title: super::import::strip_chapter_prefix(&title),
                scenes: vec![ImportedScene { title: "场景 1".into(), paras }],
            });
        } else if !book.preface.is_empty() {
            let paras = std::mem::take(&mut book.preface);
            book.chapters.push(ImportedChapter {
                title: fallback_title.to_string(),
                scenes: vec![ImportedScene { title: "场景 1".into(), paras }],
            });
        }
    }
    anyhow::ensure!(!book.chapters.is_empty(), "HTML 里没有可导入的正文");
    Ok(book)
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        .replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ")
}

// -------------------------------------------------------------- Fountain

pub fn build_fountain(doc: &BookDoc, opts: &ExportOptions) -> Vec<u8> {
    let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    let mut s = format!("Title: {}\n", doc.title);
    if !author.is_empty() { s.push_str(&format!("Author: {author}\n")); }
    if !doc.description.trim().is_empty() {
        s.push_str(&format!("Notes: {}\n", doc.description.trim().replace('\n', " ")));
    }
    s.push('\n');
    for ch in &doc.chapters {
        s.push_str(&format!("# {}\n\n", ch.title));
        let mut first = true;
        for block in &ch.blocks {
            match block {
                Block::SceneHeading(t) => {
                    s.push_str(&format!(".{}\n\n", t.to_uppercase()));
                    first = false;
                }
                Block::Para(t) => {
                    if first {
                        // Fountain needs a scene heading; synthesize one
                        // from the chapter (documented roundtrip loss).
                        s.push_str(&format!(".{}\n\n", ch.title.to_uppercase()));
                        first = false;
                    }
                    s.push_str(t);
                    s.push_str("\n\n");
                }
                Block::Quote(t) => { s.push_str(&format!("> {t}\n\n")); }
                Block::Separator(_) => { s.push_str("===\n\n"); }
                Block::Table(rows) => {
                    for row in rows { s.push_str(&format!("{}\n\n", row.join(" | "))); }
                }
                Block::Image(img) => {
                    s.push_str(&format!("[[图片: {}]]\n\n", img.alt));
                }
                Block::Footnote { label, text } => {
                    s.push_str(&format!("[[脚注 {label}: {text}]]\n\n"));
                }
            }
        }
    }
    s.into_bytes()
}

/// Fountain import: title page, # sections = chapters, scene
/// headings (INT./EXT./forced .) = scenes, action/dialogue = paras.
/// Roundtrip loss (documented): images/footnotes become [[notes]],
/// synthesized scene headings re-import as scene titles.
pub fn parse_fountain(text: &str, fallback_title: &str) -> Result<ImportedBook> {
    let mut book = ImportedBook::default();
    let mut lines = text.lines().peekable();
    // title page: Key: Value until blank line
    let mut in_title = true;
    let mut para: Vec<String> = Vec::new();
    let flush = |book: &mut ImportedBook, para: &mut Vec<String>| {
        if para.is_empty() { return; }
        let t = para.join("\n").trim().to_string();
        para.clear();
        if t.is_empty() { return; }
        if book.chapters.is_empty() {
            book.chapters.push(ImportedChapter {
                title: fallback_title.to_string(),
                scenes: vec![ImportedScene { title: "场景 1".into(), paras: vec![] }],
            });
        }
        let ch = book.chapters.last_mut().unwrap();
        if ch.scenes.is_empty() {
            ch.scenes.push(ImportedScene { title: "场景 1".into(), paras: vec![] });
        }
        ch.scenes.last_mut().unwrap().paras.push(t);
    };
    while let Some(line) = lines.next() {
        let t = line.trim();
        if in_title {
            if t.is_empty() { in_title = false; continue; }
            if let Some((k, v)) = t.split_once(':') {
                match k.trim().to_lowercase().as_str() {
                    "title" => { book.title = Some(v.trim().to_string()); continue; }
                    "author" | "credit" | "notes" | "draft date" | "contact" => continue,
                    _ => {}
                }
            }
            in_title = false;
        }
        if t.is_empty() { flush(&mut book, &mut para); continue; }
        if let Some(sec) = t.strip_prefix("# ") {
            flush(&mut book, &mut para);
            book.chapters.push(ImportedChapter {
                title: super::import::strip_chapter_prefix(sec.trim()),
                scenes: vec![],
            });
            continue;
        }
        let upper = t.to_uppercase();
        let is_scene = upper.starts_with("INT.") || upper.starts_with("EXT.")
            || upper.starts_with("INT/EXT") || upper.starts_with("I/E")
            || (t.starts_with('.') && !t.starts_with("..") && t.len() > 1);
        if is_scene {
            flush(&mut book, &mut para);
            if book.chapters.is_empty() {
                book.chapters.push(ImportedChapter {
                    title: fallback_title.to_string(), scenes: vec![],
                });
            }
            let title = t.trim_start_matches('.').trim().to_string();
            book.chapters.last_mut().unwrap().scenes
                .push(ImportedScene { title, paras: vec![] });
            continue;
        }
        if t == "===" { flush(&mut book, &mut para); continue; }
        para.push(t.trim_start_matches("> ").to_string());
    }
    flush(&mut book, &mut para);
    book.chapters.retain(|c| c.scenes.iter().any(|s| !s.paras.is_empty()));
    anyhow::ensure!(!book.chapters.is_empty(), "Fountain 里没有可导入的正文");
    Ok(book)
}

// ------------------------------------------------- Markdown extension
// Spec: docs/MARKDOWN-EXT.md. Parser + serializer + entity refs.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MdExtDoc {
    pub book: ImportedBook,
    pub footnotes: Vec<(String, String)>,
    pub comments: Vec<String>,
    pub entity_refs: Vec<String>, // @人物 / #设定 as written
}

pub fn parse_markdown_ext(text: &str, fallback_title: &str) -> MdExtDoc {
    let mut out = MdExtDoc::default();
    let mut cur_chapter: Option<usize> = None;
    let mut cur_scene: Option<usize> = None;
    let mut para: Vec<String> = Vec::new();
    let mut bilingual: Option<String> = None; // zh / en
    let mut flush = |out: &mut MdExtDoc, para: &mut Vec<String>,
                     cur_chapter: &mut Option<usize>, cur_scene: &mut Option<usize>| {
        if para.is_empty() { return; }
        let t = para.join("\n").trim().to_string();
        para.clear();
        if t.is_empty() { return; }
        if cur_chapter.is_none() {
            out.book.preface.push(t);
            return;
        }
        let ch = &mut out.book.chapters[cur_chapter.unwrap()];
        if cur_scene.is_none() {
            ch.scenes.push(ImportedScene { title: "场景 1".into(), paras: vec![] });
            *cur_scene = Some(ch.scenes.len() - 1);
        }
        ch.scenes[cur_scene.unwrap()].paras.push(t);
    };
    for line in text.lines() {
        let t = line.trim();
        // entity refs anywhere in prose
        for token in t.split_whitespace() {
            let token = token.trim_matches(|c: char| "，。、；：？！,.!?;:()（）".contains(c));
            if (token.starts_with('@') || token.starts_with('#')) && token.chars().count() > 1
                && !token.starts_with("##") {
                out.entity_refs.push(token.to_string());
            }
        }
        if let Some(rest) = t.strip_prefix(":::") {
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            let lang = rest.trim();
            bilingual = if lang.is_empty() { None } else { Some(lang.to_string()) };
            continue;
        }
        if bilingual.is_some() {
            // bilingual block lines are kept verbatim with a marker
            if !t.is_empty() { para.push(format!("[{}] {}", bilingual.as_ref().unwrap(), t)); }
            continue;
        }
        if t.starts_with("%%") && t.ends_with("%%") && t.len() > 4 {
            out.comments.push(t[2..t.len() - 2].trim().to_string());
            continue;
        }
        if let Some(rest) = t.strip_prefix("[^") {
            if let Some((label, def)) = rest.split_once("]:") {
                out.footnotes.push((label.trim().to_string(), def.trim().to_string()));
                continue;
            }
        }
        if let Some(rest) = t.strip_prefix("# ") {
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            if out.book.title.is_none() && out.book.chapters.is_empty() {
                out.book.title = Some(rest.trim().to_string());
            } else {
                out.book.chapters.push(ImportedChapter {
                    title: super::import::strip_chapter_prefix(rest.trim()),
                    scenes: vec![],
                });
                cur_chapter = Some(out.book.chapters.len() - 1);
                cur_scene = None;
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("## ") {
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            out.book.chapters.push(ImportedChapter {
                title: super::import::strip_chapter_prefix(rest.trim()),
                scenes: vec![],
            });
            cur_chapter = Some(out.book.chapters.len() - 1);
            cur_scene = None;
            continue;
        }
        if let Some(rest) = t.strip_prefix("### ") {
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            if cur_chapter.is_none() {
                out.book.chapters.push(ImportedChapter {
                    title: fallback_title.to_string(), scenes: vec![],
                });
                cur_chapter = Some(0);
            }
            let ch = &mut out.book.chapters[cur_chapter.unwrap()];
            ch.scenes.push(ImportedScene { title: rest.trim().to_string(), paras: vec![] });
            cur_scene = Some(ch.scenes.len() - 1);
            continue;
        }
        if t == "---" || t == "***" {
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            para.push("---".to_string());
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            continue;
        }
        if t.is_empty() {
            flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
            continue;
        }
        para.push(line.trim().to_string());
    }
    flush(&mut out, &mut para, &mut cur_chapter, &mut cur_scene);
    if out.book.chapters.is_empty() && !out.book.preface.is_empty() {
        let paras = std::mem::take(&mut out.book.preface);
        out.book.chapters.push(ImportedChapter {
            title: fallback_title.to_string(),
            scenes: vec![ImportedScene { title: "场景 1".into(), paras }],
        });
    }
    out
}

/// Serialize a BookDoc in the Markdown extension syntax.
pub fn build_markdown_ext(doc: &BookDoc, opts: &ExportOptions) -> Vec<u8> {
    let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    let mut s = format!("# {}\n\n", doc.title);
    if !author.is_empty() { s.push_str(&format!("%% 作者：{author} %%\n\n")); }
    if !doc.description.trim().is_empty() {
        s.push_str(&format!("> {}\n\n", doc.description.trim()));
    }
    let mut footnotes: Vec<String> = Vec::new();
    for ch in &doc.chapters {
        s.push_str(&format!("## {}\n\n", ch.title));
        for block in &ch.blocks {
            match block {
                Block::Para(t) => { s.push_str(t); s.push_str("\n\n"); }
                Block::SceneHeading(t) => { s.push_str(&format!("### {t}\n\n")); }
                Block::Quote(t) => { s.push_str(&format!("> {t}\n\n")); }
                Block::Separator(t) => {
                    if t.trim().is_empty() { s.push_str("---\n\n"); }
                    else { s.push_str(&format!("{t}\n\n")); }
                }
                Block::Table(rows) => {
                    for (i, row) in rows.iter().enumerate() {
                        s.push_str(&format!("| {} |\n", row.join(" | ")));
                        if i == 0 {
                            s.push_str(&format!("|{}|\n", " --- |".repeat(row.len())));
                        }
                    }
                    s.push('\n');
                }
                Block::Image(img) => {
                    s.push_str(&format!("![{}](Assets/{})\n\n", img.alt, img.name));
                }
                Block::Footnote { label, text } => {
                    footnotes.push(format!("[^{label}]: {text}"));
                }
            }
        }
    }
    for f in footnotes { s.push_str(&f); s.push('\n'); }
    s.into_bytes()
}

// ------------------------------------------------------------------ EPUB in

/// EPUB import: read OPF spine order, parse each XHTML chapter;
/// nav titles name chapters when the XHTML has no h1.
pub fn parse_epub(bytes: &[u8], fallback_title: &str) -> Result<ImportedBook> {
    let entries = read_zip(bytes).context("不是有效的 EPUB 文件（zip 读取失败）")?;
    let get = |n: &str| entries.iter().find(|(name, _)| name == n).map(|(_, d)| d.clone());
    let container = String::from_utf8_lossy(
        &get("META-INF/container.xml").context("EPUB 缺少 META-INF/container.xml")?).into_owned();
    let opf_path = extract_attr(&container, "full-path")
        .context("EPUB container.xml 缺少 rootfile")?;
    let opf = String::from_utf8_lossy(
        &get(&opf_path).with_context(|| format!("EPUB 缺少 OPF: {opf_path}"))?).into_owned();
    let base = opf_path.rsplit_once('/').map(|(b, _)| format!("{b}/")).unwrap_or_default();
    // manifest id -> href, spine order
    let mut manifest: std::collections::HashMap<String, String> = Default::default();
    for item in opf.split("<item ").skip(1) {
        let item = &item[..item.find('>').unwrap_or(item.len())];
        if let (Some(id), Some(href)) = (extract_attr(item, "id"), extract_attr(item, "href")) {
            manifest.insert(id, href);
        }
    }
    let title = opf.split("<dc:title>").nth(1)
        .and_then(|t| t.split("</dc:title>").next())
        .map(|t| decode_html_entities(t.trim()).to_string());
    let mut book = ImportedBook { title, ..Default::default() };
    let spine = opf.split("<spine").nth(1).unwrap_or("");
    for itemref in spine.split("<itemref ").skip(1) {
        let Some(idref) = extract_attr(itemref, "idref") else { continue };
        let Some(href) = manifest.get(&idref) else { continue };
        if href.contains("nav") || href.contains("cover") || href.contains("toc") {
            continue;
        }
        let Some(data) = get(&format!("{base}{href}")) else { continue };
        let xhtml = String::from_utf8_lossy(&data).into_owned();
        let parsed = parse_html(&xhtml, fallback_title)?;
        for ch in parsed.chapters {
            // parse_html may put the chapter h1 in title when alone
            book.chapters.push(ch);
        }
        if book.chapters.is_empty() {
            if let Some(t) = parsed.title {
                book.chapters.push(ImportedChapter {
                    title: super::import::strip_chapter_prefix(&t),
                    scenes: vec![ImportedScene {
                        title: "场景 1".into(), paras: parsed.preface }],
                });
            }
        }
    }
    // Drop empty cover/nav leftovers
    book.chapters.retain(|c| c.scenes.iter().any(|s| !s.paras.is_empty()));
    anyhow::ensure!(!book.chapters.is_empty(), "EPUB 里没有可导入的章节");
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> BookDoc {
        BookDoc {
            title: "雾港来信".into(),
            description: "一封迟到的信。".into(),
            author: "林晚舟".into(),
            chapters: vec![
                BookChapter { title: "第1章 雾港".into(), blocks: vec![
                    Block::SceneHeading("抵达".into()),
                    Block::Para("雾从海面上漫过来，Hello 世界。".into()),
                    Block::Quote("雾里有人。".into()),
                    Block::Footnote { label: "1".into(), text: "雾港为虚构地名。".into() },
                ]},
                BookChapter { title: "第2章 灯塔".into(), blocks: vec![
                    Block::Para("老陈说，雾里有人喊他的名字。".into()),
                    Block::Table(vec![vec!["人物".into(), "身份".into()],
                                       vec!["老陈".into(), "守夜人".into()]]),
                ]},
            ],
            ..Default::default()
        }
    }

    #[test]
    fn epub_build_validate_import_roundtrip() {
        let doc = sample_doc();
        let mut opts = ExportTemplate::Submission.default_options();
        opts.toc_depth = 2;
        let bytes = build_epub(&doc, &opts, None);
        let report = validate_epub(&bytes).unwrap();
        assert!(report.contains("mimetype"), "{report}");
        // mimetype first + stored, raw header check
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0);
        let book = parse_epub(&bytes, "x").unwrap();
        assert_eq!(book.title.as_deref(), Some("雾港来信"));
        assert_eq!(book.chapters.len(), 2, "{book:?}");
        assert!(book.chapters[0].scenes.iter()
            .any(|s| s.paras.iter().any(|p| p.contains("雾从海面上漫过来"))));
        // anonymous strips author from OPF
        opts.anonymous = true;
        let bytes = build_epub(&doc, &opts, None);
        let entries = read_zip(&bytes).unwrap();
        let opf = String::from_utf8_lossy(
            &entries.iter().find(|(n, _)| n.ends_with(".opf")).unwrap().1).into_owned();
        assert!(!opf.contains("林晚舟"), "anonymous EPUB leaks author");
        assert!(validate_epub(b"not a zip").is_err());
    }

    #[test]
    fn rtf_html_fountain_roundtrips() {
        let doc = sample_doc();
        let opts = ExportTemplate::Submission.default_options();
        // RTF
        let rtf = String::from_utf8(build_rtf(&doc, &opts)).unwrap();
        assert!(rtf.starts_with("{\\rtf1"));
        let book = parse_rtf(&rtf, "x").unwrap();
        assert_eq!(book.chapters.len(), 2, "{book:?}");
        assert!(book.chapters[0].scenes[0].paras.iter()
            .any(|p| p.contains("雾从海面上漫过来")));
        // HTML single + split + import
        let html = String::from_utf8(build_html(&doc, &opts)).unwrap();
        assert!(html.contains("雾港来信") && html.contains("href=\"#ch1\""));
        let book = parse_html(&html, "x").unwrap();
        assert_eq!(book.chapters.len(), 2, "{book:?}");
        let split = build_html_split(&doc, &opts);
        assert!(split.iter().any(|(n, _)| n == "index.html"));
        assert!(split.iter().any(|(n, _)| n == "chapter001.html"));
        // Fountain
        let fountain = String::from_utf8(build_fountain(&doc, &opts)).unwrap();
        assert!(fountain.contains("Title: 雾港来信"));
        let book = parse_fountain(&fountain, "x").unwrap();
        assert_eq!(book.title.as_deref(), Some("雾港来信"));
        assert_eq!(book.chapters.len(), 2, "{book:?}");
        assert!(book.chapters[1].scenes.iter()
            .any(|s| s.paras.iter().any(|p| p.contains("老陈说"))));
    }

    #[test]
    fn markdown_ext_parse_serialize() {
        let text = "# 雾港来信\n\n%% 这是批注 %%\n\n## 第1章 雾港\n\n### 抵达\n\n\
            @林晚舟 站在 #雾港 的防波堤上[^1]。\n\n---\n\n::: en\nThe fog came in.\n:::\n\n\
            [^1]: 雾港为虚构地名。\n";
        let doc = parse_markdown_ext(text, "x");
        assert_eq!(doc.book.title.as_deref(), Some("雾港来信"));
        assert_eq!(doc.book.chapters.len(), 1);
        assert_eq!(doc.book.chapters[0].title, "雾港");
        assert_eq!(doc.book.chapters[0].scenes[0].title, "抵达");
        assert_eq!(doc.comments, vec!["这是批注"]);
        assert_eq!(doc.footnotes.len(), 1);
        assert!(doc.entity_refs.iter().any(|r| r == "@林晚舟"));
        assert!(doc.entity_refs.iter().any(|r| r == "#雾港"));
        // serialize -> parse keeps chapters/footnotes
        let opts = ExportTemplate::Submission.default_options();
        let md = String::from_utf8(build_markdown_ext(&sample_doc(), &opts)).unwrap();
        let again = parse_markdown_ext(&md, "x");
        assert_eq!(again.book.chapters.len(), 2);
        assert_eq!(again.footnotes.len(), 1);
    }

    #[test]
    fn xml_balance_and_office_validation() {
        assert!(check_xml_balanced("<a><b x=\"1\"/><c>t</c></a>", "x").is_ok());
        assert!(check_xml_balanced("<a><b></a>", "x").is_err());
        let doc = sample_doc();
        let opts = ExportTemplate::Submission.default_options();
        let docx = crate::export::document::build_docx_book(&doc, &opts);
        assert!(validate_office(&docx, "docx").unwrap().contains("DOCX"));
        let odt = crate::export::document::build_odt_book(&doc, &opts);
        assert!(validate_office(&odt, "odt").unwrap().contains("ODT"));
        assert!(validate_office(b"junk", "docx").is_err());
    }
}
