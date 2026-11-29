use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
#[test]
fn catalogue_install_preserves_integer_clients_and_accepts_exact_browser_revisions() {
    for (value, n) in [
        (serde_json::json!(2026112801u64), 2026112801u64),
        (serde_json::json!(u64::MAX), u64::MAX),
        (serde_json::json!("9007199254740993"), 9007199254740993u64),
        (serde_json::json!(u64::MAX.to_string()), u64::MAX),
    ] {
        let command: Command = serde_json::from_value(
            serde_json::json!({"action":"catalogue-install","revision":value}),
        )
        .unwrap();
        assert!(matches!(command,Command::CatalogueInstall {revision} if revision==n));
    }
    for value in ["-1", "0123", "18446744073709551616", "1.5"] {
        assert!(serde_json::from_value::<Command>(
            serde_json::json!({"action":"catalogue-install","revision":value})
        )
        .is_err());
    }
}

// Preserve the public integer command. Browser clients can also return a
// decimal string when the offered u64 cannot be represented by JavaScript.
fn catalogue_revision<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        Number(u64),
        Text(String),
    }
    match Wire::deserialize(d)? {
        Wire::Number(n) => Ok(n),
        Wire::Text(s)
            if !s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()) =>
        {
            s.parse().map_err(serde::de::Error::custom)
        }
        Wire::Text(_) => Err(serde::de::Error::custom(
            "expected a positive decimal catalogue revision",
        )),
    }
}

/// Stable version-one commands. Targets are server-issued identities, never
/// client-supplied filesystem paths. Read commands do not move native selection.
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Command {
    State,
    CatalogueStatus,
    CatalogueCheck,
    CatalogueInstall {
        #[serde(deserialize_with = "catalogue_revision")]
        revision: u64,
    },
    CatalogueCancel,
    AiGuides,
    AiSetup {
        revision: String,
        enabled: bool,
        provider: crate::ai_guides::Provider,
    },
    AiKey {
        revision: String,
        provider: crate::ai_guides::Provider,
        key: String,
        accept_card_storage: bool,
    },
    AiPrompt {
        name: String,
        previous: Option<String>,
        text: Option<String>,
    },
    AiGenerate {
        question: String,
        #[serde(default)]
        whole: bool,
    },
    AiAskAgain {
        answer_id: String,
    },
    AiConfirm {
        estimate_id: String,
    },
    AiCancel {
        operation_id: String,
    },
    WebSettings,
    WebSettingsSave {
        revision: String,
        config: super::Config,
        password: Option<String>,
    },
    WebCertificateRenew,
    IniProfiles,
    IniSwitch {
        slot: u8,
    },
    Systems,
    Browse {
        system: String,
        folder: Option<String>,
        #[serde(default)]
        offset: usize,
        #[serde(default = "page_size")]
        limit: usize,
        #[serde(default)]
        search: String,
        #[serde(default)]
        filters: crate::explore::Query,
    },
    Game {
        id: String,
    },
    Explore {
        query: crate::explore::Query,
        #[serde(default)]
        offset: usize,
        #[serde(default = "page_size")]
        limit: usize,
    },
    Home {
        folder: Option<String>,
    },
    HomeArtwork {
        folder: Option<String>,
    },
    HomeEdit {
        revision: String,
        edit: HomeEdit,
    },
    Collections,
    CollectionSave {
        revision: String,
        id: Option<String>,
        name: String,
        query: crate::explore::Query,
    },
    CollectionDelete {
        revision: String,
        id: String,
    },
    Views {
        target: Option<String>,
    },
    ViewSave {
        revision: String,
        id: Option<String>,
        definition: crate::custom_view::Definition,
    },
    ViewDelete {
        revision: String,
        id: String,
    },
    ViewAssign {
        revision: String,
        target: Option<String>,
        view: String,
    },
    Options,
    Reset {
        revision: String,
        kind: Reset,
    },
    FolderOptions {
        target: String,
    },
    FolderOptionsSave {
        revision: String,
        target: String,
        preferences: crate::settings::FolderPreferences,
    },
    Hide {
        revision: String,
        target: String,
        hidden: bool,
    },
    Themes,
    ThemeSave {
        revision: String,
        name: String,
        text: String,
        #[serde(default)]
        replace: bool,
    },
    ThemeDelete {
        revision: String,
        name: String,
    },
    ThemeSelect {
        revision: String,
        name: Option<String>,
    },
    Controllers,
    ScraperSettings,
    ScraperSettingsSave {
        revision: String,
        values: Value,
        password: Option<String>,
        #[serde(default)]
        accept_plaintext_storage: bool,
    },
    ScraperSearch {
        game: String,
        term: String,
    },
    ScraperPreview {
        match_id: String,
    },
    Scrape {
        target: Option<String>,
        match_id: Option<String>,
    },
    GameData {
        system: String,
    },
    GameDataLocations {
        system: String,
        picture_type: crate::artwork_pack::PictureType,
        directory: Option<String>,
    },
    GameDataSave {
        revision: String,
        system: String,
        source: GameDataSource,
        location: Option<String>,
        picture_type: Option<crate::artwork_pack::PictureType>,
    },
    PackMatches {
        game: String,
        #[serde(default)]
        search: String,
    },
    PackMatchSave {
        revision: String,
        game: String,
        choice: Option<String>,
    },
    ControllerSave {
        revision: String,
        id: String,
        profile: crate::controller::Profile,
    },
    Cores {
        category: Option<String>,
    },
    CoreChoices {
        system: String,
        game: Option<String>,
    },
    CoreSelect {
        revision: String,
        system: String,
        game: Option<String>,
        family: Option<String>,
        version: Option<String>,
    },
    GameCoreVersion {
        revision: String,
        system: String,
        game: String,
        #[serde(deserialize_with = "Option::deserialize")]
        version: Option<String>,
    },
    Job {
        id: u64,
    },
    OptionAdjust {
        revision: String,
        option: String,
        delta: i8,
    },
    Launch {
        id: String,
    },
    Random {
        #[serde(default)]
        query: crate::explore::Query,
        folder: Option<String>,
        #[serde(default)]
        favorites_only: bool,
    },
    Remote {
        button: RemoteButton,
    },
    Unlock {
        pin: String,
    },
    Attract,
    Rebuild {
        system: Option<String>,
    },
    Cancel {
        id: u64,
    },
    CoreUpdates {
        #[serde(default)]
        refresh: bool,
        #[serde(default)]
        begin: bool,
    },
    CoreUpdate {
        key: String,
    },
    CoreUpdatesSeen {
        snapshot: String,
    },
    History,
    FavoriteFolders,
    FavoriteAdd {
        game: String,
        folder: Option<String>,
        name: Option<String>,
    },
    FavoriteRemove {
        game: String,
    },
    FavoriteFolderCreate {
        name: String,
    },
    FavoriteFolderRename {
        folder: String,
        name: String,
    },
    FavoriteFolderDelete {
        folder: String,
    },
    Images,
    ImageChoose {
        revision: String,
        target: String,
        image: Option<String>,
    },
    Scripts {
        folder: Option<String>,
    },
}

