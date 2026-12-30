//! Local AI: Ollama HTTP client (`ollama`, incl. streaming + degraded
//! mode), versioned prompt templates (`prompts`), vector-RAG text
//! primitives (`rag`), index-build orchestration (`index_job`),
//! selection rewrite (`rewrite`), token budget estimation (`budget`),
//! lexical synonym expansion (`synonyms`) and the recall test set
//! (`recall`). Localhost only; when Ollama is not running we report
//! "not connected" / 本地规则模式， never fake a status or a result.

pub(crate) mod budget;
pub(crate) mod depth;
pub(crate) mod index_job;
pub(crate) mod ollama;
pub(crate) mod prompts;
pub(crate) mod rag;
pub(crate) mod recall;
pub(crate) mod rewrite;
pub(crate) mod scene;
pub(crate) mod structure;
pub(crate) mod synonyms;

#[allow(unused_imports)]
pub use budget::*;
pub use depth::*;
#[allow(unused_imports)]
pub use index_job::*;
#[allow(unused_imports)]
pub use ollama::*;
#[allow(unused_imports)]
pub use prompts::*;
#[allow(unused_imports)]
pub use rag::*;
#[allow(unused_imports)]
pub use recall::*;
#[allow(unused_imports)]
pub use rewrite::*;
pub use scene::*;
pub use structure::*;
#[allow(unused_imports)]
pub use synonyms::*;
