//! Embedded CJK font for PDF export (v0.7.0).
//!
//! The system CJK fonts on Linux (Noto Serif/Sans CJK) ship as TTC
//! collections of CFF-flavoured OpenType faces, so hand-rolling a
//! TrueType `glyf` subsetter would not apply. Instead we use the
//! `subsetter` crate (MIT OR Apache-2.0, from the typst project,
//! built exactly for PDF embedding) to produce a true glyph subset
//! containing only the characters the book actually uses, and embed
//! that subset as a CIDFontType0 (CFF) / CIDFontType2 (TrueType)
//! with Identity-H encoding and a ToUnicode CMap. Glyphs therefore
//! render identically in every reader and text stays extractable —
//! the old Adobe-GB1 STSong-Light reference (reader substitution)
//! is gone.
//!
//! Font discovery: `$NOVEL_STUDIO_PDF_FONT` first, then well-known
//! system paths, then a filtered scan of the font directories. The
//! Simplified-Chinese face of a collection is preferred. If no CJK
//! font is found the export fails with installation guidance rather
//! than silently producing a substituted-font PDF.

use anyhow::{Context, Result};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// A subset font ready to embed, plus everything the PDF writer
/// needs: char -> CID mapping, per-CID widths (1000-em units) and
/// font descriptor metrics.
pub struct EmbeddedFont {
    pub subset_bytes: Vec<u8>,
    /// true = CFF outlines (FontFile3/OpenType, CIDFontType0),
    /// false = TrueType glyf (FontFile2, CIDFontType2).
    pub is_cff: bool,
    /// e.g. "ABCDEF+NotoSerifCJKSC" (subset tag + family).
    pub base_font: String,
    pub family: String,
    pub source: String,
    pub cid_of: HashMap<char, u16>,
    /// Width per CID in 1000-em units; index 0 is .notdef.
    pub widths: Vec<f32>,
    /// Unicode scalar per CID for ToUnicode; index 0 unused.
    pub unicode_of_cid: Vec<char>,
    pub bbox: [i32; 4],
    pub ascent: i32,
    pub descent: i32,
    pub cap_height: i32,
    /// Characters the source font has no glyph for (typeset as □/.notdef).
    pub missing: Vec<char>,
}

impl EmbeddedFont {
    pub fn glyph_count(&self) -> usize {
        self.widths.len()
    }
    /// Advance width of a character at a given point size, using the
    /// real hmtx advance (not the old CJK=1em / latin=0.52em guess).
    pub fn char_width_pt(&self, c: char, size_pt: f32) -> f32 {
        match self.cid_of.get(&c) {
            Some(&cid) => self.widths[cid as usize] / 1000.0 * size_pt,
            None => {
                if crate::store::util::is_cjk(c) {
                    size_pt
                } else {
                    size_pt * 0.5
                }
            }
        }
    }
    pub fn text_width_pt(&self, text: &str, size_pt: f32) -> f32 {
        text.chars().map(|c| self.char_width_pt(c, size_pt)).sum()
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("NOVEL_STUDIO_PDF_FONT") {
        if !v.trim().is_empty() {
            out.push(PathBuf::from(v.trim()));
        }
    }
    let names = [
        "opentype/noto/NotoSerifCJK-Regular.ttc",
        "opentype/noto/NotoSansCJK-Regular.ttc",
        "truetype/noto/NotoSerifCJK-Regular.ttc",
        "truetype/noto/NotoSansCJK-Regular.ttc",
        "opentype/noto/NotoSerifSC-Regular.otf",
        "opentype/noto/NotoSansSC-Regular.otf",
        "truetype/wqy/wqy-microhei.ttc",
        "truetype/wqy/wqy-zenhei.ttc",
        "truetype/arphic/uming.ttc",
        "truetype/arphic/ukai.ttc",
        "opentype/source-han-serif/SourceHanSerifSC-Regular.otf",
        "opentype/source-han-sans/SourceHanSansSC-Regular.otf",
    ];
    let home = std::env::var("HOME").unwrap_or_default();
    let roots = [
        "/usr/share/fonts".to_string(),
        "/usr/local/share/fonts".to_string(),
        format!("{home}/.local/share/fonts"),
        format!("{home}/.fonts"),
    ];
    for root in &roots {
        for name in &names {
            out.push(PathBuf::from(root).join(name));
        }
    }
    out
}

/// Filtered recursive scan for CJK-looking font files, serif first.
fn scan_font_dirs() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let roots = [
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
        PathBuf::from(format!("{home}/.local/share/fonts")),
        PathBuf::from(format!("{home}/.fonts")),
    ];
    let mut found: Vec<PathBuf> = Vec::new();
    fn walk(dir: &PathBuf, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 4 || out.len() > 64 {
            return;
        }
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(&path, depth + 1, out);
                } else {
                    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                    let ext_ok = name.ends_with(".ttc") || name.ends_with(".otf") || name.ends_with(".ttf");
                    let cjkish = name.contains("cjk")
                        || name.contains("han")
                        || name.contains("wqy")
                        || name.contains("uming")
                        || name.contains("ukai")
                        || name.contains("notoserifsc")
                        || name.contains("notosanssc");
                    // Regular weight only; bold faces would change the
                    // whole book's look if picked by accident.
                    let regular = !name.contains("bold") && !name.contains("black");
                    if ext_ok && cjkish && regular {
                        out.push(path);
                    }
                }
            }
        }
    }
    for root in &roots {
        walk(root, 0, &mut found);
    }
    found.sort_by_key(|p| {
        let n = p.to_string_lossy().to_lowercase();
        (!n.contains("serif"), n)
    });
    found
}

