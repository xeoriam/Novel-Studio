//! Vector-index build job (v0.7.0): per-chunk progress, bounded
//! per-chunk retry, whole-batch failure collection and cooperative
//! cancellation. Pure orchestration — the caller supplies the embed
//! and upsert closures (real Ollama in the app, a mock in tests), so
//! the retry/cancel logic itself is unit-testable without a model.

use anyhow::Result;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::store::types::EmbedDoc;

/// Default per-chunk retry budget: 1 initial try + 2 retries.
pub const DEFAULT_MAX_RETRIES: usize = 2;

/// Progress event emitted while the job runs (UI renders these live).
#[derive(Clone, Debug, PartialEq)]
pub enum IndexEvent {
    /// About to embed chunk `done + 1` of `total`.
    ChunkStarted { done: usize, total: usize, title: String },
    /// A chunk succeeded; `done` chunks are now stored.
    ChunkDone { done: usize, total: usize, title: String },
    /// A chunk failed one attempt and will be retried (attempt is
    /// 1-based; `max_attempts` includes the initial try).
    ChunkRetrying { title: String, attempt: usize, max_attempts: usize, error: String },
    /// A chunk exhausted its retries; the batch continues with the rest.
    ChunkFailed { title: String, error: String },
}

/// Final outcome of an index build.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexOutcome {
    pub total: usize,
    pub done: usize,
    /// (doc_key, title, last error) for chunks that exhausted retries;
    /// the UI offers a whole-batch retry for exactly these.
    pub failed: Vec<(String, String, String)>,
    pub cancelled: bool,
}

impl IndexOutcome {
    pub fn describe(&self, model: &str) -> String {
        if self.cancelled {
            format!(
                "向量索引已取消：已处理 {}/{} 个分块（模型 {model}），已完成部分保留，可再次构建继续",
                self.done, self.total
            )
        } else if self.failed.is_empty() {
            format!("向量索引完成：处理 {} 个分块（模型 {model}）", self.done)
        } else {
            format!(
                "向量索引部分完成：成功 {}、失败 {} 个分块（模型 {model}）。失败：{}。可点「重试失败分块」整批重试",
                self.done,
                self.failed.len(),
                self.failed
                    .iter()
                    .map(|(_, t, e)| format!("「{t}」{e}"))
                    .collect::<Vec<_>>()
                    .join("；")
            )
        }
    }
}

