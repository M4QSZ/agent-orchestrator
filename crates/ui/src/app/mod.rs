//! Interfaz gráfica principal de Cockpit (`AgentCockpitApp`) basada en GPUI.
//!
//! Módulo raíz que coordina las vistas, paneles laterales, modales, compositor,
//! enrutamiento de modelos, eventos del runtime y pruebas unitarias en submódulos cohesivos.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt as _, AppContext as _, ClipboardEntry, ColorExt as _, Context,
    ElementId, Entity, ExternalPaths, Focusable as _, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement, PathPromptOptions, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled, StyledImage as _, Task, Window, div,
    prelude::FluentBuilder as _, px, rgb, rgba,
};
use gpui_kit::assets::IconName as LucideIconName;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::ButtonVariants as _,
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    popover::Popover,
    scroll::{Scrollbar, ScrollbarMode},
    text::{TextView, TextViewState, TextViewStyle},
    v_flex,
};
use orchestrator_core::{
    AgentEvent, AgentId, AgentKind, AgentLaunchSpec, AgentStatus, AnsiParser, PermissionProfile,
    RuntimeEvent, StyledSegment, VpnEvent, VpnGuardPolicy, VpnTunnelInfo,
};
use orchestrator_runtime::{
    OrchestratorHandle, accounts,
    attachments::{self, AttachmentItem},
    bridges::{self, Bridge, CustomBridge},
    compact_context::{self, Capsule, HistoryTurn, RebaseReason},
    diagnostics::{FailureKind, classify_failure, prefer_failure_text},
    history::{self, ImportedConversation},
    models::{self, CustomModel, DiscoveredModel},
    router::{self, BenchmarkRunOutcome, BenchmarkStore, CandidateModelInfo, RoutingDecision},
    skills::{self, SkillInfo},
    voice::{self, VoiceRecorder},
    workspace_state::{
        self, ProjectSection, SavedAttachment, SavedMarathonState, SavedModelSelection,
        SavedModifiedFile, SavedQueuedPrompt, SavedThread, SavedTurn, SavedUsageTotals,
        SavedWorkspaceState,
    },
};

use crate::catalog::{
    ActiveModel, all_models_with_discovered, compact_model_label, effort_label,
    fmt_tokens, fmt_tokens_short,
    kind_accent, kind_short, model_hover_spec, model_hover_tooltip, resolve_active_model,
};
use crate::stream_viewer::render_ansi_lines;
use crate::vpn_badge::VpnBadgeAction;

#[path = "../remote_view/mod.rs"]
mod remote_view;
#[path = "../roblox_explorer_view/mod.rs"]
mod roblox_explorer_view;

mod account_panel;
mod confirm_removal;
mod account_switcher;
mod accounts_actions;
mod activity_rows;
mod approvals_ui;
mod assistant_bot_modal;
mod desktop_pet;
mod attachments_diff;
mod autocomplete;
mod bridges_actions;
mod bug_modal;
mod incident_inbox;
mod bug_modal_entries;
mod changes_panel;
mod changes_panel_diff;
mod changes_review_gate;
mod chat_history;
mod chat_relay_ui;
mod chat_timeline;
mod cloud_privacy_ui;
mod cockpit_button;
mod colab_ui;
mod license_ui;
mod compare_blind;
mod computer_control_modal;
mod modal_cockpit_suite;
mod composer;
mod composer_banners;
mod composer_ghost;
mod composer_popovers;
mod chat_rules;
mod continuity;
mod continuity_live;
mod continuity_queue;
mod copy_extract;
mod copy_popover;
mod dispatch_queue;
mod dispatch_turns;
mod extras_overlay;
mod game_mode_modal;
mod help_shortcuts_modal;
mod vpn_modal;
mod failover_timers;
mod feed_turn_diffs;
mod feed_turn_header;
mod feed_turn_live;
mod feed_turn_subagents;
mod feed_turn_tools;
mod feed_user_turn;
mod git_diff_helpers;
mod git_publish;
mod header;
mod header_panel_menu;
mod helpers_media_os;
mod helpers_text;
mod import_modal;
mod init;
mod init_tasks;
mod init_workspace;
mod live_voice_banner;
mod live_voice_dive_bar;
mod live_voice_settings;
mod live_voice_settings_extras;
mod live_voice_transcript;
mod live_voice_ui;
mod main_chat;
mod media_panel;
mod messages_feed;
mod modals_bridges;
mod modals_catalog;
mod modals_search_palette;
mod model_badges;
mod model_picker;
mod model_picker_browse;
mod model_picker_rows;
mod model_picker_simple;
mod model_picker_simple_stage1;
mod model_picker_simple_stage2;
mod model_picker_stage1;
mod native_browser;
mod onboarding_modal;
mod drafts;
mod persistence;
mod preview_panel;
mod profile_modal;
mod project_hub;
mod projects_modal;
mod recovery_rules;
mod remote_pairing;
mod remote_tick;
mod render_root;
mod render_root_chrome;
mod routing;
mod routing_picker;
mod runtime_events;
mod runtime_events_complete;
mod runtime_events_usage;
mod spaces;
mod persistence_mode;
mod sidebar;
mod sidebar_cache;
mod sidebar_footer;
mod sidebar_footer_menu;
mod sidebar_projects;
mod sidebar_rows;
mod slash_commands;
mod state;
mod subagent_panel;
mod terminal_panel;
mod theme_modal;
mod todo_trash_modals;
mod thread_actions;
mod thread_manage;
mod thread_types;
mod triage_inbox;
mod tooltips_hover;
mod turn_cards;
mod turn_failure_card;
mod turn_plan;
mod turn_plan_nodes;
mod turn_steer_fork;
mod turn_verify;
mod types;
mod settings_primitives;
mod settings_search;
mod ui_primitives;
mod updates;
mod usage_grid;
mod usage_helpers;
mod usage_modal;
mod usage_modal_bench;
mod usage_modal_stats;
mod view_islands;
mod welcome_hero;
mod whats_new_modal;
mod window_chrome;
mod worktree_drawer;

#[cfg(test)]
mod copy_tests;
#[cfg(test)]
mod perf_retention_tests;
#[cfg(test)]
mod queue_tests;

use self::cockpit_button::{Button, Clipboard};
use self::copy_extract::*;
use self::copy_popover::*;
use self::git_diff_helpers::*;
use self::helpers_media_os::*;
use self::helpers_text::*;
use self::init_tasks::*;
use self::init_workspace::*;
use self::model_badges::*;
use self::model_picker_browse::*;
use self::model_picker_rows::*;
use self::model_picker_simple_stage1::*;
use self::model_picker_simple_stage2::*;
use self::model_picker_stage1::*;
use self::thread_manage::strip_prefix_case_insensitive;
use self::thread_types::*;
use self::tooltips_hover::*;
use self::types::*;
use self::settings_primitives::*;
use self::settings_search::*;
use self::ui_primitives::*;
use self::usage_grid::*;
use self::window_chrome::*;

/// Estado principal de la ventana de Cockpit y vista raíz `AppRootShell` exportados hacia `main.rs`.
pub use self::state::AgentCockpitApp;
pub use self::view_islands::AppRootShell;
use self::state::PreviewTab;

/// Clave estable de copiado para tablas Markdown usada desde `markdown_table.rs`.
pub(crate) use self::types::table_copy_key;

/// Botones y portapapeles con tooltips redondeados unificados exportados para módulos hermanos.
pub(crate) use self::cockpit_button::{Button as CockpitButton, Clipboard as CockpitClipboard};
