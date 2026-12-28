//! DOCX / ODT document builders (v0.7.0 template-aware).
//!
//! Both consume the format-neutral [`BookDoc`] + [`ExportOptions`]
//! and derive page geometry/type metrics from the same template, so
//! 投稿版/打印版/简洁版 look consistent across formats. Known model
//! v2.0.0: DOCX headers carry the book title plus a STYLEREF
//! field for the current chapter (per-chapter running head
//! without sections), TOC entries carry PAGEREF fields to
//! chapter bookmarks; ODT headers use a chapter field and the
//! TOC is a real index with page-number entry templates.
//! Static entries remain readable without field updates;
/// page numbers materialise when the reader updates fields.

use super::model::*;
use super::zip::{xml_escape, xml_escape_into, zip_write, ZipEntry};
use anyhow::Result;

fn pt_to_twips(pt: f32) -> i32 {
    (pt * 20.0).round() as i32
}
fn pt_to_cm(pt: f32) -> f32 {
    pt * 2.54 / 72.0
}

/// Convert the legacy paragraph list API into a BookDoc:
/// Title -> book title, first body para before any heading ->
/// description, Heading1 -> chapter, rest -> chapter paragraphs.
pub fn paras_to_book(paras: &[(Option<&str>, String)]) -> BookDoc {
    let mut doc = BookDoc::default();
    for (style, text) in paras {
        match *style {
            Some("Title") => doc.title = text.clone(),
            Some("Heading1") => doc.chapters.push(BookChapter {
                title: text.clone(),
                blocks: Vec::new(),
            }),
            _ => {
                if doc.chapters.is_empty() {
                    if doc.description.is_empty() {
                        doc.description = text.clone();
                    } else {
                        doc.chapters.push(BookChapter {
                            title: String::new(),
                            blocks: vec![Block::Para(text.clone())],
                        });
                    }
                } else {
                    doc.chapters.last_mut().unwrap().blocks.push(Block::Para(text.clone()));
                }
            }
        }
    }
    doc
}

fn legacy_options() -> ExportOptions {
    ExportTemplate::Minimal.default_options()
}

/// Legacy entry points (kept for compatibility): minimal template,
/// title block on the first page, no cover/TOC/header-footer.
#[allow(dead_code)] // legacy API kept for compatibility
pub fn build_docx(paras: &[(Option<&str>, String)]) -> Vec<u8> {
    build_docx_book(&paras_to_book(paras), &legacy_options())
}
pub fn build_odt(paras: &[(Option<&str>, String)]) -> Vec<u8> {
    build_odt_book(&paras_to_book(paras), &legacy_options())
}
pub fn build_pdf(paras: &[(Option<&str>, String)]) -> Result<Vec<u8>> {
    Ok(super::pdf::build_pdf_book(&paras_to_book(paras), &legacy_options())?.0)
}

// ---------------------------------------------------------------- DOCX

fn docx_para(out: &mut String, style: Option<&str>, text: &str, extra_ppr: &str) {
    out.push_str("<w:p>");
    if style.is_some() || !extra_ppr.is_empty() {
        out.push_str("<w:pPr>");
        if let Some(st) = style {
            out.push_str(&format!("<w:pStyle w:val=\"{st}\"/>"));
        }
        out.push_str(extra_ppr);
        out.push_str("</w:pPr>");
    }
    out.push_str("<w:r><w:t xml:space=\"preserve\">");
    xml_escape_into(out, text);
    out.push_str("</w:t></w:r></w:p>");
}

fn docx_page_break(out: &mut String) {
    out.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
}

fn docx_image_para(out: &mut String, rel_id: &str, img: &BookImage, m: &TemplateMetrics, id: usize) {
    let (w_pt, h_pt) = image_display_pt(img, m);
    let cx = (w_pt * 12700.0) as i64;
    let cy = (h_pt * 12700.0) as i64;
    out.push_str(&format!(
        "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:drawing>\
         <wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
         <wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
         <wp:docPr id=\"{id}\" name=\"{name}\" descr=\"{alt}\" title=\"{alt}\"/>\
         <a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
         <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
         <pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
         <pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr>\
         <pic:blipFill><a:blip r:embed=\"{rel_id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
         <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
         </pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
        name = xml_escape(&img.name), alt = xml_escape(&img.alt),
    ));
    if !img.alt.trim().is_empty() {
        docx_para(out, Some("Caption"), img.alt.trim(), "");
    }
}