/// Run an index build over `docs`.
///
/// - `embed` is called per chunk (with its own timeout inside);
///   failures retry up to `max_retries` extra times.
/// - `upsert` stores a successful vector; an upsert failure counts as
///   a chunk failure (also retried, since it may be transient I/O).
/// - `cancel` is checked before every chunk and every retry; when set,
///   the job stops promptly and reports `cancelled` with partial
///   progress kept.
/// - `on_event` receives progress for live UI updates.
pub fn run_index_job<E, U, F>(
    docs: &[EmbedDoc],
    max_retries: usize,
    cancel: &AtomicBool,
    mut embed: E,
    mut upsert: U,
    mut on_event: F,
) -> IndexOutcome
where
    E: FnMut(&EmbedDoc) -> Result<Vec<f32>>,
    U: FnMut(&EmbedDoc, &[f32]) -> Result<()>,
    F: FnMut(IndexEvent),
{
    let mut outcome = IndexOutcome { total: docs.len(), ..Default::default() };
    let max_attempts = max_retries + 1;
    for doc in docs {
        if cancel.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        on_event(IndexEvent::ChunkStarted {
            done: outcome.done,
            total: outcome.total,
            title: doc.title.clone(),
        });
        let mut last_error = String::new();
        let mut stored = false;
        for attempt in 1..=max_attempts {
            if attempt > 1 && cancel.load(Ordering::Relaxed) {
                outcome.cancelled = true;
                break;
            }
            match embed(doc).and_then(|v| {
                if v.is_empty() {
                    anyhow::bail!("embedding 向量为空")
                }
                upsert(doc, &v)
            }) {
                Ok(()) => {
                    stored = true;
                    break;
                }
                Err(e) => {
                    last_error = format!("{e}");
                    if attempt < max_attempts {
                        on_event(IndexEvent::ChunkRetrying {
                            title: doc.title.clone(),
                            attempt,
                            max_attempts,
                            error: last_error.clone(),
                        });
                    }
                }
            }
        }
        if outcome.cancelled {
            break;
        }
        if stored {
            outcome.done += 1;
            on_event(IndexEvent::ChunkDone {
                done: outcome.done,
                total: outcome.total,
                title: doc.title.clone(),
            });
        } else {
            outcome
                .failed
                .push((doc.doc_key.clone(), doc.title.clone(), last_error.clone()));
            on_event(IndexEvent::ChunkFailed { title: doc.title.clone(), error: last_error });
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    fn doc(key: &str, title: &str) -> EmbedDoc {
        EmbedDoc {
            doc_key: key.into(),
            kind: "scene".into(),
            entity_id: "s".into(),
            chapter_id: String::new(),
            title: title.into(),
            content: title.into(),
            content_hash: "h".into(),
        }
    }

    #[test]
    fn index_job_retries_then_succeeds_and_collects_failures() {
        let docs = vec![doc("a", "甲"), doc("b", "乙"), doc("c", "丙")];
        // 乙 fails twice then succeeds (within retry budget);
        // 丙 always fails (exhausts retries, batch still completes).
        let attempts: Rc<RefCell<HashMap<String, usize>>> = Default::default();
        let attempts2 = attempts.clone();
        let stored: Rc<RefCell<Vec<String>>> = Default::default();
        let stored2 = stored.clone();
        let events: Rc<RefCell<Vec<IndexEvent>>> = Default::default();
        let events2 = events.clone();
        let cancel = AtomicBool::new(false);
        let outcome = run_index_job(
            &docs,
            2,
            &cancel,
            |d| {
                let n = {
                    let mut m = attempts2.borrow_mut();
                    let e = m.entry(d.doc_key.clone()).or_insert(0);
                    *e += 1;
                    *e
                };
                match d.doc_key.as_str() {
                    "b" if n < 3 => anyhow::bail!("mock 临时失败 {n}"),
                    "c" => anyhow::bail!("mock 永久失败"),
                    _ => Ok(vec![1.0, 0.0]),
                }
            },
            |d, _v| {
                stored2.borrow_mut().push(d.doc_key.clone());
                Ok(())
            },
            |e| events2.borrow_mut().push(e),
        );
        assert_eq!(outcome.done, 2);
        assert_eq!(outcome.failed.len(), 1);
        assert_eq!(outcome.failed[0].0, "c");
        assert!(!outcome.cancelled);
        assert_eq!(*stored.borrow(), vec!["a".to_string(), "b".to_string()]);
        // 乙 was attempted exactly 3 times (1 + 2 retries), 丙 too.
        assert_eq!(attempts.borrow()["b"], 3);
        assert_eq!(attempts.borrow()["c"], 3);
        let ev = events.borrow();
        assert!(ev.iter().any(|e| matches!(e, IndexEvent::ChunkRetrying { title, .. } if title == "乙")));
        assert!(ev.iter().any(|e| matches!(e, IndexEvent::ChunkFailed { title, .. } if title == "丙")));
        assert!(outcome.describe("bge-m3").contains("重试失败分块"));
    }

    #[test]
    fn index_job_cancels_between_chunks() {
        let docs = vec![doc("a", "甲"), doc("b", "乙"), doc("c", "丙")];
        let cancel = AtomicBool::new(false);
        // Cancel from inside the first embed call: the job must stop
        // before chunk 乙 and keep 甲's progress.
        let outcome = run_index_job(
            &docs,
            2,
            &cancel,
            |d| {
                if d.doc_key == "a" {
                    cancel.store(true, Ordering::Relaxed);
                }
                Ok(vec![1.0])
            },
            |_, _| Ok(()),
            |_| {},
        );
        assert!(outcome.cancelled);
        assert_eq!(outcome.done, 1);
        assert!(outcome.describe("bge-m3").contains("已取消"));
    }
}
