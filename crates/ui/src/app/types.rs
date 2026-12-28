//! Tipos de estado de UI: modales activos, entradas de depuración, diffs, cuotas y adjuntos.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum ActiveModal {
    Bridges,
    Skills,
    Models,
    #[allow(dead_code)]
    Changes,
    Accounts,
    Quotas,
    Usage,
    Colab,
    Benchmarks,
    ImportHistory,
    BugReport,
    Commands,
    RemotePairing,
    QuickSearch,
    CommandPalette,
    Onboarding,
    Appearance,
    Profile,
    GitPublish,
    TriageInbox,
    Presets,
    BlindCompare,
    LiveVoice,
    Projects,
    ProjectSettings,
    Spaces,
    ChatRules,
    AssistantBot,
    WhatsNew,
    Drafts,
    StarredOutputs,
    TodoList,
    Trash,
    Accessibility,
    ComputerControl,
    CockpitSuite,
    Vpn,
    GameMode,
    HelpShortcuts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum ProfileSection {
    #[default]
    Identity,
    SessionDevices,
    AiAccounts,
    PlanLicense,
    PrivacyApp,
}

#[derive(Debug, Clone)]
pub(in crate::app) struct BugReportEntry {
    #[allow(dead_code)]
    pub(in crate::app) id: usize,
    /// Engine of the turn (None for entries reloaded from disk).
    pub(in crate::app) kind: Option<AgentKind>,
    pub(in crate::app) diag: orchestrator_runtime::diagnostics::Entry,
}

/// State of the "Emparejar dispositivo" screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum PairCheck {
    Idle,
    Checking,
    Problem { reason: String },
    ReadyLan,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum UsageModalTab {
    /// Tab 1: Session breakdown by model.
    #[default]
    Quotas,
    /// Tab 2: Global multi-device savings + period trends & efficiency.
    Savings,
}

