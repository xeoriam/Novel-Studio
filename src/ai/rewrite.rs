//! Selection-level AI rewrite (v0.7.0): capture a manuscript selection,
//! ask the model for a replacement + reason, and apply it *only* to the
//! captured byte range after verifying the document still matches.
//!
//! Safety rule: if the body changed since capture (the captured range no
//! longer holds the original text, or its content hash differs), the
//! apply is refused — never guess a new position, never silently move.

use anyhow::{Result, bail};

use super::rag::content_hash;

/// A captured selection in one scene body (byte offsets, like the
/// annotation offsets used elsewhere in the app).
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub scene_id: String,
    pub lang: String,
    pub start: usize,
    pub end: usize,
    pub original: String,
    /// FNV-1a content hash of `original` at capture time.
    pub hash: String,
}

impl Selection {
    /// Capture `body[start..end]`; refuses empty / out-of-range /
    /// non-char-boundary ranges (Chinese text is multi-byte, so a
    /// mid-character offset must never be accepted).
    pub fn capture(
        scene_id: &str,
        lang: &str,
        body: &str,
        start: usize,
        end: usize,
    ) -> Result<Self> {
        if start >= end {
            bail!("选区为空：请先在正文中选中一段文字");
        }
        if end > body.len() || !body.is_char_boundary(start) || !body.is_char_boundary(end) {
            bail!("选区偏移无效（超出正文或落在多字节字符中间），已拒绝");
        }
        let original = body[start..end].to_string();
        Ok(Self {
            scene_id: scene_id.to_string(),
            lang: lang.to_string(),
            start,
            end,
            hash: content_hash(&original),
            original,
        })
    }

    /// True when `body` still holds exactly the captured text at the
    /// captured offsets (content comparison + hash).
    pub fn still_matches(&self, body: &str) -> bool {
        body.len() >= self.end
            && body.is_char_boundary(self.start)
            && body.is_char_boundary(self.end)
            && &body[self.start..self.end] == self.original.as_str()
            && content_hash(&body[self.start..self.end]) == self.hash
    }
}

/// Apply `suggestion` to the captured range of `body`, returning the new
/// full body. Refuses (document unchanged) when the document drifted.
pub fn apply_selection_rewrite(body: &str, sel: &Selection, suggestion: &str) -> Result<String> {
    if !sel.still_matches(body) {
        bail!(
            "正文已在生成建议后被修改，选区原文对不上（防错位）：已拒绝替换，请重新选中文字再生成"
        );
    }
    let mut out = String::with_capacity(body.len() + suggestion.len());
    out.push_str(&body[..sel.start]);
    out.push_str(suggestion);
    out.push_str(&body[sel.end..]);
    Ok(out)
}

/// Parse the model's `【建议】…【原因】…` reply. If the markers are
/// missing, the whole reply is the suggestion and the reason says so —
/// we never invent a reason the model did not give.
pub fn parse_rewrite_suggestion(text: &str) -> (String, String) {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("【建议】") {
        if let Some(pos) = rest.find("【原因】") {
            let suggestion = rest[..pos].trim().to_string();
            let reason = rest[pos + "【原因】".len()..].trim().to_string();
            if !suggestion.is_empty() {
                return (
                    suggestion,
                    if reason.is_empty() {
                        "模型未给出原因".to_string()
                    } else {
                        reason
                    },
                );
            }
        }
        let suggestion = rest.trim().to_string();
        if !suggestion.is_empty() {
            return (suggestion, "模型未给出原因".to_string());
        }
    }
    (t.to_string(), "模型未按格式给出原因".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_replace_only_range_chinese_offsets() {
        // Multi-byte Chinese: offsets are bytes, replacement must land
        // exactly on the selected characters and nowhere else.
        let body = "雾从海面上漫过来，林晚舟站在防波堤的尽头。灯塔的光一明一灭。";
        let start = body.find("林晚舟站在").unwrap();
        let end = start + "林晚舟站在".len();
        let sel = Selection::capture("sc1", "zh", body, start, end).unwrap();
        assert_eq!(sel.original, "林晚舟站在");
        let out = apply_selection_rewrite(body, &sel, "林晚舟立在").unwrap();
        assert_eq!(
            out,
            "雾从海面上漫过来，林晚舟立在防波堤的尽头。灯塔的光一明一灭。"
        );
        // start/end of document selections also work
        let head = Selection::capture("sc1", "zh", body, 0, "雾".len()).unwrap();
        assert!(apply_selection_rewrite(body, &head, "浓雾")
            .unwrap()
            .starts_with("浓雾从海面"));
    }

    #[test]
    fn selection_drift_is_refused() {
        let body = "灯塔的光一明一灭，像某种缓慢的呼吸。";
        let start = body.find("一明一灭").unwrap();
        let sel =
            Selection::capture("sc1", "zh", body, start, start + "一明一灭".len()).unwrap();
        // user edited inside the selection while the model was thinking
        let edited = "灯塔的光忽明忽暗，像某种缓慢的呼吸。";
        let err = apply_selection_rewrite(edited, &sel, "明灭不定").unwrap_err();
        assert!(format!("{err}").contains("防错位"), "{err}");
        // user inserted text before the selection (offsets shifted)
        let shifted = format!("远处，{body}");
        assert!(apply_selection_rewrite(&shifted, &sel, "明灭不定").is_err());
        // truncated document
        assert!(apply_selection_rewrite("灯塔", &sel, "x").is_err());
        // invalid captures
        assert!(Selection::capture("s", "zh", body, 3, 3).is_err()); // empty
        assert!(Selection::capture("s", "zh", body, 1, 4).is_err()); // mid-char
        assert!(Selection::capture("s", "zh", body, 0, body.len() + 3).is_err());
    }

    #[test]
    fn parse_suggestion_and_reason() {
        let (s, r) = parse_rewrite_suggestion("【建议】\n雾漫过防波堤。\n【原因】\n更凝练。");
        assert_eq!(s, "雾漫过防波堤。");
        assert_eq!(r, "更凝练。");
        let (s, r) = parse_rewrite_suggestion("直接给的改写，没有标记。");
        assert_eq!(s, "直接给的改写，没有标记。");
        assert!(r.contains("未按格式"));
        let (s, r) = parse_rewrite_suggestion("【建议】只有建议。");
        assert_eq!(s, "只有建议。");
        assert!(r.contains("未给出原因"));
    }
}
