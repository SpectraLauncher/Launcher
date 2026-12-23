use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "version", rename_all = "lowercase")]
pub enum Loader {
    Vanilla,
    Fabric(String),
    Quilt(String),
    Forge(String),
    NeoForge(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EnvVar {
    pub key: String,
    pub value: String,
}

/// How the game is kept away from the rest of the computer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Sandbox {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub network: bool,
    /// Folders outside the instance that the game may read and change.
    #[serde(default)]
    pub folders: Vec<String>,
}

impl Default for Sandbox {
    fn default() -> Self {
        Self { enabled: false, network: true, folders: Vec::new() }
    }
}

impl Default for Loader {
    fn default() -> Self {
        Loader::Vanilla
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ShareOrigin {
    pub code: String,
    pub revision: u32,
    #[serde(default)]
    pub item_ids: Vec<String>,
    /// project_id -> version_id as of `revision`, so a push that lost a race can
    /// tell who changed what.
    #[serde(default)]
    pub versions: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind")]
pub enum LastJoined {
    Singleplayer {
        world: String,
        #[serde(default)]
        name: Option<String>,
    },
    Multiplayer {
        host: String,
        #[serde(default)]
        port: Option<u16>,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    #[serde(default)]
    pub loader: Loader,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cosmetics_enabled: Option<bool>,
    /// The account that plays here; without one, the active account does.
    #[serde(default)]
    pub account_uuid: Option<String>,
    /// Replaces the launcher's sandbox settings for this instance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<Sandbox>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub java_args: Vec<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub last_played: Option<String>,
    #[serde(default)]
    pub playtime_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_joined: Option<LastJoined>,
    #[serde(default)]
    pub share_origin: Option<ShareOrigin>,

    #[serde(default)]
    pub override_memory: bool,
    #[serde(default)]
    pub override_window: bool,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub override_java_args: bool,
    #[serde(default)]
    pub override_java: bool,
    #[serde(default)]
    pub java_path: Option<String>,
    #[serde(default)]
    pub override_env: bool,
    #[serde(default)]
    pub env_vars: Vec<EnvVar>,
    #[serde(default)]
    pub override_hooks: bool,
    #[serde(default)]
    pub pre_launch: Option<String>,
    #[serde(default)]
    pub wrapper: Option<String>,
    #[serde(default)]
    pub post_exit: Option<String>,

    #[serde(default)]
    pub modpack_project_id: Option<String>,
    #[serde(default)]
    pub modpack_version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modpack_provider: Option<String>,
    /// The server on Spectra this instance was made to join.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    #[default]
    Microsoft,
    Offline,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Account {
    #[serde(default)]
    pub kind: AccountKind,
    pub uuid: String,
    pub username: String,
    #[serde(default)]
    pub xuid: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub exp: u64,
    #[serde(default)]
    pub client_id: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct AccountsFile {
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub active_uuid: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PublicAccount {
    pub kind: AccountKind,
    pub uuid: String,
    pub username: String,
}

impl From<Account> for PublicAccount {
    fn from(account: Account) -> Self {
        Self { kind: account.kind, uuid: account.uuid, username: account.username }
    }
}

#[derive(Serialize)]
pub struct PublicAccountsFile {
    pub accounts: Vec<PublicAccount>,
    pub active_uuid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_true")]
    pub cosmetics_enabled: bool,
    #[serde(default)]
    pub sandbox: Sandbox,
    #[serde(default = "default_memory")]
    pub default_memory_mb: u32,
    #[serde(default)]
    pub last_instance_id: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,

    #[serde(default)]
    pub default_fullscreen: bool,
    #[serde(default)]
    pub default_width: Option<u32>,
    #[serde(default)]
    pub default_height: Option<u32>,
    #[serde(default)]
    pub default_java_path: Option<String>,
    #[serde(default)]
    pub default_java_args: Vec<String>,
    #[serde(default)]
    pub default_env_vars: Vec<EnvVar>,
    #[serde(default)]
    pub default_pre_launch: Option<String>,
    #[serde(default)]
    pub default_wrapper: Option<String>,
    #[serde(default)]
    pub default_post_exit: Option<String>,

    #[serde(default = "default_true")]
    pub snapshot_before_updates: bool,
    #[serde(default = "default_snapshot_keep")]
    pub snapshot_keep: u32,
    /// Play in friends' worlds only through a relay, so they do not learn the player's IP address.
    #[serde(default)]
    pub hide_address: bool,
    /// Keep one copy of a mod that many instances have.
    #[serde(default = "default_true")]
    pub share_mod_files: bool,

    #[serde(default = "default_true")]
    pub track_playtime: bool,
    #[serde(default = "default_true")]
    pub discord_rpc: bool,
    #[serde(default = "default_true")]
    pub crash_reports: bool,
    #[serde(default = "default_true")]
    pub anonymous_stats: bool,
    #[serde(default = "default_true")]
    pub share_activity: bool,

    #[serde(default)]
    pub sync_announced: bool,

    #[serde(default)]
    pub sync_announce_seen: bool,

    #[serde(default)]
    pub cloud_sync_announce_seen: bool,

    #[serde(default)]
    pub addon_dev_mode: bool,

    #[serde(default)]
    pub open_console_on_launch: bool,
    /// Start each game where its window last was: place, size, maximized, fullscreen monitor.
    #[serde(default = "default_true")]
    pub remember_game_window: bool,

    #[serde(default)]
    pub default_game_args: Vec<String>,
    #[serde(default)]
    pub start_maximized: bool,
    /// What the launcher window does once a game runs: keep, minimize or hide.
    #[serde(default = "default_while_playing")]
    pub while_playing: String,
    #[serde(default)]
    pub close_to_background: bool,
    #[serde(default)]
    pub tray_icon: bool,
    #[serde(default)]
    pub debug_log: bool,
    /// Which versions the updater offers: stable or ultraviolet (betas).
    #[serde(default = "default_update_channel")]
    pub update_channel: String,
}

fn default_update_channel() -> String {
    "stable".to_string()
}

fn default_while_playing() -> String {
    "keep".to_string()
}

fn default_true() -> bool {
    true
}

fn default_memory() -> u32 {
    4096
}

fn default_snapshot_keep() -> u32 {
    5
}

fn default_theme() -> String {
    "dark".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cosmetics_enabled: true,
            sandbox: Sandbox::default(),
            default_memory_mb: default_memory(),
            last_instance_id: None,
            theme: default_theme(),
            default_fullscreen: false,
            default_width: None,
            default_height: None,
            default_java_path: None,
            default_java_args: Vec::new(),
            default_env_vars: Vec::new(),
            default_pre_launch: None,
            default_wrapper: None,
            default_post_exit: None,
            snapshot_before_updates: true,
            snapshot_keep: default_snapshot_keep(),
            share_mod_files: true,
            hide_address: false,
            track_playtime: true,
            discord_rpc: true,
            crash_reports: true,
            anonymous_stats: true,
            share_activity: true,
            sync_announced: false,
            sync_announce_seen: false,
            cloud_sync_announce_seen: false,
            addon_dev_mode: false,
            open_console_on_launch: false,
            remember_game_window: true,
            default_game_args: Vec::new(),
            start_maximized: false,
            while_playing: default_while_playing(),
            close_to_background: false,
            tray_icon: false,
            debug_log: false,
            update_channel: default_update_channel(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSkin {
    pub id: String,
    pub name: String,
    #[serde(default = "default_skin_model")]
    pub model: String,
    #[serde(default)]
    pub active: bool,
    pub created_at: String,
}

fn default_skin_model() -> String {
    "classic".to_string()
}