fn page_size() -> usize {
    60
}

impl Command {
    pub fn changes(&self) -> bool {
        if matches!(
            self,
            Self::WebSettings | Self::IniProfiles | Self::AiGuides | Self::CatalogueStatus
        ) {
            return false;
        }
        !matches!(
            self,
            Self::State
                | Self::Systems
                | Self::Browse { .. }
                | Self::Game { .. }
                | Self::Explore { .. }
                | Self::Home { .. }
                | Self::HomeArtwork { .. }
                | Self::Collections
                | Self::Views { .. }
                | Self::Options
                | Self::Job { .. }
                | Self::History
                | Self::Scripts { .. }
                | Self::CoreUpdates { refresh: false, .. }
                | Self::CoreUpdate { .. }
                | Self::Themes
                | Self::Controllers
                | Self::Cores { .. }
                | Self::CoreChoices { .. }
                | Self::FolderOptions { .. }
                | Self::ScraperSettings
                | Self::GameData { .. }
                | Self::GameDataLocations { .. }
                | Self::PackMatches { .. }
                | Self::ScraperSearch { .. }
                | Self::ScraperPreview { .. }
                | Self::FavoriteFolders
                | Self::Images
        )
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HomeEdit {
    Add {
        name: String,
        target: String,
        parent: Option<String>,
    },
    Folder {
        name: String,
        parent: Option<String>,
    },
    Rename {
        id: String,
        name: String,
    },
    Remove {
        id: String,
    },
    Move {
        id: String,
        parent: Option<String>,
    },
    Reorder {
        folder: Option<String>,
        keys: Vec<String>,
    },
    Visibility {
        key: String,
        visible: bool,
    },
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteButton {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    Actions,
    Menu,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reset {
    ViewSelections,
    Hidden,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameDataSource {
    Automatic,
    Gamelist,
    ArtworkPack,
}

#[derive(Debug, Serialize)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub enum Reply {
    Json(Value),
    Media { path: std::path::PathBuf },
}

pub type Result = std::result::Result<Reply, Error>;
