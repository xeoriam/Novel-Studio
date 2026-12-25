//! Local-first storage layer.
//!
//! Layout (PRD section 6, simplified):
//! ```text
//! <root>/Projects/<slug>/
//!   project.json          project metadata
//!   project.db            SQLite: chapters/scenes/characters/world/timeline/activity
//!   Manuscript/Chinese/   scene bodies (Markdown, zh)
//!   Manuscript/English/   scene bodies (Markdown, en, same scene id)
//!   Characters/ Worldbuilding/ Plot/ Timeline/ Research/ Assets/ Exports/ Archive/
//! ```
//! The UI never touches SQLite/files directly; it goes through this module.

pub(crate) mod ai_history;
pub(crate) mod backup;
pub(crate) mod editing;
pub(crate) mod entities;
pub(crate) mod keybindings;
pub(crate) mod lock;
pub(crate) mod pro;
pub(crate) mod project;
pub(crate) mod sample;
pub(crate) mod search;
pub(crate) mod supplement;
pub(crate) mod stats;
pub(crate) mod structure;
pub(crate) mod trash;
pub(crate) mod types;
pub(crate) mod util;
pub(crate) mod versions;
pub(crate) mod writing;

// Public API kept compatible with the former monolithic `store.rs`:
// everything that was `store::X` is still `store::X`, including items
// whose implementation now lives in checks / export / ai::rag.
#[allow(unused_imports)]
pub use ai_history::input_summary;
#[allow(unused_imports)]
pub use backup::{check_db_file, read_zip_store, restore_backup_bytes, restore_backup_package};
pub use writing::*;
pub use editing::*;
#[allow(unused_imports)]
pub use keybindings::*;
#[allow(unused_imports)]
pub use lock::{
    HEARTBEAT_STALE_SECS, LOCK_FILE_NAME, LockInfo, OpenMode, ProjectLockedError, read_lock,
};
#[allow(unused_imports)]
pub use project::{DB_BUSY_TIMEOUT_MS, Project, list_projects};
#[allow(unused_imports)]
pub use sample::ensure_sample_project;
#[allow(unused_imports)]
pub use stats::daily_word_deltas;
#[allow(unused_imports)]
pub use structure::*;
pub use pro::*;
pub use supplement::*;
#[allow(unused_imports)]
pub use types::*;
#[allow(unused_imports)]
pub use util::*;

#[allow(unused_imports)]
pub use crate::ai::rag::{
    blob_to_vec, chunk_count, chunk_text, content_hash, cosine_similarity, vec_to_blob,
};
#[allow(unused_imports)]
pub use crate::checks::{
    find_dep_cycle, terms_missing_in_english, timeline_issues_for, translation_issues_for_scene,
};
#[allow(unused_imports)]
pub use crate::export::{
    build_docx, build_odt, build_pdf, import_document_as_project, parse_document_file,
    verify_pdf, CancelToken, CompileOutcome, CompilePreset, ExportOptions,
    ExportPreview, ExportTemplate, ImportReport, ImportedBook,
};