pub fn build_docx_book(doc: &BookDoc, opts: &ExportOptions) -> Vec<u8> {
    let m = opts.metrics();
    // Collect images in embedding order (cover first).
    let mut images: Vec<&BookImage> = Vec::new();
    if let Some(cover) = &doc.cover_image {
        images.push(cover);
    }
    for ch in &doc.chapters {
        for block in &ch.blocks {
            if let Block::Image(img) = block {
                images.push(img);
            }
        }
    }
    let rel_of = |idx: usize| format!("rId{}", 10 + idx);
    let mut img_cursor = 0usize;

    let mut body = String::with_capacity(doc.total_chars() * 3 + 8192);
    let mut footnotes: Vec<(usize, String)> = Vec::new();
    let mut footnote_cursor = 0usize;
    let mut need_break; // a section just ended; break before next
    if opts.cover {
        if doc.cover_image.is_some() {
            if opts.cover_template != "title-only" && opts.image_mode != "omit" {
                docx_image_para(&mut body, &rel_of(img_cursor), images[img_cursor], &m, img_cursor + 1);
            }
            img_cursor += 1;
        }
        docx_para(&mut body, Some("Title"), &doc.title, "");
        let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
        if opts.cover_template != "title-only" && !author.is_empty() {
            docx_para(&mut body, Some("CoverDesc"), author, "");
        }
        if opts.cover_template == "classic" && !doc.description.trim().is_empty() {
            docx_para(&mut body, Some("CoverDesc"), doc.description.trim(), "");
        }
        need_break = true;
    } else {
        docx_para(&mut body, Some("Title"), &doc.title, "");
        if !doc.description.trim().is_empty() {
            docx_para(&mut body, Some("CoverDesc"), doc.description.trim(), "");
        }
        need_break = opts.toc;
    }
    if opts.toc && !doc.chapters.is_empty() {
        if need_break {
            docx_page_break(&mut body);
        }
        docx_para(&mut body, Some("TOCHeading"), "目录", "");
        // TOC field (Word/LibreOffice can update page numbers) with
        // static entries as the field result for readers that do not.
        body.push_str("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>            <w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-2\" \\h \\z \\u </w:instrText></w:r>            <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r></w:p>");
        for (ci, ch) in doc.chapters.iter().enumerate() {
            // v2.0.0: static title + PAGEREF field to the chapter
            // bookmark (true page number after field update).
            body.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"TOC1\"/></w:pPr>\
                 <w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>\
                 <w:r><w:tab/></w:r>\
                 <w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
                 <w:r><w:instrText xml:space=\"preserve\"> PAGEREF _Toc_ch{ci} \\h </w:instrText></w:r>\
                 <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
                 <w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
                xml_escape(&ch.title)));
            if opts.toc_depth >= 2 {
                for block in &ch.blocks {
                    if let Block::SceneHeading(t) = block {
                        docx_para(&mut body, Some("TOC2"), t, "");
                    }
                }
            }
        }
        body.push_str("<w:p><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>");
        need_break = true;
    }
    for (i, ch) in doc.chapters.iter().enumerate() {
        let break_before = if i == 0 {
            need_break || opts.chapter_page_break && opts.cover
        } else {
            opts.chapter_page_break
        };
        // When a break is needed before chapter 1 and chapter breaks
        // are on, pageBreakBefore does it without a blank paragraph;
        // otherwise emit an explicit break paragraph.
        if break_before && !opts.chapter_page_break {
            docx_page_break(&mut body);
        }
        let ppr = if break_before && opts.chapter_page_break {
            "<w:pageBreakBefore/>"
        } else {
            ""
        };
        if !ch.title.is_empty() {
            body.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/>{ppr}</w:pPr>\
                 <w:bookmarkStart w:id=\"{}\" w:name=\"_Toc_ch{i}\"/>\
                 <w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>\
                 <w:bookmarkEnd w:id=\"{}\"/></w:p>",
                100 + i, xml_escape(&ch.title), 100 + i));
        }
        for block in &ch.blocks {
            match block {
                Block::Para(text) => docx_para(&mut body, Some("Body"), text, ""),
                Block::SceneHeading(text) => {
                    let ppr = if opts.scene_page_break { "<w:pageBreakBefore/>" } else { "" };
                    docx_para(&mut body, Some("Heading2"), text, ppr);
                }
                Block::Quote(text) => docx_para(&mut body, Some("Quote"), text, ""),
                Block::Separator(text) => docx_para(&mut body, Some("Separator"),
                    if text.trim().is_empty() { "* * *" } else { text }, ""),
                Block::Table(rows) => {
                    body.push_str("<w:tbl><w:tblPr><w:tblBorders>                        <w:top w:val=\"single\" w:sz=\"4\"/><w:left w:val=\"single\" w:sz=\"4\"/>                        <w:bottom w:val=\"single\" w:sz=\"4\"/><w:right w:val=\"single\" w:sz=\"4\"/>                        <w:insideH w:val=\"single\" w:sz=\"4\"/><w:insideV w:val=\"single\" w:sz=\"4\"/>                        </w:tblBorders></w:tblPr>");
                    for row in rows {
                        body.push_str("<w:tr>");
                        for cell in row {
                            body.push_str("<w:tc>");
                            docx_para(&mut body, Some("Body"), cell, "");
                            body.push_str("</w:tc>");
                        }
                        body.push_str("</w:tr>");
                    }
                    body.push_str("</w:tbl>");
                }
                Block::Footnote { label, text } => {
                    if opts.footnote_mode == "endnote" {
                        docx_para(&mut body, Some("Footnote"),
                            &format!("[{label}] {text}"), "");
                    } else if opts.footnote_mode != "none" {
                        // Real DOCX footnote reference; definition in
                        // word/footnotes.xml (built below).
                        footnote_cursor += 1;
                        body.push_str(&format!(
                            "<w:p><w:pPr><w:pStyle w:val=\"Footnote\"/></w:pPr>                             <w:r><w:footnoteReference w:id=\"{}\"/></w:r></w:p>",
                            footnote_cursor + 1));
                        footnotes.push((footnote_cursor + 1, text.clone()));
                    }
                }
                Block::Image(img) => {
                    if opts.image_mode == "omit" {
                        img_cursor += 1;
                        docx_para(&mut body, Some("Caption"),
                            &format!("[图片：{}]", img.alt), "");
                    } else {
                        docx_image_para(&mut body, &rel_of(img_cursor), img, &m, img_cursor + 1);
                        img_cursor += 1;
                    }
                }
            }
        }
    }

    let header_ref = if opts.header_footer && opts.odd_even_header {
        "<w:headerReference w:type=\"default\" r:id=\"rId2\"/>\
         <w:footerReference w:type=\"default\" r:id=\"rId3\"/>\
         <w:headerReference w:type=\"even\" r:id=\"rId4\"/>\
         <w:footerReference w:type=\"even\" r:id=\"rId5\"/>"
    } else if opts.header_footer {
        "<w:headerReference w:type=\"default\" r:id=\"rId2\"/>\
         <w:footerReference w:type=\"default\" r:id=\"rId3\"/>"
    } else {
        ""
    };
    let title_pg = if opts.cover && opts.header_footer { "<w:titlePg/>" } else { "" };
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\">\
         <w:body>{body}<w:sectPr>{header_ref}{title_pg}\
         <w:pgSz w:w=\"{}\" w:h=\"{}\"/>\
         <w:pgMar w:top=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:right=\"{}\" \
         w:header=\"720\" w:footer=\"720\"/></w:sectPr></w:body></w:document>",
        pt_to_twips(m.page_w), pt_to_twips(m.page_h),
        pt_to_twips(m.margin_top), pt_to_twips(m.margin_bottom),
        pt_to_twips(m.margin_left), pt_to_twips(m.margin_right),
    );

    let body_half_pt = (m.body_pt * 2.0).round() as i32;
    let line = (m.line_spacing * 240.0).round() as i32;
    let indent = if m.first_line_indent_em > 0.0 {
        format!("<w:ind w:firstLineChars=\"{}\" w:firstLine=\"{}\"/>",
            (m.first_line_indent_em * 100.0) as i32,
            pt_to_twips(m.first_line_indent_em * m.body_pt))
    } else {
        String::new()
    };
    let after = pt_to_twips(m.para_space_after_pt);
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/>\
         <w:pPr><w:widowControl/><w:spacing w:after=\"{after}\" w:line=\"{line}\" w:lineRule=\"auto\"/>{indent}\
         <w:jc w:val=\"both\"/></w:pPr>\
         <w:rPr><w:rFonts w:ascii=\"{latin}\" w:eastAsia=\"{cjk}\" w:cs=\"{latin}\"/>\
         <w:sz w:val=\"{body_half_pt}\"/><w:szCs w:val=\"{body_half_pt}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/>\
         <w:pPr><w:jc w:val=\"center\"/><w:spacing w:before=\"720\" w:after=\"360\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"{}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"CoverDesc\"><w:name w:val=\"Cover Description\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:jc w:val=\"center\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/>\
         <w:spacing w:before=\"360\" w:after=\"240\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/><w:outlineLvl w:val=\"0\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"{}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"TOCHeading\"><w:name w:val=\"TOC Heading\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:jc w:val=\"center\"/>\
         <w:spacing w:before=\"360\" w:after=\"360\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"{}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"TOC1\"><w:name w:val=\"toc 1\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"120\" w:line=\"360\" w:lineRule=\"auto\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Caption\"><w:name w:val=\"Caption\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:jc w:val=\"center\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr>\
         <w:rPr><w:sz w:val=\"{}\"/><w:color w:val=\"666666\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Body\"><w:name w:val=\"Body\"/>\
         <w:basedOn w:val=\"Normal\"/></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"160\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/><w:outlineLvl w:val=\"1\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"{}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading3\"><w:name w:val=\"heading 3\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:outlineLvl w:val=\"2\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"{}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"720\" w:right=\"360\" w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr>\
         <w:rPr><w:color w:val=\"444444\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Footnote\"><w:name w:val=\"Footnote\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr>\
         <w:rPr><w:sz w:val=\"{}\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"TOC2\"><w:name w:val=\"toc 2\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"360\" w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Separator\"><w:name w:val=\"Separator\"/>\
         <w:basedOn w:val=\"Normal\"/><w:pPr><w:jc w:val=\"center\"/>\
         <w:ind w:firstLineChars=\"0\" w:firstLine=\"0\"/></w:pPr></w:style>\
         </w:styles>",
        (m.title_pt * 2.0).round() as i32,
        (m.heading_pt * 2.0).round() as i32,
        (m.heading_pt * 2.0).round() as i32,
        ((m.body_pt - 2.0) * 2.0).round() as i32,
        ((m.heading_pt - 2.0) * 2.0).round() as i32,
        ((m.heading_pt - 4.0) * 2.0).round() as i32,
        ((m.body_pt - 2.0) * 2.0).round() as i32,
        latin = xml_escape(&opts.latin_font_family),
        cjk = xml_escape(&opts.font_family),
    );

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Default Extension=\"png\" ContentType=\"image/png\"/>\
         <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\
         <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\
         <Default Extension=\"gif\" ContentType=\"image/gif\"/>\
         <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
         <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>",
    );
    if opts.header_footer {
        content_types.push_str(
            "<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>\
             <Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>",
        );
        if opts.odd_even_header {
            content_types.push_str(
                "<Override PartName=\"/word/header2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>\
                 <Override PartName=\"/word/footer2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>");
        }
    }
    if !footnotes.is_empty() {
        content_types.push_str(
            "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>");
    }
    content_types.push_str(
        "<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
    content_types.push_str("</Types>");

    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
        <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>\
        </Relationships>";
    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
    );
    if opts.header_footer {
        doc_rels.push_str(
            "<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>\
             <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>",
        );
        if opts.odd_even_header {
            doc_rels.push_str(
                "<Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header2.xml\"/>\
                 <Relationship Id=\"rId5\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer2.xml\"/>");
        }
    }
    if !footnotes.is_empty() {
        doc_rels.push_str(
            "<Relationship Id=\"rId6\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/>");
    }
    let mut media: Vec<(String, &BookImage)> = Vec::new();
    for (i, img) in images.iter().enumerate() {
        let target = format!("media/image{}.{}", i + 1, img.ext);
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"{target}\"/>",
            rel_of(i)
        ));
        media.push((format!("word/{target}"), img));
    }
    doc_rels.push_str("</Relationships>");

    let header = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>\
         <w:r><w:rPr><w:sz w:val=\"18\"/><w:color w:val=\"666666\"/></w:rPr>\
         <w:t xml:space=\"preserve\">{} · </w:t></w:r>\
         <w:r><w:rPr><w:sz w:val=\"18\"/><w:color w:val=\"666666\"/></w:rPr>\
         <w:fldChar w:fldCharType=\"begin\"/></w:r>\
         <w:r><w:instrText xml:space=\"preserve\"> STYLEREF \"heading 1\" </w:instrText></w:r>\
         <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
         <w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:hdr>",
        xml_escape(&opts.header_template.replace("{project_title}", &doc.title).replace("{author}", opts.effective_author()))
    );
    let footer = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <w:ftr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
        <w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>\
        <w:r><w:rPr><w:sz w:val=\"18\"/><w:color w:val=\"666666\"/></w:rPr>\
        <w:fldChar w:fldCharType=\"begin\"/></w:r>\
        <w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
        <w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>";

    let mut entries: Vec<ZipEntry<'_>> = vec![
        ZipEntry { name: "[Content_Types].xml", data: content_types.as_bytes(), compress: true },
        ZipEntry { name: "_rels/.rels", data: rels.as_bytes(), compress: true },
        ZipEntry { name: "word/document.xml", data: document.as_bytes(), compress: true },
        ZipEntry { name: "word/styles.xml", data: styles.as_bytes(), compress: true },
        ZipEntry { name: "word/_rels/document.xml.rels", data: doc_rels.as_bytes(), compress: true },
    ];
    if opts.header_footer {
        entries.push(ZipEntry { name: "word/header1.xml", data: header.as_bytes(), compress: true });
        entries.push(ZipEntry { name: "word/footer1.xml", data: footer.as_bytes(), compress: true });
        if opts.odd_even_header {
            // even pages: author (or title) left-aligned variant
            entries.push(ZipEntry { name: "word/header2.xml", data: header.as_bytes(), compress: true });
            entries.push(ZipEntry { name: "word/footer2.xml", data: footer.as_bytes(), compress: true });
        }
    }
    let footnotes_xml = {
        let mut x = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <w:footnotes xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
             <w:footnote w:type=\"separator\" w:id=\"0\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>\
             <w:footnote w:type=\"continuationSeparator\" w:id=\"1\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>");
        for (id, text) in &footnotes {
            x.push_str(&format!(
                "<w:footnote w:id=\"{id}\"><w:p><w:pPr><w:pStyle w:val=\"Footnote\"/></w:pPr>                 <w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:footnote>",
                xml_escape(text)));
        }
        x.push_str("</w:footnotes>");
        x
    };
    if !footnotes.is_empty() {
        entries.push(ZipEntry { name: "word/footnotes.xml", data: footnotes_xml.as_bytes(), compress: true });
    }
    let core_author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    let core = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
         <dc:title>{}</dc:title><dc:creator>{}</dc:creator><cp:keywords>{}</cp:keywords>\
         <dc:language>{}</dc:language><dc:description>{}</dc:description>\
         <cp:version>{}</cp:version></cp:coreProperties>",
        xml_escape(&doc.title), xml_escape(core_author),
        xml_escape(if doc.keywords.is_empty() { &opts.keywords } else { &doc.keywords }),
        xml_escape(if doc.language.is_empty() { &opts.language } else { &doc.language }),
        xml_escape(&doc.description),
        xml_escape(if doc.version_label.is_empty() { &opts.version_label } else { &doc.version_label }));
    let app = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\
         <Application>Novel Studio</Application><Company>{}</Company></Properties>",
        xml_escape(if opts.anonymous { "" } else if doc.copyright.is_empty() { &opts.copyright } else { &doc.copyright }));
    entries.push(ZipEntry { name: "docProps/core.xml", data: core.as_bytes(), compress: true });
    entries.push(ZipEntry { name: "docProps/app.xml", data: app.as_bytes(), compress: true });
    for (name, img) in &media {
        entries.push(ZipEntry { name, data: &img.bytes, compress: false });
    }
    zip_write(&entries)
}

