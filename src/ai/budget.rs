//! Token / context-budget estimation (v0.7.0 AI polish).
//!
//! This is a *heuristic estimate*, never an exact tokenizer count:
//! - CJK character ≈ 0.8 token (common Chinese models land roughly in
//!   the 0.6–1.0 token/字 range depending on vocabulary);
//! - a run of ASCII letters/digits ≈ 1 token per 4 characters
//!   (minimum 1 per word);
//! - punctuation / symbols ≈ 0.5 token each; whitespace is free.
//! The UI must label every number derived here as 「估算」.

/// Estimated token count for `text` (heuristic, see module docs).
pub fn estimate_tokens(text: &str) -> usize {
    let mut total = 0f64;
    let mut ascii_run = 0usize;
    let flush = |run: &mut usize, total: &mut f64| {
        if *run > 0 {
            *total += ((*run as f64) / 4.0).ceil().max(1.0);
            *run = 0;
        }
    };
    for c in text.chars() {
        if is_cjk(c) {
            flush(&mut ascii_run, &mut total);
            total += 0.8;
        } else if c.is_ascii_alphanumeric() {
            ascii_run += 1;
        } else if c.is_whitespace() {
            flush(&mut ascii_run, &mut total);
        } else {
            flush(&mut ascii_run, &mut total);
            total += 0.5;
        }
    }
    flush(&mut ascii_run, &mut total);
    total.ceil() as usize
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF
        | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

/// One context-budget reading for a pending AI call.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextBudget {
    /// Estimated tokens of the instruction / question itself.
    pub instruction_tokens: usize,
    /// Estimated tokens of the manuscript / retrieved context.
    pub context_tokens: usize,
    /// Configured context-window limit the estimate is compared to.
    pub limit: usize,
}

impl ContextBudget {
    pub fn new(instruction: &str, context: &str, limit: usize) -> Self {
        Self {
            instruction_tokens: estimate_tokens(instruction),
            context_tokens: estimate_tokens(context),
            limit: limit.max(1),
        }
    }
    pub fn total(&self) -> usize {
        self.instruction_tokens + self.context_tokens
    }
    pub fn over_limit(&self) -> bool {
        self.total() > self.limit
    }
    pub fn percent(&self) -> usize {
        self.total() * 100 / self.limit
    }
    /// UI line; always labelled as an estimate with the method named.
    pub fn describe(&self) -> String {
        format!(
            "上下文预算（估算）：要求约 {} + 正文/引用约 {} = 约 {} tokens，占上限 {} 的 {}%{}。估算方法：中文约 1 字≈0.8 token（常见模型约 0.6–1.0）、英文约 4 字符≈1 token，非精确分词。",
            self.instruction_tokens,
            self.context_tokens,
            self.total(),
            self.limit,
            self.percent(),
            if self.over_limit() {
                "，⚠ 已超上限，模型可能截断上下文"
            } else {
                ""
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_tokens_heuristic() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("   \n\t"), 0);
        // 100 Chinese chars ≈ 80 tokens at 0.8/字
        assert_eq!(estimate_tokens(&"雾".repeat(100)), 80);
        // English: ~4 chars/token, min 1 per word
        let en = estimate_tokens("the fog harbor lighthouse");
        assert!((5..=9).contains(&en), "en={en}");
        assert_eq!(estimate_tokens("a"), 1);
        // mixed text adds up, punctuation counts a little
        let mixed = estimate_tokens("雾港 Fog Harbor。");
        assert!(mixed >= 4 && mixed <= 8, "mixed={mixed}");
        // monotonic: more text never estimates fewer tokens
        assert!(estimate_tokens("雾港来信雾港来信") > estimate_tokens("雾港来信"));
    }

    #[test]
    fn context_budget_flags_overflow() {
        let ok = ContextBudget::new("润色", &"雾".repeat(100), 8192);
        assert!(!ok.over_limit());
        assert!(ok.describe().contains("估算"));
        assert!(ok.describe().contains("0.8"));
        let over = ContextBudget::new("润色", &"雾".repeat(20_000), 8192);
        assert!(over.over_limit());
        assert!(over.percent() > 100);
        assert!(over.describe().contains("超上限"));
    }
}
