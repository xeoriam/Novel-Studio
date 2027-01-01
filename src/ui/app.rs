//! App shell: navigation types, the `NovelStudio` state struct,
//! construction, core actions (tabs, opening entities, autosave,
//! project switching, layout) and the root `Render` impl.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Module {
    Dashboard,
    Manuscript,
    Characters,
    World,
    Plot,
    Timeline,
    Knowledge,
    Ai,
    Workbench,
    Professional,
    Settings,
}

impl Module {
    /// Activity-bar navigation order (Settings sits at the bottom,
    /// outside this list). Single source of truth for shell + tests.
    pub(crate) const NAV: [Module; 10] = [
        Module::Dashboard,
        Module::Manuscript,
        Module::Characters,
        Module::World,
        Module::Plot,
        Module::Timeline,
        Module::Knowledge,
        Module::Ai,
        Module::Workbench,
        Module::Professional,
    ];
    /// Every module, NAV order + Settings (used by smoke tests).
    #[allow(dead_code)]
    pub(crate) const ALL: [Module; 11] = [
        Module::Dashboard,
        Module::Manuscript,
        Module::Characters,
        Module::World,
        Module::Plot,
        Module::Timeline,
        Module::Knowledge,
        Module::Ai,
        Module::Workbench,
        Module::Professional,
        Module::Settings,
    ];
    /// Ctrl+1..9 module switching (Ctrl+, reaches Settings via the
    /// configurable keybindings, not this map). Unknown keys: None,
    /// i.e. the current module stays put.
    pub(crate) fn from_shortcut_key(key: &str) -> Option<Module> {
        match key {
            "1" => Some(Module::Dashboard),
            "2" => Some(Module::Manuscript),
            "3" => Some(Module::Characters),
            "4" => Some(Module::World),
            "5" => Some(Module::Plot),
            "6" => Some(Module::Timeline),
            "7" => Some(Module::Knowledge),
            "8" => Some(Module::Ai),
            "9" => Some(Module::Workbench),
            "0" => Some(Module::Professional),
            _ => None,
        }
    }
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Module::Dashboard => "Dashboard",
            Module::Manuscript => "Manuscript",
            Module::Characters => "Characters",
            Module::World => "World",
            Module::Plot => "Plot",
            Module::Timeline => "Timeline",
            Module::Knowledge => "Knowledge",
            Module::Ai => "AI Assistant",
            Module::Workbench => "Workbench",
            Module::Professional => "Professional",
            Module::Settings => "Settings",
        }
    }
    /// Lucide official SVG icons (ISC, assets/icons/LICENSE-lucide.txt),
    /// embedded in the binary and rendered via GPUI's SVG element.
    /// Short activity-bar label (v1.3.0: no 4-char truncation).
    pub(crate) fn short_label(&self) -> &'static str {
        match self {
            Module::Dashboard => "书桌",
            Module::Manuscript => "手稿",
            Module::Characters => "人物",
            Module::World => "世界",
            Module::Plot => "情节",
            Module::Timeline => "时间",
            Module::Knowledge => "知识",
            Module::Ai => "AI",
            Module::Workbench => "编辑",
            Module::Professional => "专业",
            Module::Settings => "设置",
        }
    }
    pub(crate) fn icon(&self) -> &'static [u8] {
        match self {
            Module::Dashboard => include_bytes!("../../assets/icons/layout-dashboard.svg"),
            Module::Manuscript => include_bytes!("../../assets/icons/pen-line.svg"),
            Module::Characters => include_bytes!("../../assets/icons/users.svg"),
            Module::World => include_bytes!("../../assets/icons/globe.svg"),
            Module::Plot => include_bytes!("../../assets/icons/square-kanban.svg"),
            Module::Timeline => include_bytes!("../../assets/icons/git-branch.svg"),
            Module::Knowledge => include_bytes!("../../assets/icons/book-open.svg"),
            Module::Ai => include_bytes!("../../assets/icons/sparkles.svg"),
            Module::Workbench => include_bytes!("../../assets/icons/message-square-text.svg"),
            Module::Professional => include_bytes!("../../assets/icons/languages.svg"),
            Module::Settings => include_bytes!("../../assets/icons/settings.svg"),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) enum TabKind {
    Scene {
        chapter_id: String,
        scene_id: String,
    },
    Character {
        id: String,
    },
    World {
        id: String,
    },
}

#[derive(Clone)]
pub(crate) struct Tab {
    pub(crate) kind: TabKind,
    pub(crate) title: String,
    pub(crate) pinned: bool,
}

impl TabKind {
    pub(crate) fn key(&self) -> String {
        match self {
            TabKind::Scene { chapter_id, scene_id } => tab_key("scene", chapter_id, scene_id),
            TabKind::Character { id } => tab_key("character", "", id),
            TabKind::World { id } => tab_key("world", "", id),
        }
    }
}


#[derive(Clone, Copy, PartialEq)]
pub(crate) enum DragKind {
    Explorer,
    Inspector,
}

/// Drag payloads for GPUI native drag-and-drop (v0.5.0). Each renders
/// as the floating preview that follows the cursor.
#[derive(Clone)]
pub(crate) struct SceneDrag { pub(crate) scene_id: String, pub(crate) title: String }
impl Render for SceneDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px(px(10.0)).py(px(6.0)).rounded(px(radius::MD))
            .bg(rgb(0x272b35)).text_color(rgb(0xe5e7eb)).when(crate::theme::surface(crate::v3::SurfaceKind::Drag).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_lg())
            .text_size(px(crate::theme::scaled_text(text_size::SM)))
            .child(format!("⠿ {}", self.title))
    }
}
/// Binder drag payload (v0.8.0 R-01).
#[derive(Clone)]
pub(crate) struct BinderDrag {
    pub(crate) kind: String,
    pub(crate) id: String,
    pub(crate) group: String,
    pub(crate) title: String,
}
impl Render for BinderDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px(px(10.0)).py(px(6.0)).rounded(px(radius::MD))
            .bg(rgb(0x272b35)).text_color(rgb(0xe5e7eb)).when(crate::theme::surface(crate::v3::SurfaceKind::Drag).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_lg())
            .text_size(px(crate::theme::scaled_text(text_size::SM)))
            .child(format!("⠿ {}", self.title))
    }
}
#[derive(Clone)]
pub(crate) struct TabDrag { pub(crate) index: usize, pub(crate) title: String }
impl Render for TabDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px(px(10.0)).py(px(4.0)).rounded(px(radius::MD))
            .bg(rgb(0x272b35)).text_color(rgb(0xe5e7eb)).when(crate::theme::surface(crate::v3::SurfaceKind::Drag).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_lg())
            .text_size(px(crate::theme::scaled_text(text_size::SM)))
            .child(self.title.clone())
    }
}
#[derive(Clone)]
pub(crate) struct EventDrag { pub(crate) event_id: String, pub(crate) title: String }
impl Render for EventDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px(px(10.0)).py(px(4.0)).rounded(px(radius::LG))
            .bg(rgb(0x9288e8)).text_color(rgb(0x17191f)).when(crate::theme::surface(crate::v3::SurfaceKind::Drag).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_lg())
            .text_size(px(crate::theme::scaled_text(text_size::SM)))
            .child(self.title.clone())
    }
}

/// Pending selection-rewrite Diff Review (v0.7.0): captured selection
/// + model suggestion/reason + its ai_history row id.
#[derive(Clone)]
pub(crate) struct SelSuggestion {
    pub(crate) sel: ai::Selection,
    pub(crate) instruction: String,
    pub(crate) suggestion: String,
    pub(crate) reason: String,
    pub(crate) history_id: Option<String>,
}