// ----------------------------------------------------------------- ODT

pub fn build_odt_book(doc: &BookDoc, opts: &ExportOptions) -> Vec<u8> {
    let m = opts.metrics();
    let mut images: Vec<&BookImage> = Vec::new();
    if let Some(cover) = &doc.cover_image {
        images.push(cover);
    }
    for ch in &doc.chapters {
        for block in &ch.blocks {
            if let Block::Image(img) = block {
                images.push(img);
            }
        }
    }
    let mut img_cursor = 0usize;
    let odt_image = |out: &mut String, img: &BookImage, idx: usize| {
        let (w_pt, h_pt) = image_display_pt(img, &m);
        out.push_str(&format!(
            "<text:p text:style-name=\"ImagePara\">\
             <draw:frame text:anchor-type=\"as-char\" svg:width=\"{:.2}cm\" svg:height=\"{:.2}cm\">\
             <draw:image xlink:href=\"Pictures/image{}.{}\" xlink:type=\"simple\" \
             xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>\
             <svg:title>{}</svg:title><svg:desc>{}</svg:desc></text:p>",
            pt_to_cm(w_pt), pt_to_cm(h_pt), idx + 1, img.ext, xml_escape(&img.alt), xml_escape(&img.alt)
        ));
        if !img.alt.trim().is_empty() {
            out.push_str(&format!(
                "<text:p text:style-name=\"Caption\">{}</text:p>",
                xml_escape(img.alt.trim())
            ));
        }
    };

    let mut body = String::with_capacity(doc.total_chars() * 3 + 8192);
    let mut need_break;
    if opts.cover {
        if doc.cover_image.is_some() {
            odt_image(&mut body, images[img_cursor], img_cursor);
            img_cursor += 1;
        }
        body.push_str(&format!("<text:h text:style-name=\"Title\">{}</text:h>", xml_escape(&doc.title)));
        let author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
        if opts.cover_template != "title-only" && !author.is_empty() {
            body.push_str(&format!("<text:p text:style-name=\"CoverDesc\">{}</text:p>", xml_escape(author)));
        }
        if opts.cover_template == "classic" && !doc.description.trim().is_empty() {
            body.push_str(&format!(
                "<text:p text:style-name=\"CoverDesc\">{}</text:p>",
                xml_escape(doc.description.trim())
            ));
        }
        need_break = true;
    } else {
        body.push_str(&format!("<text:h text:style-name=\"Title\">{}</text:h>", xml_escape(&doc.title)));
        if !doc.description.trim().is_empty() {
            body.push_str(&format!(
                "<text:p text:style-name=\"CoverDesc\">{}</text:p>",
                xml_escape(doc.description.trim())
            ));
        }
        need_break = opts.toc;
    }
    if opts.toc && !doc.chapters.is_empty() {
        let style = if need_break { "TocHeadingBreak" } else { "TocHeading" };
        body.push_str(&format!("<text:h text:style-name=\"{style}\">目录</text:h>"));
        // Real ODT table-of-content field + static entries as result.
        body.push_str(
            "<text:table-of-content text:name=\"TOC\">\
             <text:table-of-content-source text:outline-level=\"2\">\
             <text:index-title-template text:style-name=\"TocHeading\">目录</text:index-title-template>\
             <text:index-entry-template text:outline-level=\"1\" text:style-name=\"TocEntry\">\
             <text:index-entry-text/><text:index-entry-tab-stop style:type=\"right\" style:leader-char=\".\"/>\
             <text:index-entry-page-number/></text:index-entry-template>\
             <text:index-entry-template text:outline-level=\"2\" text:style-name=\"TocEntry2\">\
             <text:index-entry-text/><text:index-entry-tab-stop style:type=\"right\" style:leader-char=\".\"/>\
             <text:index-entry-page-number/></text:index-entry-template>\
             </text:table-of-content-source><text:index-body>");
        for ch in &doc.chapters {
            body.push_str(&format!(
                "<text:p text:style-name=\"TocEntry\">{}</text:p>",
                xml_escape(&ch.title)
            ));
            if opts.toc_depth >= 2 {
                for block in &ch.blocks {
                    if let Block::SceneHeading(t) = block {
                        body.push_str(&format!(
                            "<text:p text:style-name=\"TocEntry2\">{}</text:p>", xml_escape(t)));
                    }
                }
            }
        }
        body.push_str("</text:index-body></text:table-of-content>");
        need_break = true;
    }
    for (i, ch) in doc.chapters.iter().enumerate() {
        let break_before = if i == 0 {
            need_break || opts.chapter_page_break && opts.cover
        } else {
            opts.chapter_page_break
        };
        let style = if break_before { "Heading1Break" } else { "Heading1" };
        if !ch.title.is_empty() {
            body.push_str(&format!(
                "<text:h text:outline-level=\"1\" text:style-name=\"{style}\">{}</text:h>",
                xml_escape(&ch.title)
            ));
        }
        for block in &ch.blocks {
            match block {
                Block::Para(text) => {
                    body.push_str("<text:p text:style-name=\"Body\">");
                    xml_escape_into(&mut body, text);
                    body.push_str("</text:p>");
                }
                Block::SceneHeading(text) => {
                    body.push_str(&format!(
                        "<text:h text:outline-level=\"2\" text:style-name=\"Heading2\">{}</text:h>",
                        xml_escape(text)));
                }
                Block::Quote(text) => {
                    body.push_str(&format!(
                        "<text:p text:style-name=\"Quote\">{}</text:p>", xml_escape(text)));
                }
                Block::Separator(text) => {
                    body.push_str(&format!(
                        "<text:p text:style-name=\"Separator\">{}</text:p>",
                        xml_escape(if text.trim().is_empty() { "* * *" } else { text })));
                }
                Block::Table(rows) => {
                    body.push_str("<table:table>");
                    for row in rows {
                        body.push_str("<table:table-row>");
                        for cell in row {
                            body.push_str(&format!(
                                "<table:table-cell><text:p text:style-name=\"Body\">{}</text:p></table:table-cell>",
                                xml_escape(cell)));
                        }
                        body.push_str("</table:table-row>");
                    }
                    body.push_str("</table:table>");
                }
                Block::Footnote { label, text } => {
                    if opts.footnote_mode == "footnote" {
                        body.push_str(&format!(
                            "<text:p text:style-name=\"Body\"><text:note text:note-class=\"footnote\">\
                             <text:note-citation>{}</text:note-citation><text:note-body>\
                             <text:p text:style-name=\"Footnote\">{}</text:p></text:note-body></text:note></text:p>",
                            xml_escape(label), xml_escape(text)));
                    } else if opts.footnote_mode == "endnote" {
                        body.push_str(&format!(
                            "<text:p text:style-name=\"Footnote\">[{}] {}</text:p>",
                            xml_escape(label), xml_escape(text)));
                    }
                }
                Block::Image(img) => {
                    if opts.image_mode == "omit" {
                        img_cursor += 1;
                        body.push_str(&format!(
                            "<text:p text:style-name=\"Caption\">[图片：{}]</text:p>",
                            xml_escape(&img.alt)));
                    } else {
                        odt_image(&mut body, img, img_cursor);
                        img_cursor += 1;
                    }
                }
            }
        }
    }

    let indent_cm = pt_to_cm(m.first_line_indent_em * m.body_pt);
    let styles_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <office:document-styles \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
         xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
         xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
         office:version=\"1.2\">\
         <office:styles>\
         {named_styles}\
         </office:styles>\
         <office:automatic-styles>\
         <style:page-layout style:name=\"PM1\">\
         <style:page-layout-properties fo:page-width=\"{:.2}cm\" fo:page-height=\"{:.2}cm\" \
         fo:margin-top=\"{:.2}cm\" fo:margin-bottom=\"{:.2}cm\" \
         fo:margin-left=\"{:.2}cm\" fo:margin-right=\"{:.2}cm\"/>\
         </style:page-layout></office:automatic-styles>\
         <office:master-styles>\
         <style:master-page style:name=\"Default\" style:page-layout-name=\"PM1\">\
         {header_footer}\
         </style:master-page></office:master-styles>\
         </office:document-styles>",
        pt_to_cm(m.page_w), pt_to_cm(m.page_h),
        pt_to_cm(m.margin_top), pt_to_cm(m.margin_bottom),
        pt_to_cm(m.margin_left), pt_to_cm(m.margin_right),
        named_styles = odt_named_styles(&m, indent_cm),
        header_footer = if opts.header_footer {
            format!(
                "<style:header><text:p text:style-name=\"HeaderFooter\">{} · \
                 <text:chapter text:display=\"name\" text:outline-level=\"1\"/></text:p></style:header>\
                 <style:footer><text:p text:style-name=\"HeaderFooter\">\
                 <text:page-number text:select-page=\"current\"/></text:p></style:footer>",
                xml_escape(&opts.header_template.replace("{project_title}", &doc.title).replace("{author}", opts.effective_author()))
            )
        } else {
            String::new()
        },
    );

    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <office:document-content \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
         xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
         xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
         xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
         xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
         office:version=\"1.2\">\
         <office:body><office:text>{body}</office:text></office:body>\
         </office:document-content>"
    );

    let mut manifest = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" \
         manifest:version=\"1.2\">\
         <manifest:file-entry manifest:full-path=\"/\" \
         manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\
         <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>",
    );
    let mut media: Vec<(String, &BookImage)> = Vec::new();
    for (i, img) in images.iter().enumerate() {
        let name = format!("Pictures/image{}.{}", i + 1, img.ext);
        let media_type = match img.ext.as_str() {
            "png" => "image/png",
            "gif" => "image/gif",
            _ => "image/jpeg",
        };
        manifest.push_str(&format!(
            "<manifest:file-entry manifest:full-path=\"{name}\" manifest:media-type=\"{media_type}\"/>"
        ));
        media.push((name, img));
    }
    manifest.push_str("</manifest:manifest>");

    // mimetype first + stored, per OpenDocument spec.
    let meta_author = if opts.anonymous { "" } else if !doc.author.is_empty() { &doc.author } else { opts.effective_author() };
    let meta_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.2\">\
         <office:meta><dc:title>{}</dc:title><dc:creator>{}</dc:creator>\
         <dc:language>{}</dc:language><dc:description>{}</dc:description>{}\
         <meta:generator>Novel Studio</meta:generator></office:meta></office:document-meta>",
        xml_escape(&doc.title), xml_escape(meta_author),
        xml_escape(if doc.language.is_empty() { &opts.language } else { &doc.language }),
        xml_escape(&doc.description),
        (if doc.keywords.is_empty() { &opts.keywords } else { &doc.keywords })
            .split(['，', ',', ';', '；']).map(|k| k.trim()).filter(|k| !k.is_empty())
            .map(|k| format!("<meta:keyword>{}</meta:keyword>", xml_escape(k))).collect::<String>());
    let mut entries: Vec<ZipEntry<'_>> = vec![
        ZipEntry { name: "mimetype", data: b"application/vnd.oasis.opendocument.text", compress: false },
        ZipEntry { name: "content.xml", data: content.as_bytes(), compress: true },
        ZipEntry { name: "styles.xml", data: styles_xml.as_bytes(), compress: true },
        ZipEntry { name: "meta.xml", data: meta_xml.as_bytes(), compress: true },
        ZipEntry { name: "META-INF/manifest.xml", data: manifest.as_bytes(), compress: true },
    ];
    for (name, img) in &media {
        entries.push(ZipEntry { name, data: &img.bytes, compress: false });
    }
    zip_write(&entries)
}

