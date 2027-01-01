//! GPUI user interface, split by page/component. `app` holds the
//! `NovelStudio` state and shell; each page module adds its view
//! methods via inherent impl blocks. Shared imports are re-exported
//! here so page modules can `use super::*;`.

pub(crate) mod ai_page;
pub(crate) mod app;
pub(crate) mod characters;
pub(crate) mod checks_panel;
pub(crate) mod components;
pub(crate) mod context_menu;
pub(crate) mod dashboard;
pub(crate) mod explorer;
pub(crate) mod graph_view;
pub(crate) mod export_panel;
pub(crate) mod inspector;
pub(crate) mod knowledge;
pub(crate) mod manuscript;
pub(crate) mod nocturne;
pub(crate) mod guide_panel;
pub(crate) mod open_delivery;
pub(crate) mod plot;
pub(crate) mod scene_ai;
pub(crate) mod struct_ai;
pub(crate) mod pro;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod structure;
pub(crate) mod supplement;
pub(crate) mod timeline;
pub(crate) mod workbench;
pub(crate) mod writing;
pub(crate) mod world;

#[allow(unused_imports)]
pub(crate) use app::{
    BinderDrag, DragKind, EventDrag, Module, NovelStudio, SceneDrag, SelSuggestion, Tab, TabDrag, TabKind,
    make_input, make_textarea,
};
pub(crate) use context_menu::{ContextMenuState, MenuTarget, TextDragState};
pub(crate) use scene_ai::{SceneAiPhase, SceneAiState};
pub(crate) use struct_ai::StructAiState;
pub(crate) use crate::commands::ObjectKind;
#[allow(unused_imports)]
pub(crate) use components::{btn, card, empty_state, floating_surface, field_label, fold_header, lucide, page_header, pager, pressed_binding, section_title};
pub(crate) use graph_view::{GraphViewState, chip_keys, graph_state_with_positions};
pub(crate) use pro::ProUi;
pub(crate) use supplement::SupplementUi;
pub(crate) use workbench::WorkbenchUi;
pub(crate) use writing::WritingUi;

#[allow(unused_imports)]
pub(crate) use crate::ai::{self, OllamaStatus};
#[allow(unused_imports)]
pub(crate) use crate::store::{
    Character, CheckIssue, Citation, ExportOptions, ExportTemplate, LayoutConfig, Project,
    ProjectInfo, SearchHit, SearchScope,
    Term, TermIssue, TimelineEvent, WorldEntry, count_words, data_root, effective_keybindings,
    ensure_sample_project, format_time, keybinding_conflicts, list_projects, normalize_binding,
    parse_tab_key, replace_paragraph, tab_key,
};
#[allow(unused_imports)]
pub(crate) use crate::theme::{ThemeKind, Tokens, font, layout, radius, space, text_size};
#[allow(unused_imports)]
pub(crate) use crate::tools;
#[allow(unused_imports)]
pub(crate) use crate::{doctor, store};
#[allow(unused_imports)]
pub(crate) use gpui::prelude::*;
#[allow(unused_imports)]
pub(crate) use gpui::*;
#[allow(unused_imports)]
pub(crate) use gpui_component::input::{Input, InputEvent, InputState, TextDecoration, Textarea, TextareaState};
#[allow(unused_imports)]
pub(crate) use gpui_component::theme::{Theme, ThemeMode};
#[allow(unused_imports)]
pub(crate) use gpui_component::tooltip::Tooltip;
#[allow(unused_imports)]
pub(crate) use std::collections::HashMap;
#[allow(unused_imports)]
pub(crate) use std::path::PathBuf;
#[allow(unused_imports)]
pub(crate) use std::sync::atomic::{AtomicBool, Ordering};
#[allow(unused_imports)]
pub(crate) use std::sync::Arc;
