//! Minimal zip writer/reader shared by the DOCX/ODT exporters, the
//! DOCX/ODT importer and the backup package. Writing supports stored
//! and DEFLATE entries (v0.7.0: DOCX/ODT bodies are deflated, which
//! matters at novel length; the ODT `mimetype` entry stays stored and
//! first, as the OpenDocument spec requires). Reading supports both
//! methods, so old stored-only backup packages and real-world
//! DOCX/ODT files (deflated by Word/LibreOffice) both parse.

use anyhow::{Context, Result};
use std::io::{Read, Write};

/// Single-pass XML escaping into a caller buffer. The old version
/// chained four `str::replace` passes (four allocations per paragraph).
pub(crate) fn xml_escape_into(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

pub(crate) fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    xml_escape_into(&mut out, s);
    out
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut k = 0;
        while k < 8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            k += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Table-driven CRC-32 (the old bit-at-a-time loop cost 8 iterations
/// per byte over multi-megabyte document.xml payloads).
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc = CRC_TABLE[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::DeflateEncoder::new(
        Vec::with_capacity(data.len() / 3 + 64),
        flate2::Compression::fast(),
    );
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

pub(crate) fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 3 + 64),
        flate2::Compression::fast(),
    );
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

pub(crate) fn inflate(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut dec = flate2::read::DeflateDecoder::new(data);
    let mut out = Vec::with_capacity(expected);
    dec.read_to_end(&mut out).context("zip 条目解压失败（文件损坏？）")?;
    Ok(out)
}

/// One zip entry to write. `zip_write` falls back to stored when
/// deflate would grow the entry (images, tiny files).
pub(crate) struct ZipEntry<'a> {
    pub name: &'a str,
    pub data: &'a [u8],
    pub compress: bool,
}