fn face_family(face: &ttf_parser::Face<'_>) -> String {
    let mut fallback = String::new();
    for name in face.names() {
        if name.name_id == 4 || name.name_id == 1 {
            if let Some(s) = name.to_string() {
                if !s.trim().is_empty() {
                    if name.name_id == 4 {
                        return s;
                    }
                    fallback = s;
                }
            }
        }
    }
    fallback
}

/// Pick the Simplified-Chinese face of a collection (name contains
/// " SC" / "Hans" / "Simplified"), else the first face that actually
/// has common Han glyphs.
fn pick_face(data: &[u8]) -> Option<(u32, String)> {
    let count = ttf_parser::fonts_in_collection(data).unwrap_or(1).max(1);
    let mut first_with_han: Option<(u32, String)> = None;
    for idx in 0..count {
        let Ok(face) = ttf_parser::Face::parse(data, idx) else { continue };
        let family = face_family(&face);
        let has_han = face.glyph_index('的').is_some() && face.glyph_index('雾').is_some();
        if !has_han {
            continue;
        }
        let upper = family.to_uppercase();
        if upper.contains(" SC") || upper.ends_with("SC") || upper.contains("HANS")
            || upper.contains("SIMPLIFIED") || upper.contains("MICROHEI") || upper.contains("ZENHEI")
        {
            return Some((idx, family));
        }
        if first_with_han.is_none() {
            first_with_han = Some((idx, family));
        }
    }
    first_with_han
}

/// Locate a usable CJK font file. Returns (path, bytes, face index, family).
pub fn find_cjk_font() -> Result<(PathBuf, Vec<u8>, u32, String)> {
    let mut tried: Vec<PathBuf> = candidate_paths();
    for path in scan_font_dirs() {
        if !tried.contains(&path) {
            tried.push(path);
        }
    }
    for path in &tried {
        if !path.is_file() {
            continue;
        }
        let Ok(data) = std::fs::read(path) else { continue };
        if let Some((idx, family)) = pick_face(&data) {
            return Ok((path.clone(), data, idx, family));
        }
    }
    anyhow::bail!(
        "未找到可嵌入的中文字体，PDF 导出已中止（不会再用阅读器替代字体冒充）。\
         请安装 Noto CJK 字体（如 Debian/Ubuntu: sudo apt install fonts-noto-cjk），\
         或设置环境变量 NOVEL_STUDIO_PDF_FONT 指向一个含简体中文的 .ttc/.otf/.ttf 字体文件后重试。"
    )
}

/// Build the embedded subset for exactly `used` characters.
pub fn embed_subset(used: &BTreeSet<char>) -> Result<EmbeddedFont> {
    let (path, data, face_index, family) = find_cjk_font()?;
    embed_subset_from(&path, &data, face_index, &family, used)
}