pub(crate) struct NovelStudio {
    pub(crate) root: PathBuf,
    pub(crate) projects: Vec<ProjectInfo>,
    pub(crate) project: Option<Project>,
    pub(crate) module: Module,
    pub(crate) show_explorer: bool,
    pub(crate) show_inspector: bool,
    pub(crate) explorer_w: f32,
    pub(crate) inspector_w: f32,
    pub(crate) dragging: Option<DragKind>,
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active_tab: Option<usize>,
    pub(crate) sel_chapter: Option<String>,
    pub(crate) sel_scene: Option<String>,
    pub(crate) sel_character: Option<String>,
    pub(crate) sel_world: Option<String>,
    pub(crate) sel_event: Option<String>,
    pub(crate) sel_term: Option<String>,
    pub(crate) term_issues: Vec<TermIssue>,
    pub(crate) term_checked: bool,
    pub(crate) bilingual: bool,
    pub(crate) save_status: String,
    pub(crate) status_msg: String,
    pub(crate) search_results: Vec<SearchHit>,
    pub(crate) ollama: OllamaStatus,
    pub(crate) ai_busy: bool,
    pub(crate) ai_suggestion: Option<(String, String)>, // (original, suggestion) for Diff Review
    pub(crate) confirm_delete: Option<String>,          // pending delete target description+id
    pub(crate) confirm_restore: Option<String>,         // pending scene-version restore id
    pub(crate) palette_open: bool,
    pub(crate) help_open: bool,
    pub(crate) lock_prompt: Option<(PathBuf, String)>, // (dir, holder description)
    pub(crate) takeover_armed: bool,
    pub(crate) focus_mode: bool,
    pub(crate) preset: String,
    pub(crate) show_versions: bool,
    pub(crate) rel_target: Option<String>,
    pub(crate) citations: Vec<Citation>,
    pub(crate) ai_answer: Option<String>,
    pub(crate) ai_summary: Option<String>,
    // v0.4.0
    pub(crate) plot_outline: bool,
    pub(crate) ctx_scene: bool,
    pub(crate) ctx_character: bool,
    pub(crate) ctx_world: bool,
    pub(crate) ctx_project: bool,
    pub(crate) check_issues: Vec<CheckIssue>,
    pub(crate) check_title: String,
    pub(crate) check_ran: bool,
    pub(crate) ai_check: Option<String>,
    pub(crate) pinned_keys: Vec<String>,
    pub(crate) recent: Vec<(String, String)>, // (tab key, title), most recent first
    // v0.5.0
    pub(crate) plot_deps: bool,
    pub(crate) dep_from: Option<String>,
    pub(crate) dep_to: Option<String>,
    pub(crate) drag_hover_scene: Option<String>,
    pub(crate) timeline_graph: bool,
    pub(crate) tl_drag_frac: Option<f32>,
    pub(crate) world_graph: bool,
    // v0.7.0 category 5: graph interaction / paging / check rules
    pub(crate) char_gv: GraphViewState,
    pub(crate) plot_gv: GraphViewState,
    pub(crate) world_gv: GraphViewState,
    pub(crate) tl_gv: GraphViewState,
    pub(crate) graph_cache: std::cell::RefCell<
        HashMap<String, (String, Vec<(f32, f32)>, (f32, f32),
                         crate::graph::Viewport)>>,
    pub(crate) list_pages: HashMap<String, usize>,
    pub(crate) check_cfg: crate::checks::CheckRuleConfig,
    pub(crate) wlink_from: Option<String>,
    pub(crate) wlink_to: Option<String>,
    pub(crate) split_mode: bool,
    pub(crate) split_scene: Option<(String, String, String)>, // chapter, scene, title
    pub(crate) show_para: bool,
    pub(crate) para_suggestion: Option<(usize, String, String)>, // idx, original en, suggestion
    pub(crate) show_annotations: bool,
    pub(crate) rag_semantic: bool,
    pub(crate) embed_busy: bool,
    pub(crate) rag_status: String,
    pub(crate) ollama_addr: String,
    pub(crate) embed_model: String,
    pub(crate) git_log: Vec<tools::GitCommit>,
    pub(crate) git_files: Vec<String>,
    pub(crate) git_file_view: Option<(String, String)>, // path, content
    pub(crate) confirm_git_restore: Option<String>,
    pub(crate) restic_snapshots: Vec<String>,
    pub(crate) restic_repo: String,
    pub(crate) restic_pwfile: String,
    pub(crate) tool_status: String,
    pub(crate) git_tool: tools::ToolStatus,
    pub(crate) restic_tool: tools::ToolStatus,
    pub(crate) keybindings: HashMap<String, String>,
    pub(crate) kb_command: String,
    pub(crate) tab_order: Vec<String>,
    // v0.6.0 data safety
    pub(crate) pending_saves: Vec<(String, String, String)>, // (scene, lang, text) debounced
    pub(crate) save_gen: u64,
    pub(crate) last_deleted: Option<(String, String)>, // (trash id, title) for undo
    pub(crate) diff_version: Option<String>,
    pub(crate) prune_armed: bool,
    pub(crate) editing_version: Option<String>,
    pub(crate) version_note_input: Entity<InputState>,
    pub(crate) backup_path: Entity<InputState>,
    // v0.7.0 export panel: template + toggles + confirm-before-export
    pub(crate) export_template: String,
    pub(crate) export_cover: bool,
    pub(crate) export_toc: bool,
    pub(crate) export_header_footer: bool,
    pub(crate) export_chapter_break: bool,
    pub(crate) export_pending: Option<String>, // format awaiting confirmation
    pub(crate) export_preview: Option<store::ExportPreview>,
    // v0.9.0 Compile (R-19/R-20/R-21)
    pub(crate) compile_preset_name: String,
    pub(crate) compile_bilingual: String,
    pub(crate) compile_anonymous: bool,
    pub(crate) compile_odd_even: bool,
    pub(crate) compile_scene_titles: bool,
    pub(crate) compile_footnote_mode: String,
    pub(crate) compile_revision_mode: String,
    pub(crate) compile_ai_mode: String,
    pub(crate) compile_html_split: bool,
    pub(crate) export_image_mode: String, // embed/compress/omit (v2)
    pub(crate) export_author: Entity<InputState>,
    pub(crate) export_preset_name: Entity<InputState>,
    pub(crate) export_filter_status: Entity<InputState>,
    pub(crate) export_filter_label: Entity<InputState>,
    pub(crate) import_preview_msg: String,
    // v0.7.0 AI/RAG polish
    pub(crate) chat_model: String, // selected writing model, "" = first
    pub(crate) ai_stream: bool,
    pub(crate) ai_timeout_secs: u64,
    pub(crate) embed_timeout_secs: u64,
    pub(crate) ai_context_limit: usize,
    pub(crate) ai_cancel: Arc<AtomicBool>,
    pub(crate) embed_cancel: Arc<AtomicBool>,
    pub(crate) ai_stream_text: String, // live streamed output
    pub(crate) embed_progress: Option<(usize, usize, String)>, // done,total,current chunk
    pub(crate) embed_failed_keys: Vec<String>, // doc_keys for batch retry
    pub(crate) show_sel_rewrite: bool,
    pub(crate) sel_suggestion: Option<SelSuggestion>,
    pub(crate) ai_suggestion_history: Option<String>,
    pub(crate) para_history_id: Option<String>,
    pub(crate) ai_history_cache: Vec<store::AiHistoryEntry>,
    pub(crate) history_expanded: Option<String>,
    pub(crate) history_compare: Vec<String>, // up to 2 entry ids
    pub(crate) recall_lexical: Option<ai::RecallReport>,
    pub(crate) recall_semantic: Option<ai::RecallReport>,
    pub(crate) recall_semantic_note: String,
    pub(crate) lexical_note: String, // synonym expansion note for last query
    pub(crate) prompt_expanded: Option<String>,
    // v0.8.0 structure skeleton (Binder/Collections/metadata/Outliner)
    pub(crate) explorer_binder: bool,
    pub(crate) binder_selected: Vec<String>,
    pub(crate) binder_anchor: Option<String>,
    pub(crate) binder_visible: std::cell::RefCell<Vec<String>>,
    pub(crate) binder_sel_folder: Option<String>,
    pub(crate) binder_batch_folder: String,
    pub(crate) collection_sel: Option<String>,
    pub(crate) smart_draft: Vec<store::SmartCondition>,
    pub(crate) smart_field_idx: usize,
    pub(crate) smart_op_idx: usize,
    pub(crate) export_collection_id: String,
    pub(crate) export_collection_order: bool,
    pub(crate) plot_outliner: bool,
    pub(crate) outliner_selected: Vec<String>,
    pub(crate) outliner_anchor: Option<String>,
    pub(crate) outliner_visible: std::cell::RefCell<Vec<String>>,
    pub(crate) outliner_editing: Option<String>,
    pub(crate) custom_field_sel: Option<String>,
    pub(crate) outliner_cfg_session: Option<store::OutlinerConfig>,
    pub(crate) custom_field_type_idx: usize,
    pub(crate) writing: WritingUi,
    pub(crate) wb: WorkbenchUi,
    pub(crate) pro: ProUi,
    pub(crate) a11y: crate::a11y::A11ySettings,
    // v1.1.0 Nocturne Desk runtime state (config in layout.json)
    pub(crate) nocturne: crate::nocturne::NocturneConfig,
    pub(crate) carriage: crate::nocturne::Carriage,
    pub(crate) frame_stats: crate::nocturne::FrameStats,
    pub(crate) latency_stats: crate::nocturne::LatencyStats,
    pub(crate) last_key_ms: u64,
    pub(crate) last_body_len: usize,
    pub(crate) press_open: bool,
    pub(crate) studio_advanced: bool,
    /// v1.3.0 fold overrides (layout.json `section_expanded`).
    pub(crate) section_expanded: HashMap<String, bool>,
    /// v2.0.0 converged appearance / density / view memory /
    /// progressive hints / toasts / background job.
    pub(crate) appearance: crate::v2::Appearance,
    pub(crate) density: crate::v2::Density,
    /// v3.0.0 texture strength (layout.json `texture`).
    pub(crate) texture: crate::v3::TextureLevel,
    /// v3.1.0 context menu / in-scene find / text drag /
    /// typing assists (layout.json `auto_pair`/`smart_punct`).
    pub(crate) context_menu: Option<ContextMenuState>,
    pub(crate) find_open: bool,
    pub(crate) find_lang: String,
    pub(crate) find_current: Option<usize>,
    pub(crate) find_input: Entity<InputState>,
    pub(crate) text_drag: Option<TextDragState>,
    /// v4.0.0 editor-kernel decoration signatures (guard
    /// against observe->set_decorations notify loops) and the
    /// fresh-ink decoration (lang, range, set-at).
    pub(crate) deco_sig_zh: u64,
    pub(crate) deco_sig_en: u64,
    pub(crate) ink: Option<(String, std::ops::Range<usize>, std::time::Instant)>,
    pub(crate) auto_pair: bool,
    pub(crate) smart_punct: bool,
    /// v4.2.0 MCP local connection (layout.json, default off)
    /// + delivery-record inputs + background compile result.
    pub(crate) mcp_enabled: bool,
    pub(crate) mcp_level: crate::mcp::McpLevel,
    pub(crate) delivery_to: Entity<InputState>,
    pub(crate) delivery_note: Entity<InputState>,
    /// v4.3.0 guide wizard state (kind + answer input).
    pub(crate) guide_kind: String,
    pub(crate) guide_answer: Entity<InputState>,
    pub(crate) guide_loaded_step: Option<(String, usize)>,
    pub(crate) compile_rx: Option<std::sync::mpsc::Receiver<
        Result<crate::export::CompileOutcome, String>>>,
    pub(crate) compile_preset_name_bg: String,
    pub(crate) compile_revision_mode_bg: String,
    /// v3.2.0 scene-embedded AI panel state (Manuscript).
    pub(crate) scene_ai: Option<SceneAiState>,
    /// v3.3.0 structure-scene AI panel state (each page's own AI).
    pub(crate) struct_ai: Option<StructAiState>,
    pub(crate) view_memory: crate::v2::ViewMemory,
    pub(crate) dismissed_hints: std::collections::HashSet<String>,
    pub(crate) exported_once: bool,
    pub(crate) restructured_once: bool,
    pub(crate) toasts: crate::v2::ToastQueue,
    pub(crate) job: Option<crate::v2::JobState>,
    pub(crate) job_rx: Option<std::sync::mpsc::Receiver<crate::v2::JobState>>,
    pub(crate) job_cancel: Option<crate::export::CancelToken>,
    pub(crate) check_rx: Option<std::sync::mpsc::Receiver<
        (Vec<crate::checks::WorkIssue>, u128, bool)>>,
    /// v2.1.0 automatic update reminder state (layout.json).
    pub(crate) update_auto_check: bool,
    pub(crate) update_url: String,
    pub(crate) update_dismissed_version: String,
    pub(crate) update_rx: Option<std::sync::mpsc::Receiver<
        Result<store::UpdateCheck, String>>>,
    /// True when the in-flight check was user-triggered
    /// (failures surface); automatic checks stay silent.
    pub(crate) update_manual: bool,
    /// Newer version found this session (toast + status bar).
    pub(crate) update_available: Option<store::UpdateCheck>,
    pub(crate) freeform_drag: Option<crate::v2::CardDrag>,
    pub(crate) graph_last_click: Option<(String, i64, f32, f32)>,
    pub(crate) last_frame: Option<std::time::Instant>,
    pub(crate) studio_msg: String,
    pub(crate) sup: SupplementUi,
    pub(crate) focus: FocusHandle,
    // inputs
    pub(crate) search_input: Entity<InputState>,
    pub(crate) create_input: Entity<InputState>,
    pub(crate) editor_title: Entity<InputState>,
    pub(crate) body_zh: Entity<TextareaState>,
    pub(crate) body_en: Entity<TextareaState>,
    pub(crate) scene_pov: Entity<InputState>,
    pub(crate) scene_location: Entity<InputState>,
    pub(crate) scene_conflict: Entity<InputState>,
    pub(crate) char_name: Entity<InputState>,
    pub(crate) char_aliases: Entity<InputState>,
    pub(crate) char_age: Entity<InputState>,
    pub(crate) char_identity: Entity<InputState>,
    pub(crate) char_goal: Entity<InputState>,
    pub(crate) char_status: Entity<InputState>,
    pub(crate) char_personality: Entity<TextareaState>,
    pub(crate) char_background: Entity<TextareaState>,
    pub(crate) char_relationships: Entity<TextareaState>,
    pub(crate) char_arc: Entity<TextareaState>,
    pub(crate) world_category: Entity<InputState>,
    pub(crate) world_title: Entity<InputState>,
    pub(crate) world_tags: Entity<InputState>,
    pub(crate) world_body: Entity<TextareaState>,
    pub(crate) evt_title: Entity<InputState>,
    pub(crate) evt_story_time: Entity<InputState>,
    pub(crate) evt_sort: Entity<InputState>,
    pub(crate) evt_duration: Entity<InputState>,
    pub(crate) evt_characters: Entity<InputState>,
    pub(crate) evt_location: Entity<InputState>,
    pub(crate) evt_desc: Entity<TextareaState>,
    pub(crate) proj_name: Entity<InputState>,
    pub(crate) proj_desc: Entity<InputState>,
    pub(crate) proj_target: Entity<InputState>,
    pub(crate) import_path: Entity<InputState>,
    pub(crate) ai_instruction: Entity<InputState>,
    pub(crate) palette_input: Entity<InputState>,
    pub(crate) chapter_title: Entity<InputState>,
    pub(crate) meta_name: Entity<InputState>,
    pub(crate) meta_desc: Entity<InputState>,
    pub(crate) meta_target: Entity<InputState>,
    pub(crate) term_zh: Entity<InputState>,
    pub(crate) term_en: Entity<InputState>,
    pub(crate) term_category: Entity<InputState>,
    pub(crate) term_note: Entity<InputState>,
    pub(crate) rel_kind: Entity<InputState>,
    pub(crate) rel_desc: Entity<InputState>,
    pub(crate) ai_query: Entity<InputState>,
    pub(crate) dep_kind: Entity<InputState>,
    pub(crate) dep_desc: Entity<InputState>,
    pub(crate) wlink_kind: Entity<InputState>,
    pub(crate) wlink_desc: Entity<InputState>,
    pub(crate) body_split: Entity<TextareaState>,
    pub(crate) ann_note: Entity<InputState>,
    pub(crate) ollama_addr_input: Entity<InputState>,
    pub(crate) embed_model_input: Entity<InputState>,
    pub(crate) git_message: Entity<InputState>,
    pub(crate) restic_repo_input: Entity<InputState>,
    pub(crate) restic_pwfile_input: Entity<InputState>,
    pub(crate) kb_value: Entity<InputState>,
    pub(crate) sel_instruction: Entity<InputState>,
    pub(crate) ai_timeout_input: Entity<InputState>,
    pub(crate) embed_timeout_input: Entity<InputState>,
    pub(crate) context_limit_input: Entity<InputState>,
    pub(crate) char_graph_search: Entity<InputState>,
    pub(crate) plot_graph_search: Entity<InputState>,
    pub(crate) world_graph_search: Entity<InputState>,
    pub(crate) tl_search: Entity<InputState>,
    pub(crate) check_feedback_note: Entity<InputState>,
    pub(crate) cfg_ratio_min: Entity<InputState>,
    pub(crate) cfg_ratio_max: Entity<InputState>,
    pub(crate) cfg_ratio_min_words: Entity<InputState>,
    pub(crate) cfg_para_diff: Entity<InputState>,
    pub(crate) cfg_age_tol: Entity<InputState>,
    pub(crate) cfg_tl_tol: Entity<InputState>,
    pub(crate) binder_folder_name: Entity<InputState>,
    pub(crate) collection_name: Entity<InputState>,
    pub(crate) smart_value: Entity<InputState>,
    pub(crate) batch_status: Entity<InputState>,
    pub(crate) batch_label: Entity<InputState>,
    pub(crate) batch_pov: Entity<InputState>,
    pub(crate) meta_synopsis: Entity<InputState>,
    pub(crate) meta_status: Entity<InputState>,
    pub(crate) meta_label: Entity<InputState>,
    pub(crate) meta_label_color: Entity<InputState>,
    pub(crate) meta_target_words: Entity<InputState>,
    pub(crate) meta_completion: Entity<InputState>,
    pub(crate) meta_notes: Entity<InputState>,
    pub(crate) meta_characters: Entity<InputState>,
    pub(crate) new_status: Entity<InputState>,
    pub(crate) custom_field_name: Entity<InputState>,
    pub(crate) custom_field_options: Entity<InputState>,
    pub(crate) custom_field_value: Entity<InputState>,
    pub(crate) outliner_title: Entity<InputState>,
    pub(crate) outliner_status: Entity<InputState>,
    pub(crate) outliner_pov: Entity<InputState>,
    pub(crate) outliner_label: Entity<InputState>,
    pub(crate) outliner_target: Entity<InputState>,
    pub(crate) outliner_filter: Entity<InputState>,
    pub(crate) _subs: Vec<Subscription>,
}