pub(crate) fn zip_write(entries: &[ZipEntry<'_>]) -> Vec<u8> {
    let total: usize = entries.iter().map(|e| e.data.len() + e.name.len() + 64).sum();
    let mut out = Vec::with_capacity(total);
    let mut central = Vec::with_capacity(entries.len() * 64);
    for entry in entries {
        let (method, payload): (u16, std::borrow::Cow<'_, [u8]>) = if entry.compress {
            let packed = deflate(entry.data);
            if packed.len() < entry.data.len() {
                (8, std::borrow::Cow::Owned(packed))
            } else {
                (0, std::borrow::Cow::Borrowed(entry.data))
            }
        } else {
            (0, std::borrow::Cow::Borrowed(entry.data))
        };
        let crc = crc32(entry.data);
        let offset = out.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // date 1980-01-01
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&payload);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&method.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x21u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        central.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        // extra(2) comment(2) disk(2) int-attrs(2) ext-attrs(4)
        central.extend_from_slice(&[0u8; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(entry.name.as_bytes());
    }
    let cd_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Stored-only zip (backup package format; kept byte-compatible).
pub(crate) fn zip_store(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let wrapped: Vec<ZipEntry<'_>> = entries
        .iter()
        .map(|(name, data)| ZipEntry { name, data, compress: false })
        .collect();
    zip_write(&wrapped)
}

/// Read a zip archive (stored + deflate) via the central directory,
/// falling back to a local-header scan. Rejects unsafe paths and
/// unsupported compression methods.
pub(crate) fn read_zip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let rd32 = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let rd16 = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);

    let mut eocd: Option<usize> = None;
    if bytes.len() >= 22 {
        let start = bytes.len().saturating_sub(22 + 65_536);
        let mut i = bytes.len() - 22;
        loop {
            if &bytes[i..i + 4] == b"PK\x05\x06" {
                eocd = Some(i);
                break;
            }
            if i == start {
                break;
            }
            i -= 1;
        }
    }

    fn push_entry(
        name: String,
        method: u16,
        payload: &[u8],
        raw_size: usize,
        out: &mut Vec<(String, Vec<u8>)>,
    ) -> Result<()> {
        anyhow::ensure!(
            !name.starts_with('/') && !name.split('/').any(|p| p == ".."),
            "压缩包包含不安全路径: {name}"
        );
        if name.ends_with('/') {
            return Ok(());
        }
        let data = match method {
            0 => payload.to_vec(),
            8 => inflate(payload, raw_size)?,
            other => anyhow::bail!("压缩包条目 {name} 使用了不支持的压缩方法 {other}"),
        };
        out.push((name, data));
        Ok(())
    }

    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(eocd) = eocd {
        let count = rd16(eocd + 10) as usize;
        let mut pos = rd32(eocd + 16) as usize;
        for _ in 0..count {
            anyhow::ensure!(
                pos + 46 <= bytes.len() && &bytes[pos..pos + 4] == b"PK\x01\x02",
                "压缩包中央目录损坏"
            );
            let method = rd16(pos + 10);
            let comp_size = rd32(pos + 20) as usize;
            let raw_size = rd32(pos + 24) as usize;
            let name_len = rd16(pos + 28) as usize;
            let extra_len = rd16(pos + 30) as usize;
            let comment_len = rd16(pos + 32) as usize;
            let local_offset = rd32(pos + 42) as usize;
            anyhow::ensure!(pos + 46 + name_len <= bytes.len(), "压缩包中央目录损坏");
            let name = String::from_utf8_lossy(&bytes[pos + 46..pos + 46 + name_len]).into_owned();
            anyhow::ensure!(
                local_offset + 30 <= bytes.len()
                    && &bytes[local_offset..local_offset + 4] == b"PK\x03\x04",
                "压缩包条目 {name} 的本地头损坏"
            );
            let data_start =
                local_offset + 30 + rd16(local_offset + 26) as usize + rd16(local_offset + 28) as usize;
            anyhow::ensure!(data_start + comp_size <= bytes.len(), "压缩包条目 {name} 已截断");
            push_entry(name, method, &bytes[data_start..data_start + comp_size], raw_size, &mut out)?;
            pos += 46 + name_len + extra_len + comment_len;
        }
    } else {
        let mut pos = 0usize;
        while pos + 30 <= bytes.len() && &bytes[pos..pos + 4] == b"PK\x03\x04" {
            let method = rd16(pos + 8);
            let comp_size = rd32(pos + 18) as usize;
            let raw_size = rd32(pos + 22) as usize;
            let name_len = rd16(pos + 26) as usize;
            let extra_len = rd16(pos + 28) as usize;
            let name_start = pos + 30;
            let data_start = name_start + name_len + extra_len;
            anyhow::ensure!(data_start + comp_size <= bytes.len(), "压缩包已截断");
            let name = String::from_utf8_lossy(&bytes[name_start..name_start + name_len]).into_owned();
            push_entry(name, method, &bytes[data_start..data_start + comp_size], raw_size, &mut out)?;
            pos = data_start + comp_size;
        }
    }
    anyhow::ensure!(!out.is_empty(), "压缩包为空或格式不正确");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_deflate_roundtrip_and_stored_compat() {
        let big = "雾港的雾还没有散，灯塔的光一明一灭。".repeat(2000);
        let bytes = zip_write(&[
            ZipEntry { name: "mimetype", data: b"application/vnd.oasis.opendocument.text", compress: false },
            ZipEntry { name: "content.xml", data: big.as_bytes(), compress: true },
            ZipEntry { name: "tiny.txt", data: b"hi", compress: true },
        ]);
        assert!(bytes.len() < big.len() / 4, "{} vs {}", bytes.len(), big.len());
        let entries = read_zip(&bytes).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, "mimetype");
        assert_eq!(String::from_utf8(entries[1].1.clone()).unwrap(), big);
        assert_eq!(entries[2].1, b"hi");
        let old = zip_store(&[("a.txt", b"hello".as_slice())]);
        assert_eq!(read_zip(&old).unwrap()[0].1, b"hello");
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let evil = zip_store(&[("../evil.txt", b"x".as_slice())]);
        assert!(read_zip(&evil).is_err());
    }
}
