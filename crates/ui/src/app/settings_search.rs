//! Bilingual (ES/EN) fuzzy & synonym search for the Settings navigation rail.

use super::*;

#[derive(Clone, Copy)]
pub(in crate::app) struct SettingsSearchItem {
    pub id: &'static str,
    pub modal: Option<ActiveModal>,
    pub icon: LucideIconName,
    pub title_en: &'static str,
    pub title_es: &'static str,
    pub group_en: &'static str,
    pub group_es: &'static str,
    pub keywords: &'static str,
}

pub(in crate::app) const SETTINGS_SEARCH_ITEMS: &[SettingsSearchItem] = &[
    SettingsSearchItem {
        id: "opt-profile",
        modal: Some(ActiveModal::Profile),
        icon: LucideIconName::User,
        title_en: "Profile and cloud",
        title_es: "Perfil y nube",
        group_en: "Account",
        group_es: "Cuenta",
        keywords: "perfil profile nube cloud avatar foto photo imagen nombre name correo email correo electronico sesion session login logout cerrar sesion sincronizar sync supabase cuenta account",
    },
    SettingsSearchItem {
        id: "opt-privacy",
        modal: Some(ActiveModal::Profile),
        icon: LucideIconName::ShieldCheck,
        title_en: "Preferences & privacy",
        title_es: "Preferencias y privacidad",
        group_en: "Account",
        group_es: "Cuenta",
        keywords: "preferencias preferences privacidad privacy sonido sound audio volumen volume alerta alert notificacion notification enter tecla key enviar send paralelo parallel confirmar confirm eliminar delete telemetria telemetry",
    },
    SettingsSearchItem {
        id: "opt-ai-accounts",
        modal: Some(ActiveModal::Accounts),
        icon: LucideIconName::Bot,
        title_en: "AI Accounts",
        title_es: "Cuentas IA",
        group_en: "Account",
        group_es: "Cuenta",
        keywords: "cuentas accounts ia ai claude codex openai anthropic gemini antigravity opencode copilot github openrouter byok api key clave token iniciar sesion login sign in oauth perfiles profiles",
    },
    SettingsSearchItem {
        id: "opt-quotas",
        modal: Some(ActiveModal::Quotas),
        icon: LucideIconName::Zap,
        title_en: "Quotas",
        title_es: "Cuotas",
        group_en: "Account",
        group_es: "Cuenta",
        keywords: "cuotas quotas limites limits 5h 7d rate limit consumo capacidad capacity saldo balance plan suscripcion subscription",
    },
    SettingsSearchItem {
        id: "opt-usage",
        modal: Some(ActiveModal::Usage),
        icon: LucideIconName::Gauge,
        title_en: "Usage & stats",
        title_es: "Uso y estadísticas",
        group_en: "Account",
        group_es: "Cuenta",
        keywords: "uso usage estadisticas stats metricas metrics tokens gasto spend costo cost ahorro savings cache tendencias trends historial history",
    },
    SettingsSearchItem {
        id: "opt-devices-qr",
        modal: Some(ActiveModal::RemotePairing),
        icon: LucideIconName::Smartphone,
        title_en: "Devices & QR",
        title_es: "Equipos y QR",
        group_en: "Account",
        group_es: "Cuenta",
        keywords: "equipos devices qr celular movil phone telefono android ios iphone tablet remoto remote wifi lan relay emparejar pair vincular link otro pc computadora ordenador",
    },
    SettingsSearchItem {
        id: "opt-bridges",
        modal: Some(ActiveModal::Bridges),
        icon: LucideIconName::Plug,
        title_en: "Connections & MCP",
        title_es: "Conexiones y MCP",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "conexiones connections mcp puentes bridges integraciones integrations plugins herramientas tools gmail google drive docs excel word powerpoint canva figma notion blender roblox unity godot supabase github chrome code mode lean",
    },
    SettingsSearchItem {
        id: "opt-skills",
        modal: Some(ActiveModal::Skills),
        icon: LucideIconName::Sparkles,
        title_en: "Skills & commands",
        title_es: "Skills y comandos",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "skills habilidades comandos commands slash prompts instrucciones plantillas templates markdown md importar import crear create",
    },
    SettingsSearchItem {
        id: "opt-models",
        modal: Some(ActiveModal::Models),
        icon: LucideIconName::SlidersHorizontal,
        title_en: "Custom models",
        title_es: "Modelos personalizados",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "modelos models personalizados custom catalogo catalog llm ollama lmstudio local endpoint proveedor provider descubrir discover",
    },
    SettingsSearchItem {
        id: "opt-presets",
        modal: Some(ActiveModal::Presets),
        icon: LucideIconName::Sparkles,
        title_en: "Presets",
        title_es: "Presets",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "presets perfiles profiles modos modes rapido quick simple pro configuracion rapida 1-click",
    },
    SettingsSearchItem {
        id: "opt-assistant-bot",
        modal: Some(ActiveModal::AssistantBot),
        icon: LucideIconName::Bot,
        title_en: "Assistants & Pets",
        title_es: "Asistentes y Pets",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "asistente assistant asistentes pets pet mascota mascotas bot personalidad persona nombre avatar personaje character",
    },
    SettingsSearchItem {
        id: "opt-live-voice",
        modal: Some(ActiveModal::LiveVoice),
        icon: LucideIconName::Mic,
        title_en: "Live Voice",
        title_es: "Voz en Vivo",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "voz voice live microfono mic hablar speak dictado dictation audio gemini live ptt push to talk eco echo vision pantalla",
    },
    SettingsSearchItem {
        id: "opt-computer-control",
        modal: Some(ActiveModal::ComputerControl),
        icon: LucideIconName::Monitor,
        title_en: "Computer Control",
        title_es: "Control del PC",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "control pc computer pantalla screen mouse raton cursor teclado keyboard navegador browser dom chrome webview permisos permissions kill switch",
    },
    SettingsSearchItem {
        id: "opt-cockpit-suite",
        modal: Some(ActiveModal::CockpitSuite),
        icon: LucideIconName::Zap,
        title_en: "Cockpit Suite",
        title_es: "Cockpit Suite",
        group_en: "AI & tools",
        group_es: "IA y herramientas",
        keywords: "cockpit suite inertia cluster orbit kepler live window ventana en vivo animacion paso a paso gpu reposo ipc 3d",
    },
    SettingsSearchItem {
        id: "opt-spaces-modes",
        modal: Some(ActiveModal::Spaces),
        icon: LucideIconName::Folder,
        title_en: "Modes & Spaces",
        title_es: "Modos y espacios",
        group_en: "Workspace",
        group_es: "Espacio de trabajo",
        keywords: "modos modes espacios spaces workspace trabajo codigo code negocio business estudio organizar",
    },
    SettingsSearchItem {
        id: "opt-projects",
        modal: Some(ActiveModal::Projects),
        icon: LucideIconName::Folder,
        title_en: "Projects & rules",
        title_es: "Proyectos y reglas",
        group_en: "Workspace",
        group_es: "Espacio de trabajo",
        keywords: "proyectos projects reglas rules carpetas folders repo repositorio permisos permissions esfuerzo effort caveman hooks verificacion stop-gate defaults",
    },
    SettingsSearchItem {
        id: "opt-triage",
        modal: Some(ActiveModal::TriageInbox),
        icon: LucideIconName::List,
        title_en: "Triage Inbox",
        title_es: "Bandeja Triage",
        group_en: "Workspace",
        group_es: "Espacio de trabajo",
        keywords: "triage bandeja inbox chats activos pendientes aprobacion approval revisar review",
    },
    SettingsSearchItem {
        id: "opt-import-chats",
        modal: Some(ActiveModal::ImportHistory),
        icon: LucideIconName::Clock,
        title_en: "Import chats",
        title_es: "Importar chats",
        group_en: "Workspace",
        group_es: "Espacio de trabajo",
        keywords: "importar import chats conversaciones historial history traer migrar migrate claude codex",
    },
    SettingsSearchItem {
        id: "opt-benchmarks",
        modal: Some(ActiveModal::Benchmarks),
        icon: LucideIconName::Zap,
        title_en: "Benchmarks",
        title_es: "Benchmarks",
        group_en: "Diagnostics",
        group_es: "Diagnóstico",
        keywords: "benchmarks comparativa compare pruebas tests velocidad speed calidad quality modelos ranking",
    },
    SettingsSearchItem {
        id: "opt-bug-report",
        modal: Some(ActiveModal::BugReport),
        icon: LucideIconName::Bug,
        title_en: "Bug detector",
        title_es: "Detector de bugs",
        group_en: "Diagnostics",
        group_es: "Diagnóstico",
        keywords: "bug bugs error errores fallo crash diagnostico diagnostics logs reporte report",
    },
    SettingsSearchItem {
        id: "opt-cmd-queue",
        modal: Some(ActiveModal::Commands),
        icon: LucideIconName::SquareTerminal,
        title_en: "Command queue",
        title_es: "Cola de comandos",
        group_en: "Diagnostics",
        group_es: "Diagnóstico",
        keywords: "cola queue comandos commands terminal procesos processes ejecucion running",
    },
    SettingsSearchItem {
        id: "opt-appearance-quick",
        modal: Some(ActiveModal::Appearance),
        icon: LucideIconName::Palette,
        title_en: "Appearance",
        title_es: "Apariencia",
        group_en: "System",
        group_es: "Sistema",
        keywords: "apariencia appearance tema theme colores colors oscuro dark claro light vidrio glass cristal blur fondo wallpaper imagen idioma language espanol ingles fullscreen pantalla completa monocromatico alto contraste amarilla yellow calida warm filtro filter noche night azul blue ojos eyes",
    },
    SettingsSearchItem {
        id: "opt-accessibility",
        modal: Some(ActiveModal::Accessibility),
        icon: LucideIconName::Eye,
        title_en: "Accessibility",
        title_es: "Accesibilidad",
        group_en: "System",
        group_es: "Sistema",
        keywords: "accesibilidad accessibility texto text fuente font tamano size zoom escala scale animaciones motion lector screen reader contraste contrast",
    },
    SettingsSearchItem {
        id: "opt-updates",
        modal: Some(ActiveModal::WhatsNew),
        icon: LucideIconName::Sparkles,
        title_en: "Updates & what's new",
        title_es: "Actualizaciones y novedades",
        group_en: "System",
        group_es: "Sistema",
        keywords: "actualizaciones updates novedades whats new version changelog release descargar download",
    },
    SettingsSearchItem {
        id: "opt-vpn-top",
        modal: Some(ActiveModal::Vpn),
        icon: LucideIconName::Shield,
        title_en: "VPN",
        title_es: "VPN",
        group_en: "System",
        group_es: "Sistema",
        keywords: "vpn wireguard proton tunel tunnel red network ip privacidad proxy guard",
    },
    SettingsSearchItem {
        id: "opt-game-mode",
        modal: Some(ActiveModal::GameMode),
        icon: LucideIconName::Monitor,
        title_en: "Game Mode · remote AI",
        title_es: "Modo Juego · IA remota",
        group_en: "System",
        group_es: "Sistema",
        keywords: "juego game mode offload remoto remote gpu cpu ahorrar recursos",
    },
    SettingsSearchItem {
        id: "opt-onboarding",
        modal: Some(ActiveModal::Onboarding),
        icon: LucideIconName::Sparkles,
        title_en: "Setup wizard",
        title_es: "Asistente inicial",
        group_en: "Help",
        group_es: "Ayuda",
        keywords: "asistente inicial setup wizard onboarding empezar inicio guia guide tutorial",
    },
    SettingsSearchItem {
        id: "opt-help",
        modal: Some(ActiveModal::HelpShortcuts),
        icon: LucideIconName::Wrench,
        title_en: "Help & shortcuts",
        title_es: "Ayuda y atajos",
        group_en: "Help",
        group_es: "Ayuda",
        keywords: "ayuda help atajos shortcuts teclado keyboard comandos slash soporte support",
    },
];