pub(crate) fn make_input(
    window: &mut Window,
    cx: &mut Context<NovelStudio>,
    placeholder: &str,
) -> Entity<InputState> {
    let ph = placeholder.to_string();
    cx.new(|cx| InputState::new(window, cx).placeholder(ph))
}

pub(crate) fn make_textarea(
    window: &mut Window,
    cx: &mut Context<NovelStudio>,
    placeholder: &str,
) -> Entity<TextareaState> {
    let ph = placeholder.to_string();
    cx.new(|cx| TextareaState::new(window, cx).placeholder(ph))
}

impl NovelStudio {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = data_root();
        let layout_cfg = LayoutConfig::load(&root);
        let _ = std::fs::create_dir_all(root.join("Projects"));
        let _ = ensure_sample_project(&root);
        let projects = list_projects(&root);
        // v0.7.1 project lock: if another instance holds the first
        // project, open read-only and prompt (never silently fail).
        let mut initial_lock_prompt: Option<(PathBuf, String)> = None;
        let project = projects.first().and_then(|info| match Project::open(&info.dir) {
            Ok(p) => Some(p),
            Err(e) => {
                if e.downcast_ref::<store::ProjectLockedError>().is_some() {
                    initial_lock_prompt = Some((info.dir.clone(), format!("{e}")));
                    Project::open_read_only(&info.dir).ok()
                } else {
                    None
                }
            }
        });

        let search_input = make_input(window, cx, "全文搜索（正文/人物/世界观）…");
        let create_input = make_input(window, cx, "新建名称…");
        let editor_title = make_input(window, cx, "场景标题");
        let body_zh = make_textarea(window, cx, "在这里写正文…（自动保存到本地 Markdown）");
        let body_en = make_textarea(window, cx, "English version…");
        let scene_pov = make_input(window, cx, "POV 人物");
        let scene_location = make_input(window, cx, "场景地点");
        let scene_conflict = make_input(window, cx, "核心冲突");
        let char_name = make_input(window, cx, "姓名");
        let char_aliases = make_input(window, cx, "别名");
        let char_age = make_input(window, cx, "年龄");
        let char_identity = make_input(window, cx, "身份 / 角色定位");
        let char_goal = make_input(window, cx, "目标与动机");
        let char_status = make_input(window, cx, "当前状态");
        let char_personality = make_textarea(window, cx, "性格…");
        let char_background = make_textarea(window, cx, "背景…");
        let char_relationships = make_textarea(window, cx, "人际关系…");
        let char_arc = make_textarea(window, cx, "人物弧线 / 外貌 / 优缺点…");
        let world_category = make_input(window, cx, "分类，如 Geography 地理");
        let world_title = make_input(window, cx, "条目标题");
        let world_tags = make_input(window, cx, "标签（逗号分隔）");
        let world_body = make_textarea(window, cx, "设定正文…");
        let evt_title = make_input(window, cx, "事件标题");
        let evt_story_time = make_input(window, cx, "Story Time，如 三年前·冬至夜");
        let evt_sort = make_input(window, cx, "故事时间排序值（数字）");
        let evt_duration = make_input(window, cx, "持续时间");
        let evt_characters = make_input(window, cx, "关联人物");
        let evt_location = make_input(window, cx, "发生地点");
        let evt_desc = make_textarea(window, cx, "事件描述…");
        let proj_name = make_input(window, cx, "新项目名称");
        let proj_desc = make_input(window, cx, "项目简介");
        let proj_target = make_input(window, cx, "目标字数，如 120000");
        let import_path = make_input(window, cx, "导入文件路径（.docx/.odt/.epub/.html/.fountain/.rtf/.md）");
        let export_author = make_input(window, cx, "作者（匿名投稿时不写出）");
        let export_preset_name = make_input(window, cx, "预设名，如 某出版社 A5 投稿模板");
        let export_filter_status = make_input(window, cx, "状态过滤，如 Final（逗号分隔，空=全部）");
        let export_filter_label = make_input(window, cx, "标签过滤，如 送审（逗号分隔，空=全部）");
        let ai_instruction = make_input(window, cx, "AI 修改要求，如：润色语言，保留原意");
        let palette_input = make_input(window, cx, "搜索命令 / 章节 / 人物 / 设定…");
        let find_input = make_input(window, cx, "在当前场景查找…（Enter 下一个）");
        let delivery_to = make_input(window, cx, "交付对象，如 编辑部 / 某出版社");
        let delivery_note = make_input(window, cx, "交付备注（可选）");
        let guide_answer = make_input(window, cx, "向导作答（可跳题，草稿自动保存）");
        let chapter_title = make_input(window, cx, "章节标题");
        let meta_name = make_input(window, cx, "项目名称");
        let meta_desc = make_input(window, cx, "项目简介");
        let meta_target = make_input(window, cx, "目标字数");
        let term_zh = make_input(window, cx, "中文术语，如 雾港");
        let term_en = make_input(window, cx, "英文译名，如 Fog Harbor");
        let term_category = make_input(window, cx, "分类，如 人名 / 地名 / 专名");
        let term_note = make_input(window, cx, "备注（可选）");
        let rel_kind = make_input(window, cx, "关系类型，如 亦师亦友 / 父女 / 对手");
        let rel_desc = make_input(window, cx, "关系说明（可选）");
        let ai_query = make_input(window, cx, "设定查询，如：雾中人说的话可信吗？");
        let dep_kind = make_input(window, cx, "依赖类型，如 前置 / 伏笔 / 回收");
        let dep_desc = make_input(window, cx, "依赖说明（可选）");
        let wlink_kind = make_input(window, cx, "关联类型，如 栖居于 / 隶属 / 对立");
        let wlink_desc = make_input(window, cx, "关联说明（可选）");
        let body_split = make_textarea(window, cx, "分屏场景正文…（自动保存）");
        let ann_note = make_input(window, cx, "批注内容，如：意象与第一章呼应");
        let ollama_addr_input = make_input(window, cx, "Ollama 地址，如 127.0.0.1:11434");
        let embed_model_input = make_input(window, cx, "Embedding 模型，如 bge-m3");
        let git_message = make_input(window, cx, "提交说明，如：完成第三章初稿");
        let restic_repo_input = make_input(window, cx, "Restic 仓库路径，如 /mnt/backup/novel-restic");
        let restic_pwfile_input = make_input(window, cx, "密码文件路径（留空则用环境变量 RESTIC_PASSWORD）");
        let kb_value = make_input(window, cx, "新快捷键，如 ctrl+shift+p");
        let backup_path = make_input(window, cx, "备份包路径，如 /home/you/雾港来信-backup-….zip");
        let version_note_input = make_input(window, cx, "快照备注，如 第二稿定稿前");
        let sel_instruction = make_input(window, cx, "选区改写要求，如：更凝练，保留意象");
        let ai_timeout_input = make_input(window, cx, "生成超时（秒）");
        let embed_timeout_input = make_input(window, cx, "单块 embedding 超时（秒）");
        let context_limit_input = make_input(window, cx, "上下文上限（tokens，估算对照）");
        let char_graph_search = make_input(window, cx, "搜索人物节点…");
        let plot_graph_search = make_input(window, cx, "搜索场景节点…");
        let world_graph_search = make_input(window, cx, "搜索设定节点…");
        let tl_search = make_input(window, cx, "搜索泳道/事件…");
        let check_feedback_note = make_input(window, cx, "忽略备注（可选，点忽略时一并保存）");
        let cfg_ratio_min = make_input(window, cx, "0.3");
        let cfg_ratio_max = make_input(window, cx, "2.5");
        let cfg_ratio_min_words = make_input(window, cx, "20");
        let cfg_para_diff = make_input(window, cx, "2");
        let cfg_age_tol = make_input(window, cx, "0");
        let cfg_tl_tol = make_input(window, cx, "0");
        let binder_folder_name = make_input(window, cx, "文件夹名（新建/重命名）");
        let collection_name = make_input(window, cx, "集合名（新建/重命名）");
        let smart_value = make_input(window, cx, "条件值，如 林晚舟 / 1500 / 7");
        let batch_status = make_input(window, cx, "批量状态（留空不改）");
        let batch_label = make_input(window, cx, "批量标签（留空不改）");
        let batch_pov = make_input(window, cx, "批量 POV（留空不改）");
        let meta_synopsis = make_input(window, cx, "摘要 Synopsis");
        let meta_status = make_input(window, cx, "状态（可自定义）");
        let meta_label = make_input(window, cx, "标签 Label");
        let meta_label_color = make_input(window, cx, "标签色 #RRGGBB");
        let meta_target_words = make_input(window, cx, "目标字数");
        let meta_completion = make_input(window, cx, "完成度%（留空按字数算）");
        let meta_notes = make_input(window, cx, "备注 Notes");
        let meta_characters = make_input(window, cx, "出场人物（逗号分隔）");
        let new_status = make_input(window, cx, "新状态名");
        let custom_field_name = make_input(window, cx, "自定义字段名");
        let custom_field_options = make_input(window, cx, "下拉/多选选项（逗号分隔）");
        let custom_field_value = make_input(window, cx, "自定义字段值");
        let outliner_title = make_input(window, cx, "标题");
        let outliner_status = make_input(window, cx, "状态");
        let outliner_pov = make_input(window, cx, "POV");
        let outliner_label = make_input(window, cx, "标签");
        let outliner_target = make_input(window, cx, "目标字数");
        let outliner_filter = make_input(window, cx, "筛选标题/人物/地点…");