impl UsageModalTab {
    pub(in crate::app) const ALL: [Self; 2] = [Self::Quotas, Self::Savings];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::Quotas => crate::i18n::tr(lang, "Session", "Sesión"),
            Self::Savings => crate::i18n::tr(lang, "Savings & Trends", "Ahorro y Tendencias"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum BridgesCategoryFilter {
    #[default]
    All,
    Code3d,
    OfficeWeb,
    Custom,
}

impl BridgesCategoryFilter {
    pub(in crate::app) const ALL: [Self; 4] = [Self::All, Self::Code3d, Self::OfficeWeb, Self::Custom];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::All => crate::i18n::tr(lang, "All", "Todos"),
            Self::Code3d => crate::i18n::tr(lang, "Code & 3D", "Código y 3D"),
            Self::OfficeWeb => crate::i18n::tr(lang, "Office & Web", "Ofimática y Web"),
            Self::Custom => crate::i18n::tr(lang, "Custom", "Personalizados"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum ModelsModalTab {
    #[default]
    Discovered,
    MyModels,
}

impl ModelsModalTab {
    pub(in crate::app) const ALL: [Self; 2] = [Self::Discovered, Self::MyModels];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::Discovered => crate::i18n::tr(lang, "Discovered catalog", "Catálogo descubierto"),
            Self::MyModels => crate::i18n::tr(lang, "My models", "Mis modelos"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum DiveInModalTab {
    #[default]
    CursorVoice,
    BrowserDom,
    SecurityPermissions,
}

impl DiveInModalTab {
    pub(in crate::app) const ALL: [Self; 3] = [
        Self::CursorVoice,
        Self::BrowserDom,
        Self::SecurityPermissions,
    ];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::CursorVoice => crate::i18n::tr(lang, "Cursor & Voice", "Cursor y Voz"),
            Self::BrowserDom => crate::i18n::tr(lang, "Browser DOM", "Navegador DOM"),
            Self::SecurityPermissions => {
                crate::i18n::tr(lang, "Security & Permissions", "Seguridad y Permisos")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum ProjectsModalTab {
    #[default]
    GeneralModel,
    RulesInstructions,
    McpVerification,
}

impl ProjectsModalTab {
    pub(in crate::app) const ALL: [Self; 3] = [
        Self::GeneralModel,
        Self::RulesInstructions,
        Self::McpVerification,
    ];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::GeneralModel => crate::i18n::tr(lang, "General & Model", "General y Modelo"),
            Self::RulesInstructions => {
                crate::i18n::tr(lang, "Rules & Instructions", "Reglas e Instrucciones")
            }
            Self::McpVerification => {
                crate::i18n::tr(lang, "MCP & Verification", "MCP y Verificación")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum BenchmarksModalTab {
    #[default]
    RankingRouter,
    Subagents,
    LiveAndAb,
}

impl BenchmarksModalTab {
    pub(in crate::app) const ALL: [Self; 3] = [
        Self::RankingRouter,
        Self::Subagents,
        Self::LiveAndAb,
    ];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::RankingRouter => crate::i18n::tr(lang, "Ranking & Router", "Ranking y Router"),
            Self::Subagents => crate::i18n::tr(lang, "Subagents by task", "Subagentes por tarea"),
            Self::LiveAndAb => crate::i18n::tr(lang, "Live & A/B", "Pruebas en vivo y A/B"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum BugsModalTab {
    #[default]
    Incidents,
    Diagnostics,
}

impl BugsModalTab {
    pub(in crate::app) const ALL: [Self; 2] = [Self::Incidents, Self::Diagnostics];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::Incidents => crate::i18n::tr(lang, "Incidents", "Incidentes"),
            Self::Diagnostics => crate::i18n::tr(lang, "Diagnostics", "Diagnóstico"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) enum SpacesModalTab {
    #[default]
    Modes,
    Edit,
}

impl SpacesModalTab {
    pub(in crate::app) const ALL: [Self; 2] = [Self::Modes, Self::Edit];

    pub(in crate::app) const fn label(self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self {
            Self::Modes => crate::i18n::tr(lang, "Modes & Spaces", "Modos y Espacios"),
            Self::Edit => crate::i18n::tr(lang, "Edit space", "Editar espacio"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum HistoryFilter {
    All,
    Kind(AgentKind),
}

#[derive(Debug, Clone)]
pub(in crate::app) struct GuardBanner {
    pub(in crate::app) blocked: bool,
    pub(in crate::app) ok: bool,
    pub(in crate::app) text: String,
}

#[derive(Debug, Clone)]
pub(in crate::app) struct WorkspaceEntry {
    pub(in crate::app) rel_path: String,
    pub(in crate::app) is_dir: bool,
}

#[derive(Debug, Clone, Default)]
pub(in crate::app) struct UsageTotals {
    pub(in crate::app) input: u64,
    pub(in crate::app) output: u64,
    pub(in crate::app) cache: u64,
    pub(in crate::app) thinking: u64,
    pub(in crate::app) cost: f64,
    pub(in crate::app) has_cost: bool,
    pub(in crate::app) turns: u32,
}

impl UsageTotals {
    pub(in crate::app) fn total(&self) -> u64 {
        self.input + self.output + self.cache + self.thinking
    }

    pub(in crate::app) fn total_for(&self, kind: AgentKind) -> u64 {
        if kind == AgentKind::CodexCli {
            self.input + self.output
        } else {
            self.total()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum AtItemKind {
    VirtualDiff,
    VirtualErrors,
    VirtualLast,
    File,
    Dir,
    Entity(orchestrator_runtime::predictive::EntityKind),
}

#[derive(Debug, Clone)]
pub(in crate::app) struct AtAutocompleteItem {
    pub(in crate::app) insert_token: String,
    pub(in crate::app) display: String,
    pub(in crate::app) detail: String,
    pub(in crate::app) badge: String,
    pub(in crate::app) kind: AtItemKind,
}

#[derive(Debug, Clone)]
pub(in crate::app) enum AutocompleteKind {
    AtFiles {
        start: usize,
        end: usize,
        selected_ix: usize,
        items: Vec<AtAutocompleteItem>,
    },
    SlashSkills {
        start: usize,
        end: usize,
        selected_ix: usize,
        items: Vec<SkillInfo>,
    },
}

#[derive(Clone, Debug)]
pub(in crate::app) struct ModifiedFileEntry {
    pub(in crate::app) path: String,
    pub(in crate::app) snippet: Option<String>,
}

pub(in crate::app) fn short_file_label(path: &str) -> String {
    let trimmed = path.trim();
    std::path::Path::new(trimmed)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| trimmed.to_string())
}

/// Compacts verbose external directories (e.g. `//?/C:/Users/.../.gemini/antigravity-cli/brain/<uuid>/scratch`)
/// so file cards stay clean and scannable while full paths remain in tooltips/copy.
pub(in crate::app) fn compact_display_dir(dir: &str) -> String {
    let cleaned = dir
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .trim_end_matches('/')
        .to_string();
    let lower = cleaned.to_ascii_lowercase();
    if let Some(pos) = lower.find("/.gemini/antigravity-cli/brain/")
        && let Some(rest) = cleaned.get(pos + "/.gemini/antigravity-cli/brain/".len()..)
    {
        let mut segs = rest.split('/').filter(|s| !s.is_empty());
        let first = segs.next().unwrap_or("");
        let tail: Vec<&str> = segs.collect();
        // Skip long UUID directory segment if followed by subdirs (e.g. `scratch`).
        if first.len() >= 32 && first.contains('-') && !tail.is_empty() {
            return format!("brain/…/{}", tail.join("/"));
        }
        return format!("brain/{rest}");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let home_norm = home
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string();
        if !home_norm.is_empty()
            && let Some(tail) = strip_prefix_case_insensitive(&cleaned, &home_norm)
        {
            let tail = tail.trim_start_matches('/');
            return if tail.is_empty() {
                "~".to_string()
            } else {
                format!("~/{tail}")
            };
        }
    }
    cleaned
}


pub(crate) fn table_copy_key(md: &str) -> gpui::SharedString {
    remote_view::element_key("md-table-copy", md)
}

#[derive(Clone, Debug)]
pub(in crate::app) struct QueuedPrompt {
    pub(in crate::app) text: String,
    pub(in crate::app) attachments: Vec<AttachmentItem>,
    pub(in crate::app) model_kind: AgentKind,
    pub(in crate::app) model_id: String,
    pub(in crate::app) model_label: String,
    pub(in crate::app) effort: Option<&'static str>,
    pub(in crate::app) routing_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub(in crate::app) enum TurnCheckState {
    Running,
    Passed,
    Busy(String),
    Failed(String),
}

pub(in crate::app) struct TurnContext {
    pub(in crate::app) resume_id: Option<String>,
    pub(in crate::app) capsule: Capsule,
    pub(in crate::app) rebase: Option<RebaseReason>,
}

#[derive(Clone, Debug)]
pub(in crate::app) struct ThreadImageItem {
    pub(in crate::app) path: PathBuf,
    pub(in crate::app) label: String,
    pub(in crate::app) from_user: bool,
    pub(in crate::app) size_label: String,
    pub(in crate::app) turn_index: usize,
    pub(in crate::app) turn_number: usize,
    pub(in crate::app) turn_preview: String,
}



#[derive(Debug, Clone)]
pub(in crate::app) struct DiffFileEntry {
    pub(in crate::app) path: String,
    pub(in crate::app) adds: usize,
    pub(in crate::app) dels: usize,
    pub(in crate::app) is_binary: bool,
}

#[derive(Debug, Clone)]
pub(in crate::app) struct ParsedDiffLine {
    pub(in crate::app) line_no: Option<usize>,
    /// 0 = context, 1 = add, 2 = del, 3 = hunk, 4 = meta
    pub(in crate::app) kind: u8,
    pub(in crate::app) text: String,
}

pub(in crate::app) enum AttachmentSource {
    Path(PathBuf),
    ClipboardImage(Vec<u8>),
    ClipboardText(String),
}

/// Payload de arrastre de un hilo de chat en la barra lateral para moverlo entre proyectos.
#[derive(Clone, Debug)]
pub(in crate::app) struct DraggedThread {
    pub(in crate::app) thread_id: ThreadId,
    pub(in crate::app) title: String,
}

/// Payload de arrastre de una carpeta de proyecto para asignarla a una sección.
#[derive(Clone, Debug)]
pub(in crate::app) struct DraggedProjectFolder {
    pub(in crate::app) path: PathBuf,
    pub(in crate::app) name: String,
}

/// Payload de arrastre de una sección de proyectos para reordenarla en la barra lateral.
#[derive(Clone, Debug)]
pub(in crate::app) struct DraggedProjectSection {
    pub(in crate::app) section_id: String,
    pub(in crate::app) name: String,
}