pub(in crate::app) fn normalize_search_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch.to_ascii_lowercase() {
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        out.push(mapped);
    }
    out
}

fn edit_distance_le_1(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let (al, bl) = (ab.len(), bb.len());
    if al.abs_diff(bl) > 1 {
        return false;
    }
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < al && j < bl {
        if ab[i] == bb[j] {
            i += 1;
            j += 1;
        } else {
            edits += 1;
            if edits > 1 {
                return false;
            }
            if al > bl {
                i += 1;
            } else if bl > al {
                j += 1;
            } else {
                i += 1;
                j += 1;
            }
        }
    }
    edits + (al - i) + (bl - j) <= 1
}

fn token_score(token: &str, title: &str, group: &str, keywords: &str) -> Option<u8> {
    if title.contains(token) {
        return Some(3);
    }
    if group.contains(token) || keywords.contains(token) {
        return Some(2);
    }
    if token.len() >= 4 {
        for word in title.split_whitespace() {
            if edit_distance_le_1(token, word) {
                return Some(2);
            }
        }
        for word in keywords.split_whitespace() {
            if word.starts_with(token) || edit_distance_le_1(token, word) {
                return Some(1);
            }
        }
    }
    None
}

pub(in crate::app) fn search_settings_items(query: &str) -> Vec<&'static SettingsSearchItem> {
    let norm = normalize_search_text(query);
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(u16, usize, &'static SettingsSearchItem)> = Vec::new();
    for (idx, item) in SETTINGS_SEARCH_ITEMS.iter().enumerate() {
        let title = format!(
            "{} {}",
            normalize_search_text(item.title_en),
            normalize_search_text(item.title_es)
        );
        let group = format!(
            "{} {}",
            normalize_search_text(item.group_en),
            normalize_search_text(item.group_es)
        );
        let mut total = 0u16;
        let mut all_match = true;
        for tok in &tokens {
            if let Some(s) = token_score(tok, &title, &group, item.keywords) {
                total += u16::from(s);
            } else {
                all_match = false;
                break;
            }
        }
        if all_match {
            scored.push((total, idx, item));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, item)| item).collect()
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_settings_search_item(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal_standalone = false;
        self.compact_modal_menu_open = false;
        match id {
            "opt-profile" => {
                if self.active_modal != Some(ActiveModal::Profile) {
                    self.open_profile_modal(window, cx);
                }
                self.profile_section = ProfileSection::Identity;
            }
            "opt-privacy" => {
                if self.active_modal != Some(ActiveModal::Profile) {
                    self.open_profile_modal(window, cx);
                }
                self.profile_section = ProfileSection::PrivacyApp;
            }
            "opt-ai-accounts" => {
                self.active_modal = Some(ActiveModal::Accounts);
                self.refresh_all_accounts_telemetry(cx);
            }
            "opt-quotas" => {
                self.active_modal = Some(ActiveModal::Quotas);
                self.refresh_all_accounts_telemetry(cx);
            }
            "opt-usage" => {
                self.active_modal = Some(ActiveModal::Usage);
                self.refresh_all_accounts_telemetry(cx);
            }
            "opt-devices-qr" => {
                self.open_equipos(remote_view::EquiposTab::Local, cx);
            }
            "opt-game-mode" => {
                self.modal_standalone = false;
                self.active_modal = Some(ActiveModal::GameMode);
            }
            "opt-bridges" => self.active_modal = Some(ActiveModal::Bridges),
            "opt-skills" => {
                self.skills = skills::discover_skills(&self.working_dir);
                self.active_modal = Some(ActiveModal::Skills);
            }
            "opt-models" => self.active_modal = Some(ActiveModal::Models),
            "opt-presets" => self.active_modal = Some(ActiveModal::Presets),
            "opt-assistant-bot" => {
                self.sync_assistant_bot_inputs(window, cx);
                self.active_modal = Some(ActiveModal::AssistantBot);
            }
            "opt-live-voice" => self.open_live_voice_modal(cx),
            "opt-computer-control" => self.open_computer_control_modal(window, cx),
            "opt-cockpit-suite" => self.open_cockpit_suite_modal(cx),
            "opt-spaces-modes" => self.open_spaces_modal(window, cx),
            "opt-projects" => self.open_projects_modal(None, window, cx),
            "opt-triage" => self.active_modal = Some(ActiveModal::TriageInbox),
            "opt-import-chats" => self.open_import_history(cx),
            "opt-benchmarks" => self.active_modal = Some(ActiveModal::Benchmarks),
            "opt-bug-report" => self.open_bug_detector(cx),
            "opt-cmd-queue" => self.active_modal = Some(ActiveModal::Commands),
            "opt-appearance-quick" => self.active_modal = Some(ActiveModal::Appearance),
            "opt-accessibility" => self.open_accessibility(),
            "opt-updates" => self.active_modal = Some(ActiveModal::WhatsNew),
            "opt-vpn-top" => self.active_modal = Some(ActiveModal::Vpn),
            "opt-onboarding" => {
                self.onboarding_notice = None;
                self.active_modal = Some(ActiveModal::Onboarding);
                self.refresh_all_accounts_telemetry(cx);
            }
            "opt-help" => {
                self.modal_standalone = false;
                self.active_modal = Some(ActiveModal::HelpShortcuts);
            }
            _ => {}
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilingual_and_synonym_search_matches_expected_views() {
        let top = |q: &str| search_settings_items(q).first().map(|i| i.id);
        assert_eq!(top("vidrio"), Some("opt-appearance-quick"));
        assert_eq!(top("dark theme"), Some("opt-appearance-quick"));
        assert_eq!(top("apariensia"), Some("opt-appearance-quick"));
        assert_eq!(top("sonido"), Some("opt-privacy"));
        assert_eq!(top("sound"), Some("opt-privacy"));
        assert_eq!(top("gmail"), Some("opt-bridges"));
        assert_eq!(top("celular"), Some("opt-devices-qr"));
        assert_eq!(top("phone qr"), Some("opt-devices-qr"));
        assert_eq!(top("mascota"), Some("opt-assistant-bot"));
        assert_eq!(top("api key"), Some("opt-ai-accounts"));
        assert_eq!(top("estadísticas"), Some("opt-usage"));
        assert_eq!(top("reglas carpeta"), Some("opt-projects"));
        let suite = search_settings_items("Cockpit Suite");
        assert_eq!(suite.first().map(|i| i.id), Some("opt-cockpit-suite"));
        assert_eq!(suite.first().map(|i| i.group_es), Some("IA y herramientas"));
        assert_eq!(suite.first().map(|i| i.group_en), Some("AI & tools"));
        assert_eq!(top("cluster"), Some("opt-cockpit-suite"));
    }
}
