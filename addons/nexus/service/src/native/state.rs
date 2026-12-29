//! Strongly-typed UI session state and mutually exclusive subpage state machine.
use crate::commands::nexus_collections::CollectionPlan;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LogTab {
    Current,
    Previous,
    Mods,
}

impl Default for LogTab {
    fn default() -> Self {
        Self::Current
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TransferDraft {
    pub from: Option<String>,
    pub from_name: String,
    pub saves: Vec<serde_json::Value>,
    pub chosen: BTreeSet<String>,
    pub keep: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct QueueEntryState {
    pub mod_id: u64,
    pub name: String,
    pub details: Option<serde_json::Value>,
    pub selected_file: Option<u64>,
    pub installed: bool,
    pub required: bool,
    pub checked: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct QueueExternalState {
    pub kind: String,
    pub name: String,
    pub url: Option<String>,
    pub installed: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct QueueDraft {
    pub mod_id: u64,
    pub initial_file_id: Option<u64>,
    pub entries: Vec<QueueEntryState>,
    pub external: Vec<QueueExternalState>,
    pub warnings: Vec<String>,
    pub selected_files: BTreeMap<u64, u64>,
    pub optional_files: BTreeMap<u64, BTreeSet<u64>>,
    pub checked_overrides: BTreeMap<u64, bool>,
    pub return_to_detail: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct DetailDraft {
    pub mod_id: u64,
    pub details: serde_json::Value,
    pub show_requirements: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct FomodDraft {
    pub mod_id: String,
    pub mod_name: String,
    pub step: usize,
    pub selected: BTreeSet<String>,
    pub selection_initialized: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PluginsDraft {
    pub query: String,
    pub open_plugin: Option<String>,
    pub rule_kind: String,
    pub rule_target: String,
}

impl Default for PluginsDraft {
    fn default() -> Self {
        Self {
            query: String::new(),
            open_plugin: None,
            rule_kind: "after".into(),
            rule_target: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SavesDraft {
    pub open_save: Option<String>,
    pub shot: Option<(String, String)>,
    pub confirming_delete: Option<String>,
    pub transfer: Option<TransferDraft>,
}

impl Default for SavesDraft {
    fn default() -> Self {
        Self {
            open_save: None,
            shot: None,
            confirming_delete: None,
            transfer: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Subpage {
    Catalog,
    AssociateGame {
        filter: String,
        games: Vec<serde_json::Value>,
    },
    ModDetail(DetailDraft),
    DownloadQueue(QueueDraft),
    ModInspector {
        mod_id: String,
    },
    Fomod(FomodDraft),
    ManualRoot {
        mod_id: String,
        source: String,
    },
    Profiles {
        editing_id: Option<String>,
        editing_name: String,
        removing_id: Option<String>,
    },
    Logs {
        tab: LogTab,
        limit_lines: usize,
    },
    Collection,
    Saves(SavesDraft),
    DownloadRequirements {
        title: String,
        domain: String,
        mod_id: u64,
        requirements: serde_json::Value,
    },
}

impl Subpage {
    /// Full-window pages of the Nexus site: catalog, one mod and its files.
    pub fn is_online(&self) -> bool {
        matches!(self, Self::Catalog | Self::AssociateGame { .. } | Self::ModDetail(_) | Self::DownloadQueue(_))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CatalogDraft {
    pub feed: String,
    pub search: String,
    pub lookup_ref: String,
    pub page: u32,
    pub page_size: u32,
    pub mods: Vec<serde_json::Value>,
    pub total_count: u64,
    pub loaded_key: Option<String>,
    pub load_error: Option<String>,
    pub auto_match_attempted: bool,
}

impl Default for CatalogDraft {
    fn default() -> Self {
        Self {
            feed: "all".into(),
            search: String::new(),
            lookup_ref: String::new(),
            page: 1,
            page_size: 20,
            mods: Vec::new(),
            total_count: 0,
            loaded_key: None,
            load_error: None,
            auto_match_attempted: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CollectionDraft {
    pub reference: String,
    pub plan: Option<CollectionPlan>,
    pub optional: BTreeSet<u64>,
    pub last_result: Option<serde_json::Value>,
}

pub(crate) struct UiState {
    pub plugins: PluginsDraft,
    pub active_game_id: Option<String>,
    pub subpage: Option<Subpage>,
    pub(super) install_sequence: Option<super::install_sequence::Sequence>,
    pub pending_select_category: Option<String>,
    pub catalog: CatalogDraft,
    pub collection: CollectionDraft,
    pub mod_filter: String,
    pub mod_search_open: bool,
    pub selecting_mods: bool,
    pub selected_mods: BTreeSet<String>,
    pub profile_copy_current: bool,
    pub note: Option<String>,
    pub error: Option<String>,
    pub last_report_path: Option<String>,
    pub filter_fast_refresh: bool,
    pub(super) cached_page: Option<super::view::CachedPage>,
    /// The game of the page being built.
    pub shown_game: Option<crate::commands::api::GameView>,
    pub(super) last_view: Option<super::view::LastView>,
    pub labels: super::label_refresh::LabelRefresh,
    pub cached_log_view: Option<super::log_refresh::Cached>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            plugins: Default::default(),
            active_game_id: None,
            subpage: None,
            install_sequence: None,
            catalog: CatalogDraft::default(),
            collection: CollectionDraft::default(),
            mod_filter: String::new(),
            mod_search_open: false,
            selecting_mods: false,
            selected_mods: BTreeSet::new(),
            profile_copy_current: true,
            note: None,
            error: None,
            last_report_path: None,
            filter_fast_refresh: false,
            cached_page: None,
            shown_game: None,
            last_view: None,
            labels: Default::default(),
            cached_log_view: None,
            pending_select_category: None,
        }
    }
}