pub(crate) fn embed_subset_from(
    path: &PathBuf,
    data: &[u8],
    face_index: u32,
    family: &str,
    used: &BTreeSet<char>,
) -> Result<EmbeddedFont> {
    let face = ttf_parser::Face::parse(data, face_index)
        .map_err(|e| anyhow::anyhow!("解析字体 {} 失败: {e:?}", path.display()))?;
    let upem = face.units_per_em() as f32;
    let scale = 1000.0 / upem;

    // Deterministic remap order (sorted chars) so exports are stable.
    let mut remapper = subsetter::GlyphRemapper::new();
    let mut cid_of: HashMap<char, u16> = HashMap::with_capacity(used.len());
    let mut widths: Vec<f32> = vec![1000.0]; // CID 0 = .notdef
    let mut unicode_of_cid: Vec<char> = vec!['\0'];
    let mut missing: Vec<char> = Vec::new();
    // Fallback glyph for missing characters: □ if the font has it.
    let fallback_gid = face.glyph_index('□').map(|g| g.0);
    for &c in used {
        if c == '\n' || c == '\r' || c == '\t' {
            continue;
        }
        let gid = match face.glyph_index(c) {
            Some(g) => g.0,
            None => {
                missing.push(c);
                match fallback_gid {
                    Some(g) => g,
                    None => {
                        cid_of.insert(c, 0);
                        continue;
                    }
                }
            }
        };
        if let Some(cid) = remapper.get(gid) {
            cid_of.insert(c, cid);
            continue;
        }
        let cid = remapper.remap(gid);
        debug_assert_eq!(cid as usize, widths.len());
        let advance = face
            .glyph_hor_advance(ttf_parser::GlyphId(gid))
            .map(|a| a as f32 * scale)
            .unwrap_or(1000.0);
        widths.push(advance);
        unicode_of_cid.push(c);
        cid_of.insert(c, cid);
    }

    let subset_bytes = subsetter::subset(data, face_index, &remapper)
        .map_err(|e| anyhow::anyhow!("字体子集化失败（{}）: {e:?}", path.display()))
        .context("PDF 嵌入字体生成失败")?;
    let is_cff = subset_bytes.starts_with(b"OTTO");

    // Subset tag: six uppercase letters from a hash of the subset,
    // per PDF convention (e.g. ABCDEF+NotoSerifCJKSC).
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in &subset_bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let mut tag = String::new();
    let mut h = hash;
    for _ in 0..6 {
        tag.push((b'A' + (h % 26) as u8) as char);
        h /= 26;
    }
    let clean_family: String = family
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let clean_family = if clean_family.is_empty() { "NovelStudioCJK".to_string() } else { clean_family };

    let bbox = face.global_bounding_box();
    Ok(EmbeddedFont {
        subset_bytes,
        is_cff,
        base_font: format!("{tag}+{clean_family}"),
        family: family.to_string(),
        source: format!("{} (face {face_index})", path.display()),
        cid_of,
        widths,
        unicode_of_cid,
        bbox: [
            (bbox.x_min as f32 * scale) as i32,
            (bbox.y_min as f32 * scale) as i32,
            (bbox.x_max as f32 * scale) as i32,
            (bbox.y_max as f32 * scale) as i32,
        ],
        ascent: (face.ascender() as f32 * scale) as i32,
        descent: (face.descender() as f32 * scale) as i32,
        cap_height: face
            .capital_height()
            .map(|v| (v as f32 * scale) as i32)
            .unwrap_or(700),
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subset_embeds_only_used_glyphs() {
        // Real system font on the dev/CI machine; on a machine without
        // any CJK font the export error path is what we can assert.
        match find_cjk_font() {
            Ok((path, data, idx, family)) => {
                let used: BTreeSet<char> = "雾港来信第章灯塔的光一明一灭abc0123 。，".chars().collect();
                let font = embed_subset_from(&path, &data, idx, &family, &used).unwrap();
                // True subset: orders of magnitude below the ~26MB TTC.
                assert!(
                    font.subset_bytes.len() < 200_000,
                    "subset too large: {} bytes from {}",
                    font.subset_bytes.len(),
                    path.display()
                );
                assert!(font.glyph_count() <= used.len() + 1);
                assert!(font.cid_of.contains_key(&'雾'));
                // CJK glyphs are full-width in Noto CJK.
                assert!((font.char_width_pt('雾', 12.0) - 12.0).abs() < 0.6);
                // Latin glyphs use their real (narrower) advance.
                assert!(font.char_width_pt('a', 12.0) < 9.0);
                assert!(font.base_font.contains('+'));
                assert!(font.missing.is_empty(), "missing: {:?}", font.missing);
            }
            Err(e) => {
                // No CJK font here: the error must tell the user how to fix it.
                assert!(e.to_string().contains("NOVEL_STUDIO_PDF_FONT"), "{e}");
            }
        }
    }
}