        let mut subs = Vec::new();
        // Autosave: scene body (zh / en)
        subs.push(
            cx.subscribe(&body_zh, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    // v4.0.0 fresh-ink decoration (never while
                    // IME composing; decoration only).
                    {
                        let st = state.read(cx);
                        if !st.is_composing() {
                            let caret = st.selected_range().start;
                            let text = st.value().to_string();
                            if let Some(r) = crate::editor_kernel::ink_range(&text, caret) {
                                this.ink = Some(("zh".into(), r, std::time::Instant::now()));
                                this.deco_sig_zh = 0;
                                // Expire the ink decoration.
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor()
                                        .timer(std::time::Duration::from_millis(600))
                                        .await;
                                    let _ = this.update(cx, |this, cx| {
                                        if this.ink.as_ref().is_some_and(|(_, _, at)|
                                            at.elapsed() >= std::time::Duration::from_millis(550))
                                        {
                                            this.ink = None;
                                            this.deco_sig_zh = 0;
                                            this.sync_decorations("zh", cx);
                                        }
                                    });
                                }).detach();
                            }
                        }
                    }
                    if let Some(scene_id) = this.sel_scene.clone() {
                        let text = state.read(cx).value().to_string();
                        this.desk_feedback(&text);
                        this.queue_save(scene_id, "zh", text, cx);
                    }
                }
            }),
        );
        subs.push(
            cx.subscribe(&body_en, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(scene_id) = this.sel_scene.clone() {
                        let text = state.read(cx).value().to_string();
                        this.queue_save(scene_id, "en", text, cx);
                    }
                }
            }),
        );
        subs.push(
            cx.subscribe(&body_split, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && !this.writing.split_locked {
                    // Only scene targets autosave; character/world/
                    // notes panes are read-only reference (R-13).
                    if let Some(store::SplitTarget::Scene { scene_id, lang, .. }) =
                        this.writing.split_target.clone() {
                        let text = state.read(cx).value().to_string();
                        this.queue_save(scene_id, &lang, text, cx);
                    } else if this.writing.split_target.is_none() {
                        if let Some((_, scene_id, _)) = this.split_scene.clone() {
                            let text = state.read(cx).value().to_string();
                            this.queue_save(scene_id, "zh", text, cx);
                        }
                    }
                }
            }),
        );
        // Autosave: character / world / timeline fields
        for input in [
            &char_name,
            &char_aliases,
            &char_age,
            &char_identity,
            &char_goal,
            &char_status,
            &world_category,
            &world_title,
            &world_tags,
            &evt_title,
            &evt_story_time,
            &evt_sort,
            &evt_duration,
            &evt_characters,
            &evt_location,
            &term_zh,
            &term_en,
            &term_category,
            &term_note,
        ] {
            subs.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.autosave_entity(cx);
                }
            }));
        }
        for area in [
            &char_personality,
            &char_background,
            &char_relationships,
            &char_arc,
            &world_body,
            &evt_desc,
        ] {
            subs.push(cx.subscribe(area, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.autosave_entity(cx);
                }
            }));
        }
        subs.push(
            cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let q = state.read(cx).value().to_string();
                    this.search_results = match &this.project {
                        Some(p) => p.search(&q),
                        None => Vec::new(),
                    };
                    cx.notify();
                }
            }),
        );
        subs.push(
            cx.subscribe(&palette_input, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let q = state.read(cx).value().to_string();
                    this.search_results = match &this.project {
                        Some(p) => p.search(&q),
                        None => Vec::new(),
                    };
                    cx.notify();
                }
            }),
        );

        // v3.1.0 in-scene find: typing re-counts and selects
        // the first match from the caret (focus stays in the
        // find input; Enter/Shift+Enter step through).
        subs.push(cx.subscribe(&find_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && this.find_open {
                this.find_current = None;
                if !this.find_matches_now(cx).is_empty() {
                    this.find_jump(1, cx);
                }
                cx.notify();
            }
        }));
        // v4.0.0 editor-kernel decorations: observe both
        // bodies (text/caret/selection changes) and re-sync;
        // signature guard inside terminates the notify cycle.
        subs.push(cx.observe(&body_zh, |this, _, cx| {
            this.sync_decorations("zh", cx);
        }));
        subs.push(cx.observe(&body_en, |this, _, cx| {
            this.sync_decorations("en", cx);
        }));
        subs.push(cx.subscribe(&outliner_filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        for input in [&char_graph_search, &plot_graph_search,
                      &world_graph_search, &tl_search] {
            subs.push(cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }));
        }

        let mut this = Self {
            root,
            projects,
            project,
            module: Module::Dashboard,
            show_explorer: layout_cfg.show_explorer,
            show_inspector: layout_cfg.show_inspector,
            explorer_w: layout_cfg.explorer_w.clamp(160.0, 420.0),
            inspector_w: layout_cfg.inspector_w.clamp(200.0, 460.0),
            dragging: None,
            tabs: Vec::new(),
            active_tab: None,
            sel_chapter: None,
            sel_scene: None,
            sel_character: None,
            sel_world: None,
            sel_event: None,
            sel_term: None,
            term_issues: Vec::new(),
            term_checked: false,
            bilingual: false,
            save_status: "Saved 已保存".into(),
            status_msg: String::new(),
            search_results: Vec::new(),
            ollama: OllamaStatus::NotChecked,
            ai_busy: false,
            ai_suggestion: None,
            confirm_delete: None,
            confirm_restore: None,
            palette_open: false,
            help_open: false,
            lock_prompt: initial_lock_prompt,
            takeover_armed: false,
            focus_mode: false,
            preset: layout_cfg.preset.clone(),
            show_versions: false,
            rel_target: None,
            citations: Vec::new(),
            ai_answer: None,
            ai_summary: None,
            plot_outline: false,
            ctx_scene: false,
            ctx_character: false,
            ctx_world: false,
            ctx_project: true,
            check_issues: Vec::new(),
            check_title: String::new(),
            check_ran: false,
            ai_check: None,
            pinned_keys: layout_cfg.pinned_tabs.clone(),
            recent: layout_cfg.recent_tabs.iter()
                .map(|k| (k.clone(), k.clone())).collect(),
            plot_deps: false,
            dep_from: None,
            dep_to: None,
            drag_hover_scene: None,
            timeline_graph: false,
            tl_drag_frac: None,
            world_graph: false,
            char_gv: graph_state_with_positions(
                crate::graph::LayoutMode::Force,
                layout_cfg.graph_positions.get("characters")),
            plot_gv: graph_state_with_positions(
                crate::graph::LayoutMode::Layered,
                layout_cfg.graph_positions.get("plot")),
            world_gv: graph_state_with_positions(
                crate::graph::LayoutMode::Force,
                layout_cfg.graph_positions.get("world")),
            tl_gv: GraphViewState::new(crate::graph::LayoutMode::Force),
            graph_cache: std::cell::RefCell::new(HashMap::new()),
            list_pages: HashMap::new(),
            check_cfg: crate::checks::CheckRuleConfig::default(),
            wlink_from: None,
            wlink_to: None,
            split_mode: false,
            split_scene: None,
            show_para: false,
            para_suggestion: None,
            show_annotations: false,
            rag_semantic: false,
            embed_busy: false,
            rag_status: String::new(),
            ollama_addr: if layout_cfg.ollama_addr.is_empty() {
                ai::OLLAMA_ADDR.to_string()
            } else { layout_cfg.ollama_addr.clone() },
            embed_model: if layout_cfg.embed_model.is_empty() {
                "bge-m3".to_string()
            } else { layout_cfg.embed_model.clone() },
            git_log: Vec::new(),
            git_files: Vec::new(),
            git_file_view: None,
            confirm_git_restore: None,
            restic_snapshots: Vec::new(),
            restic_repo: layout_cfg.restic_repo.clone(),
            restic_pwfile: layout_cfg.restic_password_file.clone(),
            tool_status: String::new(),
            git_tool: tools::detect("git"),
            restic_tool: tools::detect("restic"),
            keybindings: layout_cfg.keybindings.clone(),
            kb_command: "palette".to_string(),
            pending_saves: Vec::new(),
            save_gen: 0,
            last_deleted: None,
            diff_version: None,
            prune_armed: false,
            editing_version: None,
            version_note_input,
            export_template: "submission".to_string(),
            export_cover: true,
            export_toc: true,
            export_header_footer: true,
            export_chapter_break: true,
            export_pending: None,
            export_preview: None,
            compile_preset_name: String::new(),
            compile_bilingual: "zh".to_string(),
            compile_anonymous: false,
            compile_odd_even: false,
            compile_scene_titles: false,
            compile_footnote_mode: "footnote".to_string(),
            compile_revision_mode: "final".to_string(),
            compile_ai_mode: "all".to_string(),
            compile_html_split: false,
            export_image_mode: "embed".to_string(),
            export_author,
            export_preset_name,
            export_filter_status,
            export_filter_label,
            import_preview_msg: String::new(),
            chat_model: layout_cfg.chat_model.clone(),
            ai_stream: layout_cfg.ai_stream,
            ai_timeout_secs: layout_cfg.ai_timeout_secs.clamp(5, 1800),
            embed_timeout_secs: layout_cfg.embed_timeout_secs.clamp(5, 1800),
            ai_context_limit: layout_cfg.ai_context_limit.clamp(512, 1_000_000),
            ai_cancel: Arc::new(AtomicBool::new(false)),
            embed_cancel: Arc::new(AtomicBool::new(false)),
            ai_stream_text: String::new(),
            embed_progress: None,
            embed_failed_keys: Vec::new(),
            show_sel_rewrite: false,
            sel_suggestion: None,
            ai_suggestion_history: None,
            para_history_id: None,
            ai_history_cache: Vec::new(),
            history_expanded: None,
            history_compare: Vec::new(),
            recall_lexical: None,
            recall_semantic: None,
            recall_semantic_note: String::new(),
            lexical_note: String::new(),
            prompt_expanded: None,
            tab_order: layout_cfg.tab_order.clone(),
            explorer_binder: layout_cfg.explorer_binder,
            binder_selected: Vec::new(),
            binder_anchor: None,
            binder_visible: std::cell::RefCell::new(Vec::new()),
            binder_sel_folder: None,
            binder_batch_folder: String::new(),
            collection_sel: None,
            smart_draft: Vec::new(),
            smart_field_idx: 0,
            smart_op_idx: 0,
            export_collection_id: String::new(),
            export_collection_order: true,
            plot_outliner: false,
            outliner_selected: Vec::new(),
            outliner_anchor: None,
            outliner_visible: std::cell::RefCell::new(Vec::new()),
            outliner_editing: None,
            custom_field_sel: None,
            outliner_cfg_session: None,
            custom_field_type_idx: 0,
            writing: WritingUi::new(window, cx, &layout_cfg),
            wb: WorkbenchUi::new(window, cx),
            pro: ProUi::new(window, cx),
            a11y: layout_cfg.a11y.clone().clamped(),
            nocturne: layout_cfg.nocturne.clone().clamped(),
            carriage: crate::nocturne::Carriage::default(),
            frame_stats: crate::nocturne::FrameStats::new(
                crate::nocturne::PerfTier::from_id(&layout_cfg.nocturne.perf)),
            latency_stats: crate::nocturne::LatencyStats::default(),
            last_key_ms: 0,
            last_body_len: 0,
            press_open: crate::presentation::is_open(
                &layout_cfg.section_expanded, "press:open"),
            studio_advanced: crate::presentation::is_open(
                &layout_cfg.section_expanded, "studio:advanced"),
            section_expanded: crate::presentation::sanitize(
                &layout_cfg.section_expanded),
            appearance: crate::v2::migrate_appearance(
                &layout_cfg.appearance,
                &layout_cfg.theme,
                matches!(window.appearance(),
                    WindowAppearance::Dark | WindowAppearance::VibrantDark),
                layout_cfg.nocturne.enabled,
                &layout_cfg.nocturne.theme,
                layout_cfg.a11y.high_contrast,
            ),
            density: crate::v2::Density::from_id(&layout_cfg.density),
            texture: crate::v3::TextureLevel::from_id(&layout_cfg.texture),
            context_menu: None,
            find_open: false,
            find_lang: "zh".to_string(),
            find_current: None,
            find_input,
            text_drag: None,
            deco_sig_zh: 0,
            deco_sig_en: 0,
            ink: None,
            auto_pair: layout_cfg.auto_pair,
            smart_punct: layout_cfg.smart_punct,
            mcp_enabled: layout_cfg.mcp_enabled,
            mcp_level: crate::mcp::McpLevel::from_id(&layout_cfg.mcp_level),
            delivery_to,
            delivery_note,
            guide_kind: "interview".into(),
            guide_answer,
            guide_loaded_step: None,
            compile_rx: None,
            compile_preset_name_bg: String::new(),
            compile_revision_mode_bg: String::new(),
            scene_ai: None,
            struct_ai: None,
            view_memory: layout_cfg.view_memory.clone(),
            dismissed_hints: layout_cfg.dismissed_hints.iter().cloned().collect(),
            exported_once: layout_cfg.exported_once,
            restructured_once: layout_cfg.restructured_once,
            toasts: crate::v2::ToastQueue::default(),
            job: None,
            job_rx: None,
            job_cancel: None,
            check_rx: None,
            update_auto_check: layout_cfg.update_auto_check,
            update_url: layout_cfg.update_url.clone(),
            update_dismissed_version: layout_cfg.update_dismissed_version.clone(),
            update_rx: None,
            update_manual: false,
            update_available: None,
            freeform_drag: None,
            graph_last_click: None,
            last_frame: None,
            studio_msg: String::new(),
            sup: SupplementUi::new(window, cx),
            focus: cx.focus_handle(),
            search_input,
            create_input,
            editor_title,
            body_zh,
            body_en,
            scene_pov,
            scene_location,
            scene_conflict,
            char_name,
            char_aliases,
            char_age,
            char_identity,
            char_goal,
            char_status,
            char_personality,
            char_background,
            char_relationships,
            char_arc,
            world_category,
            world_title,
            world_tags,
            world_body,
            evt_title,
            evt_story_time,
            evt_sort,
            evt_duration,
            evt_characters,
            evt_location,
            evt_desc,
            proj_name,
            proj_desc,
            proj_target,
            import_path,
            ai_instruction,
            palette_input,
            chapter_title,
            meta_name,
            meta_desc,
            meta_target,
            term_zh,
            term_en,
            term_category,
            term_note,
            rel_kind,
            rel_desc,
            ai_query,
            dep_kind,
            dep_desc,
            wlink_kind,
            wlink_desc,
            body_split,
            ann_note,
            ollama_addr_input,
            embed_model_input,
            git_message,
            restic_repo_input,
            restic_pwfile_input,
            kb_value,
            backup_path,
            sel_instruction,
            ai_timeout_input,
            embed_timeout_input,
            context_limit_input,
            char_graph_search,
            plot_graph_search,
            world_graph_search,
            tl_search,
            check_feedback_note,
            cfg_ratio_min,
            cfg_ratio_max,
            cfg_ratio_min_words,
            cfg_para_diff,
            cfg_age_tol,
            cfg_tl_tol,
            binder_folder_name,
            collection_name,
            smart_value,
            batch_status,
            batch_label,
            batch_pov,
            meta_synopsis,
            meta_status,
            meta_label,
            meta_label_color,
            meta_target_words,
            meta_completion,
            meta_notes,
            meta_characters,
            new_status,
            custom_field_name,
            custom_field_options,
            custom_field_value,
            outliner_title,
            outliner_status,
            outliner_pov,
            outliner_label,
            outliner_target,
            outliner_filter,
            _subs: subs,
        };
        this.select_first_scene(window, cx);
        this.restore_pinned_tabs(window, cx);
        if !this.tab_order.is_empty() {
            let order = this.tab_order.clone();
            this.tabs.sort_by_key(|t| {
                order.iter().position(|k| k == &t.kind.key()).unwrap_or(usize::MAX)
            });
        }
        if let Some(p) = &this.project {
            let (n, d, tg) = (
                p.meta.name.clone(),
                p.meta.description.clone(),
                p.meta.target_words.to_string(),
            );
            this.meta_name
                .update(cx, |s, cx| s.set_value(n, window, cx));
            this.meta_desc
                .update(cx, |s, cx| s.set_value(d, window, cx));
            this.meta_target
                .update(cx, |s, cx| s.set_value(tg, window, cx));
        }
        let (addr, model) = (this.ollama_addr.clone(), this.embed_model.clone());
        this.ollama_addr_input.update(cx, |s, cx| s.set_value(addr, window, cx));
        this.embed_model_input.update(cx, |s, cx| s.set_value(model, window, cx));
        let (at, et, cl) = (
            this.ai_timeout_secs.to_string(),
            this.embed_timeout_secs.to_string(),
            this.ai_context_limit.to_string(),
        );
        this.ai_timeout_input.update(cx, |s, cx| s.set_value(at, window, cx));
        this.embed_timeout_input.update(cx, |s, cx| s.set_value(et, window, cx));
        this.context_limit_input.update(cx, |s, cx| s.set_value(cl, window, cx));
        this.reload_check_cfg(window, cx);
        this.refresh_ai_history();
        let (repo, pwfile) = (layout_cfg.restic_repo.clone(), layout_cfg.restic_password_file.clone());
        this.restic_repo_input.update(cx, |s, cx| s.set_value(repo, window, cx));
        this.restic_pwfile_input.update(cx, |s, cx| s.set_value(pwfile, window, cx));
        let upd_url = this.update_url.clone();
        this.pro.update_url_input
            .update(cx, |s, cx| s.set_value(upd_url, window, cx));
        // v2.1.0: automatic update reminder — background GET on
        // startup, never blocks, silent on any failure
        // (including private-repo 404). See crate::update.
        if this.update_auto_check {
            this.start_update_check(false);
        }
        this
    }

    /// Kick off a background update check (automatic on
    /// startup or manual from Professional → 更新分发).
    pub(crate) fn start_update_check(&mut self, manual: bool) {
        if self.update_rx.is_some() {
            if manual {
                self.status_msg = "正在检查更新…".into();
            }
            return;
        }
        self.update_manual = manual;
        self.update_rx = Some(crate::update::spawn_check(
            doctor::VERSION.to_string(), self.update_url.clone()));
        if manual {
            self.status_msg = "正在检查更新…".into();
        }
    }

    pub(crate) fn tokens(&self, _window: &Window) -> Tokens {
        // v2.0.0: one default appearance + night + high contrast.
        // The modern safety valve retired; migration happened at
        // load (migrate_appearance), paper/lamp/sound preserved.
        if self.a11y.high_contrast {
            Tokens::appearance(crate::v2::Appearance::HighContrast)
        } else {
            Tokens::appearance(self.appearance)
        }
    }

    pub(crate) fn sync_component_theme(&self, window: &mut Window, cx: &mut App) {
        let mode = match self.appearance {
            crate::v2::Appearance::DayStudy => ThemeMode::Light,
            _ => ThemeMode::Dark,
        };
        Theme::change(mode, Some(window), cx);
        self.persist_layout();
    }

    /// v2.0.0: pick an appearance preset (paper/lamp/sound
    /// bundle follows; sliders in Studio advanced stay editable).
    pub(crate) fn set_appearance(&mut self, a: crate::v2::Appearance) {
        self.appearance = a;
        self.a11y.high_contrast = a == crate::v2::Appearance::HighContrast;
        self.nocturne.enabled = true;
        let (paper, lamp, preset) = a.bundle();
        self.nocturne.paper = paper.into();
        self.nocturne.sound_preset = preset.into();
        self.nocturne.lamp_focus = lamp == "focus";
        self.nocturne.lamp_carriage = lamp == "focus";
        self.nocturne.lamp_desk = lamp == "desk";
        self.nocturne.lamp_window = lamp == "window";
        self.nocturne.theme = match a {
            crate::v2::Appearance::NightStudy => "midnight-study".into(),
            _ => "paper-ink".into(),
        };
        self.status_msg = format!("外观：{}（纸/灯/音预设已跟随，高级参数可再调）", a.label());
        self.persist_layout();
    }

    /// v2.0.0 unified feedback: ceremony outcomes go through
    /// the toast queue and the status line, same language.
    pub(crate) fn push_toast(&mut self, message: impl Into<String>) {
        let message = message.into();
        let kind = crate::v2::classify_feedback(&message);
        self.toasts.push(kind, message.clone(), store::now_secs_pub());
        self.status_msg = message;
    }

    /// v2.0.0 background job polling (checks/compile run on a
    /// worker thread; render drains progress without blocking).
    pub(crate) fn poll_job(&mut self) {
        // v2.1.0 update-check result: automatic failures are
        // swallowed (no toast, no status change); a newer
        // version toasts once and pins a status-bar entry.
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                self.update_rx = None;
                let manual = self.update_manual;
                self.update_manual = false;
                match result {
                    Ok(check) => {
                        if crate::update::should_remind(
                            &check, &self.update_dismissed_version) {
                            let line = format!(
                                "发现新版本 {}（当前 {}）· 状态栏点「打开下载页」查看，下载后请核对 SHA256",
                                check.latest, check.current);
                            self.pro.update_result = format!(
                                "{}\n变更说明：{}\n下载：{}",
                                check.guidance, check.notes, check.url);
                            self.update_available = Some(check);
                            self.push_toast(line);
                        } else if manual {
                            self.pro.update_result = check.guidance.clone();
                            self.push_toast(check.guidance);
                        }
                    }
                    Err(e) => {
                        if manual {
                            let line = format!(
                                "检查更新失败：{e}。私有仓库未认证访问会返回 404，可在下方改更新源或等发布 Release 后再查。");
                            self.pro.update_result = line.clone();
                            self.push_toast(line);
                        }
                        // automatic: silent by design
                    }
                }
            }
        }
        if let Some(rx) = &self.check_rx {
            if let Ok((issues, ms, cancelled)) = rx.try_recv() {
                self.check_rx = None;
                self.wb.check_running = false;
                self.wb.check_progress = format!(
                    "检查完成 · {} 条 · {}ms{}",
                    issues.len(), ms,
                    if cancelled { "（已取消，部分结果）" } else { "" });
                self.wb.check_issues = issues;
                self.wb.check_selected.clear();
                self.wb.check_detail = None;
                let line = self.wb.check_progress.clone();
                self.push_toast(line);
            }
        }
        // v4.2.0 background compile result: DB follow-ups happen
        // here on the main (writable) handle.
        if let Some(rx) = &self.compile_rx {
            if let Ok(result) = rx.try_recv() {
                self.compile_rx = None;
                let msg = match result {
                    Ok(outcome) => {
                        if self.compile_revision_mode_bg == "accept" {
                            if let Some(p) = self.project.as_mut() {
                                let _ = p.accept_all_revisions();
                            }
                        }
                        if let Some(p) = self.project.as_mut() {
                            p.log_activity(&format!(
                                "编译导出（预设「{}」· {} 个文件）",
                                self.compile_preset_name_bg,
                                outcome.files.len()));
                        }
                        self.exported_once = true;
                        self.persist_layout();
                        format!(
                            "编译完成：{} 个文件（{}）· {} · 清单 {} · 安全快照 {}",
                            outcome.files.len(),
                            outcome.files.iter()
                                .filter_map(|f| f.file_name()
                                    .map(|n| n.to_string_lossy().into_owned()))
                                .collect::<Vec<_>>().join("、"),
                            outcome.preflight.summary(),
                            outcome.manifest_path.as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default(),
                            outcome.snapshot_path.as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "无".into()))
                    }
                    Err(e) => format!("编译失败（原项目不变）: {e}"),
                };
                self.push_toast(msg);
            }
        }
        if let Some(rx) = &self.job_rx {
            let mut latest = None;
            while let Ok(state) = rx.try_recv() {
                latest = Some(state);
            }
            if let Some(state) = latest {
                let finished = !state.is_active();
                if finished {
                    let line = state.status_line();
                    self.job = Some(state);
                    self.job_rx = None;
                    self.job_cancel = None;
                    self.push_toast(line);
                } else {
                    self.job = Some(state);
                }
            }
        }
    }

    pub(crate) fn select_first_scene(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // v2.0.0: restore the remembered scene when it still exists.
        let remembered = if self.view_memory.selected_scene.is_empty() {
            None
        } else {
            self.project.as_ref().and_then(|p| {
                let (cid, sid) = (
                    self.view_memory.selected_chapter.clone(),
                    self.view_memory.selected_scene.clone(),
                );
                p.scenes(&cid).into_iter().find(|s| s.id == sid)
                    .map(|sc| (cid, sid, sc.title.clone()))
            })
        };
        if let Some((chapter_id, scene_id, title)) = remembered {
            self.open_scene(chapter_id, scene_id, title, window, cx);
            return;
        }
        let first = self.project.as_ref().and_then(|p| {
            p.chapters().first().and_then(|ch| {
                p.scenes(&ch.id)
                    .first()
                    .map(|sc| (ch.id.clone(), sc.id.clone(), sc.title.clone()))
            })
        });
        if let Some((chapter_id, scene_id, title)) = first {
            self.open_scene(chapter_id, scene_id, title, window, cx);
        }
    }

    pub(crate) fn open_scene(
        &mut self,
        chapter_id: String,
        scene_id: String,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flush_pending(); // never carry unsaved edits across scenes
        self.sel_chapter = Some(chapter_id.clone());
        self.sel_scene = Some(scene_id.clone());
        // v2.0.0 view memory: selection survives view switches
        // and restarts (layout.json only).
        self.view_memory.remember_selection(&chapter_id, &scene_id);
        self.persist_layout();
        let (zh, en, pov, location, conflict) = match &self.project {
            Some(p) => {
                let sc = p.scenes(&chapter_id).into_iter().find(|s| s.id == scene_id);
                (
                    p.read_scene_body(&scene_id, "zh"),
                    p.read_scene_body(&scene_id, "en"),
                    sc.as_ref().map(|s| s.pov.clone()).unwrap_or_default(),
                    sc.as_ref().map(|s| s.location.clone()).unwrap_or_default(),
                    sc.as_ref().map(|s| s.conflict.clone()).unwrap_or_default(),
                )
            }
            None => Default::default(),
        };
        self.editor_title
            .update(cx, |s, cx| s.set_value(title.clone(), window, cx));
        let chapter_name = self
            .project
            .as_ref()
            .and_then(|p| {
                p.chapters()
                    .into_iter()
                    .find(|c| c.id == chapter_id)
                    .map(|c| c.title)
            })
            .unwrap_or_default();
        self.chapter_title
            .update(cx, |s, cx| s.set_value(chapter_name, window, cx));
        self.body_zh.update(cx, |s, cx| s.set_value(zh, window, cx));
        self.body_en.update(cx, |s, cx| s.set_value(en, window, cx));
        self.scene_pov
            .update(cx, |s, cx| s.set_value(pov, window, cx));
        self.scene_location
            .update(cx, |s, cx| s.set_value(location, window, cx));
        self.scene_conflict
            .update(cx, |s, cx| s.set_value(conflict, window, cx));
        self.load_meta_inputs("scene", &scene_id, window, cx);
        self.push_tab(
            TabKind::Scene {
                chapter_id,
                scene_id,
            },
            title.clone(),
        );
        self.save_status = "Saved 已保存".into();
        let (ch, sc) = (self.sel_chapter.clone().unwrap_or_default(),
                        self.sel_scene.clone().unwrap_or_default());
        self.nav_record("manuscript", "scene", &ch, &sc, &title);
        self.split_follow_current(window, cx);
    }

    pub(crate) fn push_tab(&mut self, kind: TabKind, title: String) {
        let key = kind.key();
        let pinned = self.pinned_keys.contains(&key);
        if let Some(pos) = self.tabs.iter().position(|t| t.kind == kind) {
            self.active_tab = Some(pos);
            self.tabs[pos].title = title.clone();
            self.tabs[pos].pinned = pinned;
        } else {
            self.tabs.push(Tab { kind, title: title.clone(), pinned });
            self.active_tab = Some(self.tabs.len() - 1);
        }
        // recent-visit history (v0.4.0), most recent first, capped
        self.recent.retain(|(k, _)| k != &key);
        self.recent.insert(0, (key, title));
        self.recent.truncate(12);
        self.persist_layout();
    }

    pub(crate) fn toggle_pin_tab(&mut self, index: usize) {
        if index >= self.tabs.len() { return; }
        let key = self.tabs[index].kind.key();
        let now_pinned = !self.tabs[index].pinned;
        self.tabs[index].pinned = now_pinned;
        if now_pinned {
            if !self.pinned_keys.contains(&key) { self.pinned_keys.push(key); }
        } else {
            self.pinned_keys.retain(|k| k != &key);
        }
        // pinned tabs sort first (stable), keep the active tab active
        let active_kind = self.active_tab.and_then(|i| self.tabs.get(i)).map(|t| t.kind.clone());
        self.tabs.sort_by_key(|t| !t.pinned);
        if let Some(kind) = active_kind {
            self.active_tab = self.tabs.iter().position(|t| t.kind == kind);
        }
        self.status_msg = if now_pinned { "标签已固定（重启后恢复）".into() }
            else { "标签已取消固定".into() };
        self.persist_layout();
    }

    /// Reopen pinned tabs that exist in the current project (v0.4.0).
    pub(crate) fn restore_pinned_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys = self.pinned_keys.clone();
        for key in keys {
            if self.tabs.iter().any(|t| t.kind.key() == key) { continue; }
            let Some((kind, chapter_id, id)) = parse_tab_key(&key) else { continue };
            let exists_title = self.project.as_ref().and_then(|p| match kind.as_str() {
                "scene" => p.scenes(&chapter_id).into_iter()
                    .find(|sc| sc.id == id).map(|sc| sc.title),
                "character" => p.characters().into_iter()
                    .find(|c| c.id == id).map(|c| c.name),
                "world" => p.world_entries().into_iter()
                    .find(|e| e.id == id).map(|e| e.title),
                _ => None,
            });
            if let Some(title) = exists_title {
                let tab_kind = match kind.as_str() {
                    "scene" => TabKind::Scene { chapter_id, scene_id: id },
                    "character" => TabKind::Character { id },
                    _ => TabKind::World { id },
                };
                self.tabs.push(Tab { kind: tab_kind, title, pinned: true });
            }
        }
        self.tabs.sort_by_key(|t| !t.pinned);
        let _ = (window, cx);
    }

    pub(crate) fn open_by_tab_key(&mut self, key: &str, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((kind, chapter_id, id)) = parse_tab_key(key) else { return };
        match kind.as_str() {
            "scene" => {
                self.module = Module::Manuscript;
                let real_title = self.project.as_ref()
                    .and_then(|p| p.scenes(&chapter_id).into_iter()
                        .find(|sc| sc.id == id).map(|sc| sc.title))
                    .unwrap_or_else(|| title.to_string());
                self.open_scene(chapter_id, id, real_title, window, cx);
            }
            "character" => { self.module = Module::Characters; self.open_character(id, window, cx); }
            "world" => { self.module = Module::World; self.open_world(id, window, cx); }
            _ => {}
        }
        self.palette_open = false;
        cx.notify();
    }

    /// Jump to a check-centre issue target (v0.4.0).
    pub(crate) fn goto_issue(&mut self, issue: &CheckIssue, window: &mut Window, cx: &mut Context<Self>) {
        match issue.target_kind.as_str() {
            "character" => {
                self.module = Module::Characters;
                self.open_character(issue.target_id.clone(), window, cx);
            }
            "world" => {
                self.module = Module::World;
                self.open_world(issue.target_id.clone(), window, cx);
            }
            _ => {
                if !issue.scene_id.is_empty() {
                    let chapter_id = if !issue.chapter_id.is_empty() {
                        issue.chapter_id.clone()
                    } else {
                        self.project.as_ref()
                            .and_then(|p| p.all_scenes().into_iter()
                                .find(|sc| sc.id == issue.scene_id)
                                .map(|sc| sc.chapter_id))
                            .unwrap_or_default()
                    };
                    let title = self.project.as_ref()
                        .and_then(|p| p.all_scenes().into_iter()
                            .find(|sc| sc.id == issue.scene_id).map(|sc| sc.title))
                        .unwrap_or_default();
                    self.module = Module::Manuscript;
                    self.open_scene(chapter_id, issue.scene_id.clone(), title, window, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn run_check(&mut self, which: &str) {
        let Some(p) = &self.project else { return };
        let (title, raw) = match which {
            "character" => ("人物一致性检查", p.character_consistency_issues()),
            "world" => ("世界观冲突检测", p.world_conflict_issues()),
            "translation" => ("双语翻译质量检查", p.translation_quality_issues()),
            "term" => ("术语一致性检查", p.term_consistency_issues().iter()
                .map(crate::checks::term_issue_to_check).collect()),
            "timeline" => ("时间线冲突检查", p.timeline_issues().iter()
                .map(crate::checks::timeline_issue_to_check).collect()),
            "dep" => ("情节依赖检查", p.scene_dep_issues().iter()
                .map(|m| crate::checks::dep_issue_to_check(m)).collect()),
            _ => return,
        };
        if !self.check_cfg.rule_enabled(which) {
            self.check_title = title.into();
            self.check_ran = true;
            self.check_issues = Vec::new();
            self.status_msg =
                format!("{title}已在 Settings 检查规则中关闭，未运行");
            return;
        }
        // Ignored issues (check_feedback) are not reported again.
        let issues = p.visible_issues(raw.clone());
        let ignored = raw.len() - issues.len();
        self.check_title = title.into();
        self.check_ran = true;
        self.list_pages.insert("check-issues".into(), 0);
        self.status_msg = if issues.is_empty() {
            format!("{title}完成：未发现问题{}", 
                if ignored > 0 { format!("（{ignored} 条已忽略）") } else { String::new() })
        } else {
            format!("{title}完成：{} 处待确认{}（只报告，未改稿）", issues.len(),
                if ignored > 0 { format!("，{ignored} 条已忽略") } else { String::new() })
        };
        self.check_issues = issues;
    }

    pub(crate) fn open_character(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.sel_character = Some(id.clone());
        let c = self
            .project
            .as_ref()
            .and_then(|p| p.characters().into_iter().find(|c| c.id == id));
        if let Some(c) = c {
            let mut set = |e: &Entity<InputState>, v: String, cx: &mut Context<Self>| {
                e.update(cx, |s, cx| s.set_value(v, window, cx));
            };
            set(&self.char_name, c.name.clone(), cx);
            set(&self.char_aliases, c.aliases.clone(), cx);
            set(&self.char_age, c.age.clone(), cx);
            set(&self.char_identity, c.identity.clone(), cx);
            set(&self.char_goal, c.goal.clone(), cx);
            set(&self.char_status, c.status.clone(), cx);
            self.char_personality
                .update(cx, |s, cx| s.set_value(c.personality.clone(), window, cx));
            self.char_background
                .update(cx, |s, cx| s.set_value(c.background.clone(), window, cx));
            self.char_relationships
                .update(cx, |s, cx| s.set_value(c.relationships.clone(), window, cx));
            self.char_arc.update(cx, |s, cx| {
                s.set_value(
                    format!(
                        "弧线：{}\n外貌：{}\n优点：{}\n缺点：{}",
                        c.arc, c.appearance, c.strengths, c.weaknesses
                    ),
                    window,
                    cx,
                )
            });
            self.load_meta_inputs("character", &id, window, cx);
            self.nav_record("characters", "character", "", &id, &c.name);
            self.push_tab(TabKind::Character { id }, c.name);
        }
    }

    pub(crate) fn open_world(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.sel_world = Some(id.clone());
        let e = self
            .project
            .as_ref()
            .and_then(|p| p.world_entries().into_iter().find(|e| e.id == id));
        if let Some(e) = e {
            self.world_category
                .update(cx, |s, cx| s.set_value(e.category.clone(), window, cx));
            self.world_title
                .update(cx, |s, cx| s.set_value(e.title.clone(), window, cx));
            self.world_tags
                .update(cx, |s, cx| s.set_value(e.tags.clone(), window, cx));
            self.world_body
                .update(cx, |s, cx| s.set_value(e.body.clone(), window, cx));
            self.load_meta_inputs("world", &id, window, cx);
            self.nav_record("world", "world", "", &id, &e.title);
            self.push_tab(TabKind::World { id }, e.title);
        }
    }

    pub(crate) fn open_event(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.sel_event = Some(id.clone());
        let e = self
            .project
            .as_ref()
            .and_then(|p| p.timeline_events().into_iter().find(|e| e.id == id));
        if let Some(e) = e {
            let mut set = |input: &Entity<InputState>, v: String, cx: &mut Context<Self>| {
                input.update(cx, |s, cx| s.set_value(v, window, cx));
            };
            set(&self.evt_title, e.title.clone(), cx);
            set(&self.evt_story_time, e.story_time.clone(), cx);
            set(&self.evt_sort, e.story_sort.to_string(), cx);
            set(&self.evt_duration, e.duration.clone(), cx);
            set(&self.evt_characters, e.characters.clone(), cx);
            set(&self.evt_location, e.location.clone(), cx);
            self.evt_desc
                .update(cx, |s, cx| s.set_value(e.description.clone(), window, cx));
            self.load_meta_inputs("event", &id, window, cx);
        }
    }


    /// Debounced autosave (v0.6.0): queue the edit, write after
    /// ~800ms of quiet. Ctrl+S / scene switch flush immediately.
    /// Write failures surface in the status bar and keep the
    /// unsaved marker — never silently swallowed.
    pub(crate) fn queue_save(&mut self, scene_id: String, lang: &str, text: String, cx: &mut Context<Self>) {
        self.pending_saves.retain(|(s, l, _)| !(s == &scene_id && l == lang));
        self.pending_saves.push((scene_id, lang.to_string(), text));
        self.save_status = "Unsaved 未保存…".into();
        self.save_gen += 1;
        let generation = self.save_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(800))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.save_gen == generation {
                    this.flush_pending();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn flush_pending(&mut self) {
        // Project-lock heartbeat (v0.7.1): refreshed on every save flush.
        if let Some(p) = self.project.as_mut() {
            if let Err(e) = p.touch_lock() {
                self.status_msg = format!("项目锁心跳失败（可能已被接管，请停止编辑并重开）: {e}");
            }
        }
        if self.pending_saves.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending_saves);
        let mut errors: Vec<String> = Vec::new();
        if let Some(project) = self.project.as_mut() {
            for (scene_id, lang, text) in &pending {
                if let Err(e) = project.write_scene_body(scene_id, lang, text) {
                    errors.push(format!("{e}"));
                    // keep the failed edit queued for retry
                    self.pending_saves.push((scene_id.clone(), lang.clone(), text.clone()));
                }
            }
        }
        if errors.is_empty() {
            self.save_status = "Saved 已保存".into();
        } else {
            self.save_status = format!("Save failed 保存失败（内容仍在编辑器中）: {}", errors[0]);
            self.status_msg = "写盘失败：请检查磁盘空间/权限，Ctrl+S 可重试".into();
        }
    }

    pub(crate) fn autosave_entity(&mut self, cx: &mut Context<Self>) {
        // Save whichever entity module is active; fields are the source of truth.
        match self.module {
            Module::Characters => {
                if let (Some(id), Some(p)) = (self.sel_character.clone(), self.project.as_mut()) {
                    let mut c = p
                        .characters()
                        .into_iter()
                        .find(|c| c.id == id)
                        .unwrap_or_default();
                    c.id = id;
                    c.name = self.char_name.read(cx).value().to_string();
                    c.aliases = self.char_aliases.read(cx).value().to_string();
                    c.age = self.char_age.read(cx).value().to_string();
                    c.identity = self.char_identity.read(cx).value().to_string();
                    c.goal = self.char_goal.read(cx).value().to_string();
                    c.status = self.char_status.read(cx).value().to_string();
                    c.personality = self.char_personality.read(cx).value().to_string();
                    c.background = self.char_background.read(cx).value().to_string();
                    c.relationships = self.char_relationships.read(cx).value().to_string();
                    c.arc = self.char_arc.read(cx).value().to_string();
                    match p.save_character(&mut c) { Ok(()) => self.save_status = "Saved 已保存".into(), Err(e) => self.save_status = format!("Save failed 保存失败: {e}") }
                }
            }
            Module::World => {
                if let (Some(id), Some(p)) = (self.sel_world.clone(), self.project.as_mut()) {
                    let mut e = p
                        .world_entries()
                        .into_iter()
                        .find(|e| e.id == id)
                        .unwrap_or_default();
                    e.id = id;
                    e.category = self.world_category.read(cx).value().to_string();
                    e.title = self.world_title.read(cx).value().to_string();
                    e.tags = self.world_tags.read(cx).value().to_string();
                    e.body = self.world_body.read(cx).value().to_string();
                    if e.status.is_empty() {
                        e.status = "Draft".into();
                    }
                    match p.save_world_entry(&mut e) { Ok(()) => self.save_status = "Saved 已保存".into(), Err(e) => self.save_status = format!("Save failed 保存失败: {e}") }
                }
            }
            Module::Timeline => {
                if let (Some(id), Some(p)) = (self.sel_event.clone(), self.project.as_mut()) {
                    let mut e = p
                        .timeline_events()
                        .into_iter()
                        .find(|e| e.id == id)
                        .unwrap_or_default();
                    e.id = id;
                    e.title = self.evt_title.read(cx).value().to_string();
                    e.story_time = self.evt_story_time.read(cx).value().to_string();
                    e.story_sort = self.evt_sort.read(cx).value().parse::<f64>().unwrap_or(0.0);
                    e.duration = self.evt_duration.read(cx).value().to_string();
                    e.characters = self.evt_characters.read(cx).value().to_string();
                    e.location = self.evt_location.read(cx).value().to_string();
                    e.description = self.evt_desc.read(cx).value().to_string();
                    match p.save_timeline_event(&mut e) { Ok(()) => self.save_status = "Saved 已保存".into(), Err(e) => self.save_status = format!("Save failed 保存失败: {e}") }
                }
            }
            Module::Knowledge => {
                if let (Some(id), Some(p)) = (self.sel_term.clone(), self.project.as_mut()) {
                    let mut t = p
                        .terms()
                        .into_iter()
                        .find(|t| t.id == id)
                        .unwrap_or_default();
                    t.id = id;
                    t.zh = self.term_zh.read(cx).value().to_string();
                    t.en = self.term_en.read(cx).value().to_string();
                    t.category = self.term_category.read(cx).value().to_string();
                    t.note = self.term_note.read(cx).value().to_string();
                    match p.save_term(&mut t) { Ok(()) => self.save_status = "Saved 已保存".into(), Err(e) => self.save_status = format!("Save failed 保存失败: {e}") }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn open_term(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.sel_term = Some(id.clone());
        if let Some(t) = self
            .project
            .as_ref()
            .and_then(|p| p.terms().into_iter().find(|t| t.id == id))
        {
            self.term_zh
                .update(cx, |s, cx| s.set_value(t.zh.clone(), window, cx));
            self.term_en
                .update(cx, |s, cx| s.set_value(t.en.clone(), window, cx));
            self.term_category
                .update(cx, |s, cx| s.set_value(t.category.clone(), window, cx));
            self.term_note
                .update(cx, |s, cx| s.set_value(t.note.clone(), window, cx));
        }
    }

    pub(crate) fn clear_term_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sel_term = None;
        for input in [
            &self.term_zh,
            &self.term_en,
            &self.term_category,
            &self.term_note,
        ] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    pub(crate) fn switch_project(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.as_ref().is_some_and(|p| p.dir == dir) {
            self.status_msg = "该项目已打开".into();
            cx.notify();
            return;
        }
        self.flush_pending();
        match Project::open(&dir) {
            Ok(p) => self.adopt_project(p, window, cx),
            Err(e) => {
                if e.downcast_ref::<store::ProjectLockedError>().is_some() {
                    self.lock_prompt = Some((dir, format!("{e}")));
                    self.takeover_armed = false;
                } else {
                    self.status_msg = format!("打开项目失败: {e}");
                }
            }
        }
        cx.notify();
    }

    /// Install a freshly opened project and reset per-project UI state.
    pub(crate) fn adopt_project(&mut self, p: Project, window: &mut Window, cx: &mut Context<Self>) {
        let read_only = p.is_read_only();
        {
                self.project = Some(p);
                self.tabs.clear();
                self.active_tab = None;
                self.sel_character = None;
                self.sel_world = None;
                self.sel_event = None;
                self.sel_term = None;
                self.term_issues.clear();
                self.term_checked = false;
                self.check_issues.clear();
                self.check_ran = false;
                self.citations.clear();
                self.sel_suggestion = None;
                self.ai_suggestion = None;
                self.ai_suggestion_history = None;
                self.para_suggestion = None;
                self.para_history_id = None;
                self.history_compare.clear();
                self.history_expanded = None;
                self.recall_lexical = None;
                self.recall_semantic = None;
                self.recall_semantic_note.clear();
                self.embed_failed_keys.clear();
                self.binder_selected.clear();
                self.binder_anchor = None;
                self.binder_sel_folder = None;
                self.binder_batch_folder.clear();
                self.collection_sel = None;
                self.smart_draft.clear();
                self.export_collection_id.clear();
                self.outliner_selected.clear();
                self.outliner_anchor = None;
                self.outliner_editing = None;
                self.custom_field_sel = None;
                self.outliner_cfg_session = None;
                self.writing.scriv_open = false;
                self.writing.scriv_segments.clear();
                self.writing.freeform = None;
                self.writing.report_table = None;
                self.writing.nav = store::NavHistory::default();
                self.writing.closed_tabs.clear();
                self.writing.note_loaded_for.clear();
                self.graph_cache.borrow_mut().clear();
                self.list_pages.clear();
                self.reload_check_cfg(window, cx);
                self.refresh_ai_history();
                self.select_first_scene(window, cx);
                self.restore_pinned_tabs(window, cx);
                self.status_msg = format!(
                    "{} · {}",
                    if read_only { "项目已只读打开（另一实例持有锁，编辑不会保存）" } else { "项目已打开" },
                    self.project.as_ref().map(|p| p.integrity_note.clone()).unwrap_or_default()
                );
        }
        cx.notify();
    }

    pub(crate) fn refresh_projects(&mut self) {
        self.projects = list_projects(&self.root);
    }

    pub(crate) fn persist_layout(&self) {
        // Start from the on-disk config so fields this build does
        // not edit in this method (v0.8.1 focus/split/backup) are
        // preserved, then override the shell fields.
        let mut cfg = LayoutConfig::load(&self.root);
        cfg.theme = self.appearance.legacy_theme().into();
        cfg.appearance = self.appearance.id().into();
        cfg.density = self.density.id().into();
        cfg.texture = self.texture.id().into();
        cfg.auto_pair = self.auto_pair;
        cfg.smart_punct = self.smart_punct;
        cfg.mcp_enabled = self.mcp_enabled;
        cfg.mcp_level = self.mcp_level.id().into();
        cfg.view_memory = self.view_memory.clone();
        cfg.dismissed_hints = self.dismissed_hints.iter().cloned().collect();
        cfg.exported_once = self.exported_once;
        cfg.update_auto_check = self.update_auto_check;
        cfg.update_url = self.update_url.clone();
        cfg.update_dismissed_version = self.update_dismissed_version.clone();
        cfg.restructured_once = self.restructured_once;
        cfg.show_explorer = self.show_explorer;
        cfg.show_inspector = self.show_inspector;
        cfg.explorer_w = self.explorer_w;
        cfg.inspector_w = self.inspector_w;
        cfg.preset = self.preset.clone();
        cfg.pinned_tabs = self.pinned_keys.clone();
        cfg.recent_tabs = self.recent.iter().map(|(k, _)| k.clone()).collect();
        cfg.tab_order = self.tabs.iter().map(|t| t.kind.key()).collect();
        cfg.keybindings = self.keybindings.clone();
        cfg.ollama_addr = self.ollama_addr.clone();
        cfg.embed_model = self.embed_model.clone();
        cfg.chat_model = self.chat_model.clone();
        cfg.ai_stream = self.ai_stream;
        cfg.ai_timeout_secs = self.ai_timeout_secs;
        cfg.embed_timeout_secs = self.embed_timeout_secs;
        cfg.ai_context_limit = self.ai_context_limit;
        cfg.explorer_binder = self.explorer_binder;
        cfg.restic_repo = self.restic_repo.clone();
        cfg.restic_password_file = self.restic_pwfile.clone();
        // v0.8.1 writing-flow layout fields (R-12/R-13/R-33)
        cfg.split_ratio = self.writing.split_ratio;
        cfg.split_vertical = self.writing.split_vertical;
        cfg.split_locked = self.writing.split_locked;
        cfg.split_follow = self.writing.split_follow;
        self.writing.focus.apply_to_layout(&mut cfg);
        cfg.backup_reminder_days = self.writing.backup_reminder_days;
        cfg.a11y = self.a11y.clone();
        cfg.nocturne = self.nocturne.clone().clamped();
        // v1.3.0 fold state (layout.json only, never project DB);
        // keep the two legacy bools in sync with the registry.
        let mut folds = crate::presentation::sanitize(&self.section_expanded);
        folds.insert("press:open".into(), self.press_open);
        folds.insert("studio:advanced".into(), self.studio_advanced);
        cfg.section_expanded = folds;
        // v1.2.0 manual graph positions (layout.json only)
        let mut positions: HashMap<String, HashMap<String, [f32; 2]>> = [
            ("characters", &self.char_gv), ("world", &self.world_gv),
            ("plot", &self.plot_gv),
        ].into_iter()
            .filter(|(_, st)| !st.overrides.map.is_empty())
            .map(|(k, st)| (k.to_string(), st.overrides.map.iter()
                .map(|(id, (x, y))| (id.clone(), [*x, *y])).collect()))
            .collect();
        // v2.2.0 material-card positions (layout.json only,
        // per-project key); preserve other projects' entries.
        for (k, v) in cfg.graph_positions.iter() {
            if k.starts_with("research:") || k.starts_with("project:") {
                positions.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        if !self.sup.mat_project_key.is_empty()
            && !self.sup.mat_positions.is_empty() {
            let entry = positions.entry(self.sup.mat_project_key.clone())
                .or_default();
            for (id, pos) in &self.sup.mat_positions {
                entry.insert(id.clone(), *pos);
            }
        }
        if !self.sup.proj_project_key.is_empty()
            && !self.sup.proj_positions.is_empty() {
            let entry = positions.entry(self.sup.proj_project_key.clone())
                .or_default();
            for (id, pos) in &self.sup.proj_positions {
                entry.insert(id.clone(), *pos);
            }
        }
        cfg.graph_positions = positions;
        let _ = cfg.save(&self.root);
    }

    /// v1.3.0: is a registered page section expanded?
    pub(crate) fn section_open(&self, key: &str) -> bool {
        match key {
            "press:open" => self.press_open,
            "studio:advanced" => self.studio_advanced,
            _ => crate::presentation::is_open(&self.section_expanded, key),
        }
    }

    /// Toggle a foldable section and remember the choice.
    pub(crate) fn toggle_section(&mut self, key: &str) {
        match key {
            "press:open" => self.press_open = !self.press_open,
            "studio:advanced" => self.studio_advanced = !self.studio_advanced,
            _ => { crate::presentation::toggle(&mut self.section_expanded, key); }
        }
        self.persist_layout();
    }

    /// Force a section open (command palette / active reveal).
    pub(crate) fn open_section(&mut self, key: &str) {
        match key {
            "press:open" => self.press_open = true,
            "studio:advanced" => self.studio_advanced = true,
            _ => crate::presentation::open(&mut self.section_expanded, key),
        }
        self.persist_layout();
    }

    /// Workspace presets (UI_SPEC 2.2): Writing = manuscript + explorer,
    /// no inspector; Planning = plot board + both panels;
    /// Research = knowledge base + both panels.
    pub(crate) fn apply_preset(&mut self, preset: &str) {
        self.preset = preset.to_string();
        match preset {
            "writing" => {
                self.module = Module::Manuscript;
                self.show_explorer = true;
                self.show_inspector = false;
            }
            "planning" => {
                self.module = Module::Plot;
                self.show_explorer = true;
                self.show_inspector = true;
            }
            "research" => {
                self.module = Module::Knowledge;
                self.show_explorer = true;
                self.show_inspector = true;
            }
            _ => {}
        }
        self.status_msg = format!("工作区预设：{preset}");
        self.persist_layout();
    }
}

impl NovelStudio {
    pub(crate) fn binding_for(&self, command: &str) -> String {
        effective_keybindings(&self.keybindings)
            .into_iter()
            .find(|(c, _, _)| c == command)
            .map(|(_, _, b)| b)
            .unwrap_or_default()
    }

    pub(crate) fn restic_config(&self) -> tools::ResticConfig {
        tools::ResticConfig {
            repo: self.restic_repo.clone(),
            password_file: self.restic_pwfile.clone(),
        }
    }
}

impl NovelStudio {
    pub(crate) fn refresh_git_log(&mut self) {
        if let Some(p) = &self.project {
            self.git_log = tools::git_log(&p.dir, 20).unwrap_or_default();
        }
    }
}

impl NovelStudio {
    pub(crate) fn workspace(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        match self.module {
            Module::Dashboard => self.view_dashboard(t, cx).into_any_element(),
            Module::Manuscript => self.view_manuscript(t, cx).into_any_element(),
            Module::Characters => self.view_characters(t, cx).into_any_element(),
            Module::World => self.view_world(t, cx).into_any_element(),
            Module::Plot => self.view_plot(t, cx).into_any_element(),
            Module::Timeline => self.view_timeline(t, cx).into_any_element(),
            Module::Knowledge => self.view_knowledge(t, cx).into_any_element(),
            Module::Ai => self.view_ai(t, cx).into_any_element(),
            Module::Workbench => self.view_workbench(t, cx).into_any_element(),
            Module::Professional => self.view_professional(t, cx).into_any_element(),
            Module::Settings => self.view_settings(t, cx).into_any_element(),
        }
    }

    pub(crate) fn empty_project(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(empty_state(t, cx, "no-project", |this, _, _| {
                this.module = Module::Dashboard;
                this.show_explorer = true;
                this.status_msg = "在左侧填项目名，点「新建项目」即可开始".into();
            }))
    }
}

impl Render for NovelStudio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // S7 frame stats: render-to-render interval feeds the
        // Auto perf tier downgrade (logic in nocturne::FrameStats).
        let now = std::time::Instant::now();
        if let Some(prev) = self.last_frame {
            let ms = now.duration_since(prev).as_secs_f32() * 1000.0;
            if ms < 1000.0 {
                let auto = crate::nocturne::PerfTier::from_id(&self.nocturne.perf)
                    == crate::nocturne::PerfTier::Auto;
                if let Some(msg) = self.frame_stats.record(ms, auto) {
                    self.status_msg = msg;
                }
            }
        }
        self.last_frame = Some(now);
        // v2.0.0: whole-UI font scale + density + background jobs.
        crate::theme::set_ui_scale(self.a11y.ui_scale);
        crate::theme::set_density(self.density);
        crate::theme::set_texture(self.texture, self.a11y.high_contrast);
        window.set_rem_size(px(16.0 * self.a11y.ui_scale.clamp(0.8, 2.0)));
        self.poll_job();
        self.toasts.prune(store::now_secs_pub());
        let t = self.tokens(window);
        let width = window.viewport_size().width.as_f32();
        // Responsive rules (UI_SPEC 7): inspector collapses below 1100,
        // explorer collapses below 800; user toggles still apply above that.
        let show_explorer = self.show_explorer && width >= 800.0;
        let show_inspector = self.show_inspector && width >= 1100.0;
        if self.focus_mode {
            // Focus mode: hide Activity Bar / Explorer / Inspector / tabs,
            // manuscript only, centered. Esc or the button exits.
            return div()
                .size_full()
                .relative()
                .flex()
                .flex_col()
                .bg(t.bg_app)
                .text_color(t.text_primary)
                .font_family(font::UI_CJK)
                .track_focus(&self.focus)
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    // v3.1.0: context-menu keyboard control and
                    // in-scene find Enter/Esc, capture phase so
                    // the editor does not also consume them.
                    if this.context_menu.is_some()
                        && this.context_menu_key(&event.keystroke.key, window, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if this.find_open
                        && this.find_input.read(cx).focus_handle(cx).is_focused(window)
                    {
                        match event.keystroke.key.as_str() {
                            "enter" => {
                                let dir = if event.keystroke.modifiers.shift { -1 } else { 1 };
                                this.find_jump(dir, cx);
                                cx.stop_propagation();
                            }
                            "escape" => {
                                this.close_find(window, cx);
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    }
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    let ks = &event.keystroke;
                    if this.context_menu.is_some() || this.find_open {
                        // Esc already handled in capture phase.
                    } else if ks.key == "escape"
                        || pressed_binding(ks) == this.binding_for("focus")
                    {
                        this.focus_mode = false;
                        cx.notify();
                    }
                }))
                .child(
                    div().flex().items_center().gap(px(space::S3))
                        .px(px(space::S4)).py(px(space::S2))
                        .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                            .child(format!("专注模式 Focus — Esc 或 {} 退出", self.binding_for("focus"))))
                        .child(btn(&t, "exit-focus", "退出专注", false).on_click(cx.listener(
                            |this, _, _, cx| { this.focus_mode = false; cx.notify(); },
                        ))),
                )
                // v1.3.0 Focus: paper + current line only; the
                // settings bar is folded until asked for.
                .child(div().px(px(space::S4)).child(fold_header(&t, cx,
                    "focus:settings", self.section_open("focus:settings"), None)))
                .when(self.section_open("focus:settings"), |d| {
                    d.child(div().px(px(space::S4)).child(self.focus_settings_bar(&t, cx)))
                })
                .child(if self.writing.focus_show_ref && self.split_mode {
                    div().flex_1().flex().gap(px(space::S3)).px(px(space::S3))
                        .child(div().flex_1().child(self.view_manuscript(&t, cx)))
                        .child(div().w(px(340.0)).child(self.split_pane(&t, cx)))
                        .into_any_element()
                } else {
                    self.view_manuscript(&t, cx).into_any_element()
                })
                .child(self.restore_overlay(&t, cx))
                .child(self.context_menu_overlay(&t, cx));
        }

        let mut main_row = div()
            .flex_1()
            .flex()
            .min_h_0()
            .child(self.activity_bar(&t, cx));
        if show_explorer {
            main_row = main_row.child(self.explorer(&t, cx)).child(
                div()
                    .id("explorer-resize")
                    .w(px(4.0))
                    .h_full()
                    .cursor_col_resize()
                    .hover(|s| s.bg(t.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.dragging = Some(DragKind::Explorer);
                            cx.notify();
                        }),
                    ),
            );
        }
        main_row = main_row.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .bg(t.bg_app)
                .child(self.tab_bar(&t, cx))
                .child(self.workspace(&t, cx)),
        );
        if show_inspector {
            main_row = main_row
                .child(
                    div()
                        .id("inspector-resize")
                        .w(px(4.0))
                        .h_full()
                        .cursor_col_resize()
                        .hover(|s| s.bg(t.accent))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.dragging = Some(DragKind::Inspector);
                                cx.notify();
                            }),
                        ),
                )
                .child(self.inspector(&t, cx));
        }

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(t.bg_app)
            .text_color(t.text_primary)
            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
            .font_family(font::UI_CJK)
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    // v3.1.0: context-menu keyboard control and
                    // in-scene find Enter/Esc, capture phase so
                    // the editor does not also consume them.
                    if this.context_menu.is_some()
                        && this.context_menu_key(&event.keystroke.key, window, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if this.find_open
                        && this.find_input.read(cx).focus_handle(cx).is_focused(window)
                    {
                        match event.keystroke.key.as_str() {
                            "enter" => {
                                let dir = if event.keystroke.modifiers.shift { -1 } else { 1 };
                                this.find_jump(dir, cx);
                                cx.stop_propagation();
                            }
                            "escape" => {
                                this.close_find(window, cx);
                                cx.stop_propagation();
                            }
                            _ => {}
                        }
                    }
                }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let ks = &event.keystroke;
                let pressed = pressed_binding(ks);
                // Configurable keybindings (v0.5.0, Settings 可改，存 layout.json)
                if pressed == this.binding_for("focus") {
                    this.enter_focus();
                    cx.notify();
                } else if pressed == this.binding_for("explorer") {
                    this.show_explorer = !this.show_explorer;
                    this.persist_layout();
                    cx.notify();
                } else if pressed == this.binding_for("inspector") {
                    this.show_inspector = !this.show_inspector;
                    this.persist_layout();
                    cx.notify();
                } else if pressed == this.binding_for("palette")
                    || pressed == this.binding_for("search")
                {
                    this.palette_open = !this.palette_open;
                    cx.notify();
                } else if pressed == this.binding_for("save") {
                    this.flush_pending();
                    if let (Some(sid), Some(p)) =
                        (this.sel_scene.clone(), this.project.as_mut())
                    {
                        let _ = p.snapshot_scene(&sid, "zh", "保存快捷键快照");
                    }
                    this.save_status = "Saved 已保存".into();
                    this.status_msg = "已保存（防抖自动保存 + 原子写盘）".into();
                    cx.notify();
                } else if pressed == this.binding_for("settings") {
                    this.module = Module::Settings;
                    cx.notify();
                } else if pressed == this.binding_for("help") {
                    this.help_open = !this.help_open;
                    cx.notify();
                } else if pressed == this.binding_for("find") {
                    // v3.1.0 in-scene find (editor capture also
                    // handles it; this covers other pages).
                    this.module = Module::Manuscript;
                    this.open_find("zh", window, cx);
                } else if !this.palette_open && !this.help_open
                    && matches!(this.module,
                        Module::Characters | Module::World | Module::Plot)
                    && (ks.key == "tab"
                        || (ks.modifiers.alt
                            && matches!(ks.key.as_str(),
                                "left" | "right" | "up" | "down")))
                {
                    // v2.0.0 graph keyboard (Tab cycle, Alt+arrows
                    // nudge). Plain arrows/IME keys untouched.
                    let (which, ids): (&str, Vec<String>) = match this.module {
                        Module::Characters => ("characters", this.project.as_ref()
                            .map(|p| p.characters().into_iter().map(|c| c.id).collect())
                            .unwrap_or_default()),
                        Module::World => ("world", this.project.as_ref()
                            .map(|p| p.world_entries().into_iter().map(|e| e.id).collect())
                            .unwrap_or_default()),
                        _ => ("plot", this.project.as_ref()
                            .map(|p| p.all_scenes().into_iter().map(|s| s.id).collect())
                            .unwrap_or_default()),
                    };
                    if this.graph_keyboard(which, &ids, &ks.key,
                                           ks.modifiers.shift, ks.modifiers.alt) {
                        cx.notify();
                    }
                } else if ks.modifiers.alt && ks.key == "left" {
                    this.nav_back(window, cx);
                } else if ks.modifiers.alt && ks.key == "right" {
                    this.nav_forward(window, cx);
                } else if ks.modifiers.control && !ks.modifiers.shift && !ks.modifiers.alt
                    && this.module == Module::Professional && this.pro.tab == 1
                    && ks.key.len() == 1
                    && crate::store::ElementKind::from_ctrl_digit(
                        ks.key.chars().next().unwrap()).is_some()
                {
                    // R-22: Ctrl+1..6 switches screenplay element
                    // (takes precedence over module switching here).
                    this.pro.element_kind = crate::store::ElementKind::from_ctrl_digit(
                        ks.key.chars().next().unwrap()).unwrap();
                    cx.notify();
                } else if ks.modifiers.control && !ks.modifiers.shift && !ks.modifiers.alt {
                    let module = Module::from_shortcut_key(ks.key.as_str());
                    if let Some(m) = module {
                        this.module = m;
                        cx.notify();
                    }
                } else if ks.key == "space" && !ks.modifiers.control
                    && !ks.modifiers.alt && !ks.modifiers.platform
                    && this.module == Module::Dashboard
                    && !this.palette_open && !this.help_open
                    && this.context_menu.is_none() && !this.find_open
                    && this.sup.proj_sel.is_some()
                    && !this.sup.inbox_title.read(cx).focus_handle(cx).is_focused(window)
                    && !this.sup.inbox_body.read(cx).focus_handle(cx).is_focused(window)
                    && !this.sup.proj_query.read(cx).focus_handle(cx).is_focused(window)
                {
                    // v4.1.0 space quick preview (canvas selection
                    // only; input focus keeps space for typing/IME).
                    this.sup.proj_preview = !this.sup.proj_preview;
                    cx.notify();
                } else if ks.key == "escape" {
                    this.context_menu = None;
                    this.find_open = false;
                    this.palette_open = false;
                    this.help_open = false;
                    this.sup.proj_preview = false;
                    this.confirm_delete = None;
                    this.confirm_restore = None;
                    this.confirm_git_restore = None;
                    this.pro.confirm_fix = None;
                    this.pro.confirm_convert.clear();
                    cx.notify();
                }
                let _ = window;
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.writing.split_dragging {
                    let size = window.viewport_size();
                    let frac = if this.writing.split_vertical {
                        event.position.y.as_f32() / size.height.as_f32().max(1.0)
                    } else {
                        event.position.x.as_f32() / size.width.as_f32().max(1.0)
                    };
                    this.writing.split_ratio = frac.clamp(0.2, 0.8);
                    cx.notify();
                }
                if this.graph_drag_move(event.position.x.as_f32(),
                                        event.position.y.as_f32())
                    || this.graph_pan_move(event.position.x.as_f32(),
                                           event.position.y.as_f32()) {
                    cx.notify();
                }
                if let Some(drag) = &mut this.freeform_drag {
                    let pos = drag.update((event.position.x.as_f32(),
                                           event.position.y.as_f32()));
                    let id = drag.id.clone();
                    if let Some(layout) = this.writing.freeform.as_mut() {
                        layout.set_pos(&id, pos.0, pos.1);
                    }
                    cx.notify();
                }
                if let Some((lx, ly)) = this.sup.mat_pan_last {
                    let (x, y) = (event.position.x.as_f32(),
                                  event.position.y.as_f32());
                    this.sup.mat_viewport.pan_by(x - lx, y - ly);
                    this.sup.mat_pan_last = Some((x, y));
                    cx.notify();
                }
                if let Some((lx, ly)) = this.sup.journey_pan_last {
                    let (x, y) = (event.position.x.as_f32(),
                                  event.position.y.as_f32());
                    this.sup.journey_viewport.pan_by(x - lx, y - ly);
                    this.sup.journey_pan_last = Some((x, y));
                    cx.notify();
                }
                if let Some((lx, ly)) = this.sup.beat_pan_last {
                    let (x, y) = (event.position.x.as_f32(),
                                  event.position.y.as_f32());
                    this.sup.beat_viewport.pan_by(x - lx, y - ly);
                    this.sup.beat_pan_last = Some((x, y));
                    cx.notify();
                }
                if let Some(kind) = this.dragging {
                    let x = event.position.x.as_f32();
                    let w = window.viewport_size().width.as_f32();
                    match kind {
                        DragKind::Explorer => {
                            this.explorer_w = (x - layout::ACTIVITY_BAR_W).clamp(160.0, 420.0);
                        }
                        DragKind::Inspector => {
                            this.inspector_w = (w - x).clamp(200.0, 460.0);
                        }
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    // v3.1.0: text drag released outside the
                    // editor still lands (no-op if already done).
                    if this.text_drag.is_some() {
                        this.editor_mouse_up(event, window, cx);
                    }
                    if this.writing.split_dragging {
                        this.writing.split_dragging = false;
                        this.persist_layout();
                    }
                    if this.graph_drag_end() {
                        cx.notify();
                    }
                    this.graph_pan_end();
                    if this.freeform_drag.take().is_some_and(|d| d.moved) {
                        this.status_msg =
                            "卡片已移动（暂存，点「提交布局」才写回顺序）".into();
                        cx.notify();
                    }
                    this.sup.beat_pan_last = None;
                    if this.sup.mat_drag.take().is_some() {
                        this.persist_layout();
                    }
                    this.sup.mat_pan_last = None;
                    if this.sup.proj_drag.take().is_some() {
                        this.persist_layout();
                    }
                    this.sup.proj_pan_last = None;
                    this.sup.journey_pan_last = None;
                    if this.dragging.take().is_some() {
                        this.persist_layout();
                        cx.notify();
                    }
                }),
            )
            .child(main_row)
            .child(self.status_bar(&t, cx))
            .child(self.toast_overlay(&t, cx))
            .child(self.palette_overlay(&t, cx))
            .child(self.help_overlay(&t, cx))
            .child(self.lock_overlay(&t, cx))
            .child(self.confirm_overlay(&t, cx))
            .child(self.restore_overlay(&t, cx))
            .child(self.context_menu_overlay(&t, cx))
    }
}

