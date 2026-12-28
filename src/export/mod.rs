//! Book export/import: v0.7.0 deliverability + v0.9.0 Compile.
//! - `model`: template presets, options, format-neutral book IR.
//! - `compile`: R-19 presets/placeholders/preflight/manifest/cancel.
//! - `font`: system CJK font discovery + true glyph subsetting.
//! - `pdf`: PDF layout + verify_pdf self-check.
//! - `document`: DOCX/ODT builders (styles/TOC/header-footer fields).
//! - `formats`: EPUB/RTF/HTML/Fountain/Markdown-ext + validation.
//! - `import`: DOCX/ODT/EPUB/HTML/Fountain/RTF/MD reverse import.
//! - `zip`: stored+deflate zip writer/reader.
//! - `project_export`: compile pipeline on `Project`.

pub(crate) mod compile;
pub(crate) mod document;
pub(crate) mod font;
pub(crate) mod formats;
pub(crate) mod import;
pub(crate) mod model;
pub(crate) mod pdf;
pub(crate) mod project_export;
pub(crate) mod raster;
pub(crate) mod zip;

pub use compile::{
    CancelToken, CompilePreset, CompileProgress, ManifestEntry, PreflightReport,
};
pub use document::{build_docx, build_odt, build_pdf};
pub use import::{parse_document_file, ImportedBook};
pub use model::{ExportOptions, ExportPreview, ExportTemplate};
pub use pdf::verify_pdf;
pub use project_export::{import_document_as_project, CompileOutcome, ImportReport};
pub use raster::{reencode_compress, svg_to_png};
