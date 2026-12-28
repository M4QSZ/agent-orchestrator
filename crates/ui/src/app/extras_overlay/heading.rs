use super::*;

impl AgentCockpitApp {
    pub(super) fn modal_heading(&self, modal: ActiveModal) -> (LucideIconName, String) {
        let lang = self.ui_language;
        match modal {
            ActiveModal::Bridges => (
                LucideIconName::Plug,
                bridges_header_title(lang).into(),
            ),
            ActiveModal::Skills => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Skills", "Skills").into(),
            ),
            ActiveModal::Models => (
                LucideIconName::SlidersHorizontal,
                crate::i18n::tr(lang, "Custom Models", "Modelos personalizados").into(),
            ),
            ActiveModal::Changes => (
                LucideIconName::FileText,
                crate::i18n::tr(lang, "Code Changes (Diff)", "Cambios en el Código (Diff)").into(),
            ),
            ActiveModal::Accounts => (
                LucideIconName::LogIn,
                crate::i18n::tr(lang, "Accounts & Sign-In", "Cuentas e Inicio de Sesión").into(),
            ),
            ActiveModal::Quotas => (
                LucideIconName::Zap,
                crate::i18n::tr(lang, "Live Quotas", "Cuotas en vivo").into(),
            ),
            ActiveModal::Usage => (
                LucideIconName::Flame,
                crate::i18n::tr(lang, "Usage & Stats", "Uso y estadísticas").into(),
            ),
            ActiveModal::Colab => (
                LucideIconName::Sparkles,
                "Google Colab GPU".into(),
            ),
            ActiveModal::Benchmarks => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Benchmarks & Comparison", "Benchmarks y Comparativa Real").into(),
            ),
            ActiveModal::Commands => (
                LucideIconName::SquareTerminal,
                crate::i18n::tr(lang, "Command Queue", "Cola de comandos").into(),
            ),
            ActiveModal::RemotePairing => (
                LucideIconName::Monitor,
                crate::i18n::tr(lang, "Devices & QR", "Equipos y QR").into(),
            ),
            ActiveModal::ImportHistory => (
                LucideIconName::Clock,
                crate::i18n::tr(lang, "Import Existing Chats", "Traer conversaciones existentes").into(),
            ),
            ActiveModal::BugReport => (
                LucideIconName::Bug,
                crate::i18n::tr(lang, "Bug Detector (0 tokens)", "Detector de bugs (sin tokens)").into(),
            ),
            ActiveModal::QuickSearch => (
                LucideIconName::Search,
                crate::i18n::tr(lang, "Global Chat Search", "Búsqueda global en chats").into(),
            ),
            ActiveModal::CommandPalette => (
                LucideIconName::Search,
                crate::i18n::tr(lang, "Command Palette", "Paleta de comandos").into(),
            ),
            ActiveModal::Onboarding => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Getting Started", "Asistente inicial").into(),
            ),
            ActiveModal::Accessibility => (
                LucideIconName::Eye,
                crate::i18n::tr(lang, "Accessibility", "Accesibilidad").into(),
            ),
            ActiveModal::ComputerControl => (
                LucideIconName::Monitor,
                crate::i18n::tr(
                    lang,
                    "Dive In Mode · Cursor, Voice & Browser",
                    "Modo Dive In · Cursor, Voz y Navegador",
                )
                .into(),
            ),
            ActiveModal::CockpitSuite => (
                LucideIconName::Zap,
                crate::i18n::tr(
                    lang,
                    "Cockpit Suite · Live View",
                    "Cockpit Suite · Vista en Vivo",
                )
                .into(),
            ),
            ActiveModal::Vpn => (
                if self.vpn_info.state.is_protected() {
                    LucideIconName::ShieldCheck
                } else {
                    LucideIconName::ShieldOff
                },
                crate::i18n::tr(
                    lang,
                    "Proton VPN · Per-CLI Routing",
                    "Proton VPN · Enrutado por CLI",
                )
                .into(),
            ),
            ActiveModal::Appearance => (
                LucideIconName::Palette,
                crate::i18n::tr(lang, "Appearance", "Apariencia").into(),
            ),
            ActiveModal::Profile => (
                LucideIconName::User,
                if self.profile_section == ProfileSection::PrivacyApp {
                    crate::i18n::tr(lang, "Preferences & privacy", "Preferencias y privacidad")
                } else {
                    crate::i18n::tr(lang, "Profile & cloud", "Perfil y nube")
                }.into(),
            ),
            ActiveModal::GitPublish => (
                LucideIconName::FileText,
                crate::i18n::tr(lang, "Git Publish · Commit, Push & PR", "Git Publish · Commit, Push y PR").into(),
            ),
            ActiveModal::TriageInbox => (
                LucideIconName::List,
                crate::i18n::tr(lang, "Triage Inbox (Active Chats)", "Bandeja Triage (Chats activos)").into(),
            ),
            ActiveModal::Presets => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "1-Click Presets (Pro & Simple)", "Presets 1-clic (Pro y Modo Simple)").into(),
            ),
            ActiveModal::BlindCompare => (
                LucideIconName::Zap,
                crate::i18n::tr(lang, "Blind A/B Compare + Synthesis", "Comparativa A/B ciega + Síntesis").into(),
            ),
            ActiveModal::LiveVoice => (
                LucideIconName::Mic,
                crate::i18n::tr(lang, "Live Voice (Gemini Live · BYOK)", "Voz en Vivo (Gemini Live · BYOK)").into(),
            ),
            ActiveModal::Projects => (
                LucideIconName::FolderOpen,
                crate::i18n::tr(lang, "Projects & Rules", "Proyectos y reglas").into(),
            ),
            ActiveModal::Spaces => (
                LucideIconName::SlidersHorizontal,
                crate::i18n::tr(lang, "Modes & Spaces", "Modos y espacios").into(),
            ),
            ActiveModal::ProjectSettings => {
                let dir = self.current_modal_project_dir();
                let pname = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| dir.display().to_string());
                (
                    LucideIconName::SlidersHorizontal,
                    format!(
                        "{pname} · {}",
                        crate::i18n::tr(lang, "Project Settings", "Ajustes del proyecto")
                    ),
                )
            }
            ActiveModal::AssistantBot => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Personal assistant", "Asistente personal").into(),
            ),
            ActiveModal::WhatsNew => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Updates & what's new", "Actualizaciones y novedades").into(),
            ),
            ActiveModal::ChatRules => (
                LucideIconName::Pin,
                crate::i18n::tr(lang, "Chat rules", "Reglas del chat").into(),
            ),
            ActiveModal::Drafts => (
                LucideIconName::Pencil,
                format!("{} ({})", crate::i18n::tr(lang, "Drafts", "Borradores"), self.draft_count()),
            ),
            ActiveModal::StarredOutputs => (
                LucideIconName::Sparkles,
                crate::i18n::tr(lang, "Starred outputs", "Outputs favoritos").into(),
            ),
            ActiveModal::TodoList => (
                LucideIconName::Check,
                crate::i18n::tr(lang, "To-Do List", "Lista de Tareas").into(),
            ),
            ActiveModal::Trash => (
                LucideIconName::Close,
                crate::i18n::tr(lang, "Trash", "Papelera").into(),
            ),
            ActiveModal::GameMode => (
                LucideIconName::Monitor,
                crate::i18n::tr(lang, "Game Mode · Remote AI", "Modo Juego · IA remota").into(),
            ),
            ActiveModal::HelpShortcuts => (
                LucideIconName::Wrench,
                crate::i18n::tr(lang, "Help & shortcuts", "Ayuda y atajos").into(),
            ),
        }
    }
}
