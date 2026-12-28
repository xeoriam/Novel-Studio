//! v2.0.0 stage 4: PNG rasterisation (graph / The Press SVG)
//! and image re-encode for compress mode.
//!
//! resvg + image were already transitive deps via gpui;
//! pinning them directly adds no new crates. Honest limits:
//! SVG text renders with fonts resvg can find on the system
//! (missing CJK font = missing glyphs, surfaced in UI copy);
//! compress re-encodes to PNG (no JPEG encoder vendored) and
//! keeps whichever of original/re-encoded is smaller.

use anyhow::{Context, Result};

/// Rasterise an SVG document to PNG bytes at `scale`x.
/// Background is filled white first (paper), so transparent
/// SVG areas do not turn black in viewers.
pub fn svg_to_png(svg: &str, scale: f32) -> Result<Vec<u8>> {
    let scale = scale.clamp(0.25, 4.0);
    let mut opts = resvg::usvg::Options::default();
    opts.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_str(svg, &opts)
        .context("SVG 解析失败，无法光栅化为 PNG")?;
    let size = tree.size();
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    anyhow::ensure!(w <= 8000 && h <= 8000, "PNG 尺寸过大（{w}x{h}）");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)
        .context("PNG 画布分配失败")?;
    pixmap.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().context("PNG 编码失败")
}

#[derive(Clone, Debug)]
pub struct ReencodeOutcome {
    pub bytes: Vec<u8>,
    pub ext: String,
    pub width_px: u32,
    pub height_px: u32,
    /// Human note: what happened (resized / kept original...).
    pub note: String,
}

/// Compress-mode re-encode: decode, cap the long edge at
/// `max_edge`, re-encode PNG, keep the smaller of
/// original/re-encoded. Undecodable input returns the
/// original untouched with a note (never loses the image).
pub fn reencode_compress(
    bytes: &[u8],
    ext: &str,
    max_edge: u32,
) -> ReencodeOutcome {
    let fallback = |note: String| ReencodeOutcome {
        bytes: bytes.to_vec(),
        ext: ext.to_string(),
        width_px: 0,
        height_px: 0,
        note,
    };
    let img = match image::load_from_memory(bytes) {
        Ok(img) => img,
        Err(e) => return fallback(format!("图片无法解码重编码（{e}），保留原图")),
    };
    let (w, h) = (img.width(), img.height());
    let resized = if w.max(h) > max_edge && max_edge > 0 {
        img.thumbnail(max_edge, max_edge)
    } else {
        img
    };
    let (rw, rh) = (resized.width(), resized.height());
    let mut png: Vec<u8> = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png);
    if let Err(e) = resized.write_to(&mut cursor, image::ImageFormat::Png) {
        return fallback(format!("PNG 重编码失败（{e}），保留原图"));
    }
    if png.len() < bytes.len() {
        let note = format!(
            "已重编码：{w}x{h} → {rw}x{rh}，{} → {} 字节",
            bytes.len(), png.len());
        ReencodeOutcome {
            bytes: png,
            ext: "png".into(),
            width_px: rw,
            height_px: rh,
            note,
        }
    } else {
        let mut out = fallback(format!(
            "重编码后不更小（{} ≥ {} 字节），保留原图",
            png.len(),
            bytes.len()
        ));
        out.width_px = w;
        out.height_px = h;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_rasterises_to_png() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60">
            <rect x="0" y="0" width="120" height="60" fill="#2a1d14"/>
            <circle cx="60" cy="30" r="18" fill="#c9a86a"/></svg>"##;
        let png = svg_to_png(svg, 2.0).unwrap();
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        // IHDR width = 240 at 2x
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        assert_eq!(w, 240);
        assert!(svg_to_png("not svg", 1.0).is_err());
    }

    #[test]
    fn reencode_shrinks_oversized_png_and_keeps_small() {
        // Build a noisy 800x600 PNG in-memory (incompressible-ish
        // gradient), compress with max_edge 200.
        let mut img = image::RgbImage::new(800, 600);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]);
        }
        let mut bytes: Vec<u8> = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        let out = reencode_compress(&bytes, "png", 200);
        assert_eq!(out.ext, "png");
        assert!(out.width_px <= 200 && out.height_px <= 200);
        assert!(out.bytes.len() < bytes.len(), "{}", out.note);
        // Garbage input: original preserved with note.
        let bad = reencode_compress(b"junk", "png", 200);
        assert_eq!(bad.bytes, b"junk");
        assert!(bad.note.contains("保留原图"));
    }
}
