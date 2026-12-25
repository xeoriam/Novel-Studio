//! Vector-RAG text primitives: chunking, content hashing, cosine
//! similarity and embedding (de)serialization. The embedding index
//! itself is stored by `crate::store::search`; vectors come from
//! Ollama via `super::ollama::embed_at_timeout`.

use crate::store::util::split_paragraphs;

/// FNV-1a 64-bit content hash (hex). Deterministic, dependency-free;
/// used for incremental embedding index and paragraph staleness.
pub fn content_hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f64, 0f64, 0f64);
    for i in 0..a.len() {
        dot += a[i] as f64 * b[i] as f64;
        na += (a[i] as f64).powi(2);
        nb += (b[i] as f64).powi(2);
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

pub fn vec_to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}
pub fn blob_to_vec(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

/// Chunk text at ~`max_chars`, preferring paragraph boundaries.
pub fn chunk_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for para in split_paragraphs(text) {
        if para.chars().count() > max_chars {
            if !cur.is_empty() { chunks.push(std::mem::take(&mut cur)); }
            let chars: Vec<char> = para.chars().collect();
            for w in chars.chunks(max_chars) {
                chunks.push(w.iter().collect());
            }
            continue;
        }
        if !cur.is_empty() && cur.chars().count() + para.chars().count() + 2 > max_chars {
            chunks.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() { cur.push_str("\n\n"); }
        cur.push_str(&para);
    }
    if !cur.is_empty() { chunks.push(cur); }
    if chunks.is_empty() && !text.trim().is_empty() {
        chunks.push(text.trim().to_string());
    }
    chunks
}

pub fn chunk_count(text: &str) -> usize {
    let n = text.chars().count();
    if n == 0 { 0 } else { n.div_ceil(800) }
}