fn odt_named_styles(m: &TemplateMetrics, indent_cm: f32) -> String {
    let line_pct = (m.line_spacing * 100.0).round() as i32;
    let after_cm = pt_to_cm(m.para_space_after_pt);
    format!(
        "<style:style style:name=\"Body\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:margin-bottom=\"{after_cm:.2}cm\" \
         fo:line-height=\"{line_pct}%\" fo:text-indent=\"{indent_cm:.2}cm\" fo:text-align=\"justify\" fo:widows=\"2\" fo:orphans=\"2\"/>\
         <style:text-properties fo:font-size=\"{:.1}pt\" \
         style:font-name=\"Noto Serif SC\" fo:font-family=\"'Noto Serif SC'\"/></style:style>\
         <style:style style:name=\"Title\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:text-align=\"center\" fo:margin-top=\"2cm\" fo:margin-bottom=\"0.6cm\"/>\
         <style:text-properties fo:font-size=\"{:.0}pt\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"CoverDesc\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:text-align=\"center\" fo:margin-bottom=\"0.4cm\"/>\
         <style:text-properties fo:font-size=\"{:.1}pt\"/></style:style>\
         <style:style style:name=\"Heading1\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:margin-top=\"0.6cm\" fo:margin-bottom=\"0.4cm\" fo:keep-with-next=\"always\"/>\
         <style:text-properties fo:font-size=\"{:.0}pt\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"Heading1Break\" style:family=\"paragraph\" style:parent-style-name=\"Heading1\">\
         <style:paragraph-properties fo:break-before=\"page\"/></style:style>\
         <style:style style:name=\"TocHeading\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:text-align=\"center\" fo:margin-top=\"0.6cm\" fo:margin-bottom=\"0.6cm\"/>\
         <style:text-properties fo:font-size=\"{:.0}pt\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"TocHeadingBreak\" style:family=\"paragraph\" style:parent-style-name=\"TocHeading\">\
         <style:paragraph-properties fo:break-before=\"page\"/></style:style>\
         <style:style style:name=\"TocEntry\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:margin-bottom=\"0.15cm\" fo:line-height=\"190%\"/>\
         <style:text-properties fo:font-size=\"{:.1}pt\"/></style:style>\
         <style:style style:name=\"ImagePara\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:text-align=\"center\" fo:margin-top=\"0.3cm\" fo:margin-bottom=\"0.2cm\"/></style:style>\
         <style:style style:name=\"Caption\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:text-align=\"center\" fo:margin-bottom=\"0.3cm\"/>\
         <style:text-properties fo:font-size=\"{:.1}pt\" fo:color=\"#666666\"/></style:style>\
         <style:style style:name=\"HeaderFooter\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:text-align=\"center\"/>\
         <style:text-properties fo:font-size=\"9pt\" fo:color=\"#666666\"/></style:style>\
         <style:style style:name=\"Heading2\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:margin-top=\"0.5cm\" fo:margin-bottom=\"0.3cm\" fo:keep-with-next=\"always\"/>\
         <style:text-properties fo:font-size=\"{:.0}pt\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"Heading3\" style:family=\"paragraph\">\
         <style:paragraph-properties fo:keep-with-next=\"always\"/>\
         <style:text-properties fo:font-size=\"{:.1}pt\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"Quote\" style:family=\"paragraph\" style:parent-style-name=\"Body\">\
         <style:paragraph-properties fo:margin-left=\"1.2cm\" fo:margin-right=\"0.6cm\" fo:text-indent=\"0cm\"/>\
         <style:text-properties fo:color=\"#444444\"/></style:style>\
         <style:style style:name=\"Footnote\" style:family=\"paragraph\" style:parent-style-name=\"Body\">\
         <style:paragraph-properties fo:text-indent=\"0cm\"/>\
         <style:text-properties fo:font-size=\"{:.1}pt\"/></style:style>\
         <style:style style:name=\"Separator\" style:family=\"paragraph\" style:parent-style-name=\"Body\">\
         <style:paragraph-properties fo:text-align=\"center\" fo:text-indent=\"0cm\"/></style:style>\
         <style:style style:name=\"TocEntry2\" style:family=\"paragraph\" style:parent-style-name=\"TocEntry\">\
         <style:paragraph-properties fo:margin-left=\"0.8cm\"/></style:style>",
        m.body_pt, m.title_pt, m.body_pt, m.heading_pt, m.heading_pt, m.body_pt, m.body_pt - 2.0, m.heading_pt - 2.0, m.body_pt + 1.0, m.body_pt - 2.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::zip::{crc32, read_zip};
    use crate::store::*;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn zip_text(bytes: &[u8], entry: &str) -> String {
        let entries = read_zip(bytes).unwrap();
        let (_, data) = entries.iter().find(|(n, _)| n == entry).unwrap_or_else(|| {
            panic!("missing {entry}; have {:?}", entries.iter().map(|e| &e.0).collect::<Vec<_>>())
        });
        String::from_utf8_lossy(data).into_owned()
    }

    #[test]
    fn docx_export_is_valid_zip_with_text() {
        let root = temp_root("docx");
        let mut p = Project::create(&root, "导出测试", "简介<&>", "中文", 0).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "雾从海面上漫过来。\n\n灯塔的光一明一灭。").unwrap();
        let path = p.export_docx().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..2], b"PK");
        // document.xml is deflated now; read it back through the zip reader.
        let document = zip_text(&bytes, "word/document.xml");
        assert!(document.contains("雾从海面上漫过来"));
        assert!(document.contains("第1章 雾港"));
        assert!(document.contains("&lt;&amp;&gt;")); // XML escaping of description
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pdf_export_structure_and_text() {
        let root = temp_root("pdf");
        let mut p = Project::create(&root, "雾港来信", "简介", "中文", 0).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh",
            "雾从海面上漫过来的时候，林晚舟正站在防波堤的尽头。她数了数口袋里的船票。\n\n远处，灯塔的光一明一灭。").unwrap();
        match p.export_pdf() {
            Ok(path) => {
                let bytes = std::fs::read(&path).unwrap();
                assert!(bytes.starts_with(b"%PDF-1.5"));
                let check = crate::export::pdf::verify_pdf(&bytes).unwrap();
                assert!(check.has_embedded_font && check.has_tounicode);
                let text = String::from_utf8_lossy(&bytes);
                assert!(!text.contains("STSong-Light"), "reader-substituted font must be gone");
                assert!(text.contains("/Identity-H"));
                assert!(text.trim_end().ends_with("%%EOF"));
                // Long input paginates into multiple pages.
                let long: Vec<(Option<&str>, String)> = (0..80)
                    .map(|i| (None, format!("第{i}段正文，雾港的雾还没有散，灯塔的光一明一灭。")))
                    .collect();
                let bytes2 = build_pdf(&long).unwrap();
                assert!(crate::export::pdf::verify_pdf(&bytes2).unwrap().pages >= 2);
            }
            Err(e) => assert!(e.to_string().contains("中文字体"), "{e}"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn odt_export_structure() {
        let paras = vec![
            (Some("Title"), "雾港来信".to_string()),
            (Some("Heading1"), "第1章 雾港".to_string()),
            (None, "雾从海面上漫过来 & 灯塔<光>。".to_string()),
        ];
        let bytes = build_odt(&paras);
        assert_eq!(&bytes[0..4], b"PK\x03\x04");
        let text = String::from_utf8_lossy(&bytes);
        let mime_pos = text.find("mimetype").unwrap();
        let content_pos = text.find("content.xml").unwrap();
        assert!(mime_pos < content_pos, "mimetype must be first");
        assert!(text.contains("application/vnd.oasis.opendocument.text"));
        let content = zip_text(&bytes, "content.xml");
        assert!(content.contains("雾港来信"));
        assert!(content.contains("&amp;"));
        assert!(content.contains("&lt;光&gt;"));
        assert!(content.contains("office:document-content"));
        // full export path
        let root = temp_root("odt");
        let mut p = Project::create(&root, "雾港来信", "", "中文", 0).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "正文一段。").unwrap();
        let path = p.export_odt().unwrap();
        assert!(path.extension().map(|e| e == "odt").unwrap_or(false));
        assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn template_cover_toc_header_footer_and_images() {
        let img = BookImage {
            name: "harbor.png".into(), ext: "png".into(), alt: "雾港全景".into(),
            bytes: vec![0x89, b'P', b'N', b'G'], width_px: 800, height_px: 600,
        };
        let doc = BookDoc {
            title: "雾港来信".into(),
            description: "简介".into(),
            cover_image: Some(img.clone()),
            chapters: vec![BookChapter {
                title: "第1章 雾港".into(),
                blocks: vec![Block::Para("正文。".into()), Block::Image(img)],
            }],
            ..Default::default()
        };
        let opts = ExportTemplate::Submission.default_options();

        let docx = build_docx_book(&doc, &opts);
        let document = zip_text(&docx, "word/document.xml");
        assert!(document.contains("TOCHeading") && document.contains("目录"));
        assert!(document.contains("pageBreakBefore"), "chapter page break");
        assert!(document.contains("r:embed=\"rId10\""), "cover image embedded");
        assert!(document.contains("雾港全景"), "caption");
        let header = zip_text(&docx, "word/header1.xml");
        assert!(header.contains("雾港来信"));
        // v2.0.0 per-chapter header + TOC page refs
        assert!(header.contains("STYLEREF"), "chapter running head field");
        assert!(document.contains("PAGEREF _Toc_ch0"), "TOC page ref");
        assert!(document.contains("bookmarkStart"), "chapter bookmark");
        let footer = zip_text(&docx, "word/footer1.xml");
        assert!(footer.contains("PAGE"), "page number field");
        let entries = read_zip(&docx).unwrap();
        assert!(entries.iter().any(|(n, _)| n == "word/media/image1.png"));
        assert!(entries.iter().any(|(n, _)| n == "word/media/image2.png"));

        let odt = build_odt_book(&doc, &opts);
        let content = zip_text(&odt, "content.xml");
        assert!(content.contains("TocHeading") && content.contains("目录"));
        assert!(content.contains("Pictures/image1.png"));
        assert!(content.contains("Heading1Break"));
        let styles = zip_text(&odt, "styles.xml");
        assert!(styles.contains("master-page") && styles.contains("page-number"));
        assert!(styles.contains("雾港来信"), "header book title");
        assert!(styles.contains("text:chapter"), "ODT chapter header field");
        assert!(content.contains("index-entry-page-number"), "ODT TOC page numbers");
        assert!(content.contains("index-body"), "ODT TOC index body");
        let entries = read_zip(&odt).unwrap();
        assert_eq!(entries[0].0, "mimetype");
        assert!(entries.iter().any(|(n, _)| n == "Pictures/image2.png"));

        // Minimal: no TOC/header parts at all.
        let min = ExportTemplate::Minimal.default_options();
        let docx_min = build_docx_book(&doc, &min);
        let entries = read_zip(&docx_min).unwrap();
        assert!(!entries.iter().any(|(n, _)| n.contains("header")));
        assert!(!zip_text(&docx_min, "word/document.xml").contains("目录"));
    }
}
