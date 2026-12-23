export type LoaderType = 'vanilla' | 'fabric' | 'quilt' | 'forge' | 'neoforge'

export type Loader =
  | { type: 'vanilla' }
  | { type: 'fabric'; version: string }
  | { type: 'quilt'; version: string }
  | { type: 'forge'; version: string }
  | { type: 'neoforge'; version: string }

/** How the game is kept away from the rest of the computer. */
export interface Sandbox {
  enabled: boolean
  network: boolean
  folders: string[]
}

export interface Instance {
  id: string
  name: string
  mc_version: string
  loader: Loader
  cosmetics_enabled?: boolean | null
  /** The account that plays here; without one, the active account does. */
  account_uuid?: string | null
  /** Replaces the launcher's sandbox settings for this instance. */
  sandbox?: Sandbox | null
  memory_mb?: number | null
  java_args: string[]
  icon?: string | null
  group?: string | null
  created_at: string
  last_played?: string | null
  playtime_seconds: number
  last_joined?: LastJoined | null
  share_origin?: { code: string, revision: number, item_ids: string[] } | null

  override_memory: boolean
  override_window: boolean
  fullscreen: boolean
  width?: number
  height?: number
  override_java_args: boolean
  override_java: boolean
  java_path?: string
  override_env: boolean
  env_vars: EnvVar[]
  override_hooks: boolean
  pre_launch?: string
  wrapper?: string
  post_exit?: string
  modpack_project_id?: string | null
  modpack_version_id?: string | null
  modpack_provider?: string | null
  /** The server on Spectra this instance was made to join. */
  server?: string | null
}

export interface EnvVar {
  key: string
  value: string
}

export type AccountKind = 'microsoft' | 'offline'

export interface Account {
  kind: AccountKind
  uuid: string
  username: string
}

export interface AccountsFile {
  accounts: Account[]
  active_uuid?: string | null
}

export interface Settings {
  cosmetics_enabled: boolean
  sandbox: Sandbox
  default_memory_mb: number
  last_instance_id?: string | null
  theme: string
  default_fullscreen: boolean
  default_width?: number
  default_height?: number
  default_java_path?: string
  default_java_args: string[]
  default_env_vars: EnvVar[]
  default_pre_launch?: string
  default_wrapper?: string
  default_post_exit?: string
  track_playtime: boolean
  share_activity: boolean
  discord_rpc: boolean
  crash_reports: boolean
  anonymous_stats: boolean
  snapshot_before_updates: boolean
  snapshot_keep: number
  share_mod_files: boolean
  hide_address: boolean
  addon_dev_mode: boolean
  open_console_on_launch: boolean
  remember_game_window: boolean
  default_game_args: string[]
  start_maximized: boolean
  while_playing: 'keep' | 'minimize' | 'hide'
  close_to_background: boolean
  tray_icon: boolean
  debug_log: boolean
  update_channel: 'stable' | 'ultraviolet'
}

export interface SavedSkin {
  id: string
  name: string
  model: 'classic' | 'slim'
  active: boolean
  created_at: string
}

export interface PlayerSkin {
  skin: string
  slim: boolean
}

export interface LauncherPaths {
  data_root: string
  instances: string
  runtimes: string
  skins: string
  cache: string
  logs: string
}

export interface MultiProgress { instance_id: string; current: number; total: number }
export interface FileProgress { instance_id: string; path: string; current: number; total: number }
export interface ModpackProgress { instance_id: string; name: string; current: number; total: number }
export interface ExitInfo { instance_id: string; code: number | null }
export interface CrashInfo {
  instance_id: string
  code: number | null
  crash_report_rel: string | null
}

export type QuickPlay =
  | { kind: 'Singleplayer'; world: string }
  | { kind: 'Multiplayer'; host: string; port?: number }

export type LastJoined =
  | { kind: 'Singleplayer'; world: string; name?: string | null }
  | { kind: 'Multiplayer'; host: string; port?: number | null }

export interface PingResult {
  latency_ms: number
  version: string
  protocol: number
  online: number
  max: number
  motd: string
  favicon: string | null
}

export interface ScreenshotInfo { name: string; path: string; modified: number }
export interface WorldInfo {
  folder: string
  name: string
  icon_path: string | null
  last_played: number | null
  version: string | null
  game_mode: string | null
}
export interface PackInfo {
  name: string
  filename: string
  description: string | null
  pack_format: number | null
  icon_path: string | null
  is_zip: boolean
  enabled: boolean
}
export interface ShaderInfo { name: string; filename: string; is_zip: boolean; enabled: boolean }
export interface ServerInfo { name: string; ip: string; icon_path: string | null; hidden: boolean }
export interface DirChild {
  name: string
  is_dir: boolean
  size: number
}

export interface ExternalInstance {
  launcher: 'prism' | 'curseforge' | 'modrinth'
  name: string
  path: string
  game_dir: string
  mc_version: string | null
  loader: string | null
  loader_version: string | null
}

export interface BlockedMod {
  name: string
  filename: string
  project_id: string
  file_id: string
  url: string
  fingerprint: number
}

export interface LogFile {
  name: string
  kind: 'latest' | 'log' | 'archived' | 'crash'
  rel: string
  modified: number
  size: number
}

export interface UnresolvedFile {
  path: string
  size: number
}

export interface SharePreview {
  modrinth: number
  curseforge: number
  spectra?: number
  unresolved: UnresolvedFile[]
  unresolved_bytes: number
}

export interface ShareResult {
  code: string
  url: string
  expires: number
  revision: number
}

export interface ShareImportResult {
  instance: Instance
  installed: number
  failed: string[]
  needs_curseforge: number
}

export interface ModGroup { name: string, mods: string[] }
export interface ModLists {
  locked: string[]
  groups: ModGroup[]
  /** Which versions updates offer; without one, all of them. */
  channel?: 'release' | 'beta'
}

export type ModSide = 'client' | 'server' | 'both'

export interface ModEntry {
  filename: string
  enabled: boolean
  name: string | null
  version: string | null
  version_id: string | null
  icon_url: string | null
  icon_path: string | null
  project_id: string | null
  provider: 'local' | 'modrinth' | 'curseforge' | 'spectra'
  author: string | null
  /** Where it runs; null when nobody says. */
  env: ModSide | null
  /** Who said so; `needs` is a mod it cannot do without. Null outside mods, or when nobody did. */
  env_from: 'you' | 'file' | 'catalog' | 'needs' | 'guess' | null
  modified: number
  cloud: boolean
}

export type AddonAction =
  | { type: 'url'; url: string }
  | { type: 'page'; page: string }
  | { type: 'window'; window: string }
  | { type: 'command'; command: string }

export interface AddonTheme {
  id: string
  name: string
  mode: 'dark' | 'oled' | 'squared' | null
  accent: string | null
  background: string | null
  tint: string | null
}

export interface AddonButton {
  id: string
  slot: string
  title: string
  icon: string | null
  action: AddonAction
}

export interface AddonView {
  id: string
  title: string
  entry: string
  icon: string | null
}

export interface AddonWindow {
  id: string
  title: string
  entry: string
  width: number | null
  height: number | null
  resizable: boolean
}

export interface Addon {
  id: string
  version: string
  source: 'catalog' | 'file' | 'folder'
  project: string | null
  icon: string | null
  sha512: string | null
  devPath: string | null
  enabled: boolean
  installedAt: string
  revoked: boolean
  name: string
  description: string | null
  dir: string
  error: string | null
  themes: AddonTheme[]
  buttons: AddonButton[]
  locales: Record<string, Record<string, string>>
  main: string | null
  pages: AddonView[]
  instanceTabs: AddonView[]
  settings: string | null
  windows: AddonWindow[]
  permissions: string[]
}

export interface AddonPreview {
  token: string
  id: string
  name: string
  version: string
  description: string | null
  source: Addon['source']
  project: string | null
  installed: string | null
  themes: string[]
  buttons: { slot: string; title: string }[]
  links: string[]
  permissions: string[]
  runsCode: boolean
}

export interface AddonUpdate {
  id: string
  project: string
  current: string
  latest: string
  newPermissions: string[]
}
