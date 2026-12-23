export type SettingsSection =
  | 'launcher' | 'java' | 'storage' | 'appearance' | 'language' | 'addons'
  | 'minecraft' | 'accounts' | 'sync'
  | 'developer' | 'changelog'

export const SETTINGS_GROUPS: { key: string, sections: { key: SettingsSection, icon: string }[] }[] = [
  {
    key: 'launcher',
    sections: [
      { key: 'launcher', icon: 'i-lucide-rocket' },
      { key: 'java', icon: 'i-lucide-coffee' },
      { key: 'storage', icon: 'i-lucide-hard-drive' },
      { key: 'appearance', icon: 'i-lucide-palette' },
      { key: 'language', icon: 'i-lucide-languages' },
      { key: 'addons', icon: 'i-lucide-puzzle' },
    ],
  },
  {
    key: 'game',
    sections: [
      { key: 'minecraft', icon: 'i-lucide-sliders-horizontal' },
      { key: 'accounts', icon: 'i-lucide-users' },
      { key: 'sync', icon: 'i-lucide-refresh-cw' },
    ],
  },
  {
    key: 'about',
    sections: [
      { key: 'developer', icon: 'i-lucide-code-xml' },
      { key: 'changelog', icon: 'i-lucide-scroll-text' },
    ],
  },
]

interface SettingInfo { section: SettingsSection, icon: string, title: string, desc?: string }

/**
 * Every row of the settings, by id. A row takes its icon and texts from here,
 * and the search reads the same list, so a setting cannot be in one and not in
 * the other. To add one: an entry here and a `<SettingsRow id="…">`.
 */
export const SETTINGS = {
  discord_rpc: { section: 'launcher', icon: 'i-lucide-gamepad-2', title: 'settings.privacy.discord_rpc', desc: 'settings.privacy.discord_rpcDesc' },
  track_playtime: { section: 'launcher', icon: 'i-lucide-clock', title: 'settings.privacy.track_playtime', desc: 'settings.privacy.track_playtimeDesc' },
  share_activity: { section: 'launcher', icon: 'i-lucide-activity', title: 'settings.privacy.share_activity', desc: 'settings.privacy.share_activityDesc' },
  crash_reports: { section: 'launcher', icon: 'i-lucide-triangle-alert', title: 'settings.privacy.crash_reports', desc: 'settings.privacy.crash_reportsDesc' },
  anonymous_stats: { section: 'launcher', icon: 'i-lucide-chart-column', title: 'settings.privacy.anonymous_stats', desc: 'settings.privacy.anonymous_statsDesc' },
  sponsor: { section: 'launcher', icon: 'i-lucide-megaphone', title: 'settings.appearance.sponsor', desc: 'settings.appearance.sponsorDesc' },
  terms: { section: 'launcher', icon: 'i-lucide-file-text', title: 'settings.launcher.terms', desc: 'settings.launcher.termsDesc' },
  start_maximized: { section: 'launcher', icon: 'i-lucide-maximize-2', title: 'settings.launcher.maximized', desc: 'settings.launcher.maximizedDesc' },
  while_playing: { section: 'launcher', icon: 'i-lucide-eye', title: 'settings.launcher.whilePlaying', desc: 'settings.launcher.whilePlayingDesc' },
  open_console_on_launch: { section: 'launcher', icon: 'i-lucide-square-terminal', title: 'settings.defaults.consoleOnLaunch', desc: 'settings.defaults.consoleOnLaunchDesc' },
  close_to_background: { section: 'launcher', icon: 'i-lucide-moon', title: 'settings.launcher.whenClosed', desc: 'settings.launcher.whenClosedDesc' },
  tray_icon: { section: 'launcher', icon: 'i-lucide-panel-top', title: 'settings.launcher.tray', desc: 'settings.launcher.trayDesc' },
  update_channel: { section: 'launcher', icon: 'i-lucide-flask-conical', title: 'settings.launcher.channel', desc: 'settings.launcher.channelDesc' },
  folder: { section: 'launcher', icon: 'i-lucide-folder', title: 'settings.launcher.folder' },

  java_runtimes: { section: 'java', icon: 'i-lucide-coffee', title: 'settings.java.installed', desc: 'settings.java.autoHint' },
  default_java_path: { section: 'java', icon: 'i-lucide-star', title: 'settings.java.defaultPath', desc: 'settings.java.defaultPathHint' },

  storage_cache: { section: 'storage', icon: 'i-lucide-image', title: 'settings.storage.cache', desc: 'settings.storage.cacheDesc' },
  storage_logs: { section: 'storage', icon: 'i-lucide-file-x-2', title: 'settings.storage.logs', desc: 'settings.storage.logsDesc' },
  share_mod_files: { section: 'storage', icon: 'i-lucide-copy-check', title: 'settings.storage.share', desc: 'settings.storage.shareDesc' },
  storage_usage: { section: 'storage', icon: 'i-lucide-hard-drive', title: 'settings.storage.using', desc: 'settings.storage.usingDesc' },

  theme: { section: 'appearance', icon: 'i-lucide-sun-moon', title: 'settings.appearance.theme', desc: 'settings.appearance.themeDesc' },
  accent: { section: 'appearance', icon: 'i-lucide-paint-bucket', title: 'settings.appearance.accent', desc: 'settings.appearance.accentDesc' },

  language: { section: 'language', icon: 'i-lucide-languages', title: 'settings.language.label', desc: 'settings.language.auto' },

  addon_list: { section: 'addons', icon: 'i-lucide-puzzle', title: 'addons.installed' },

  default_fullscreen: { section: 'minecraft', icon: 'i-lucide-expand', title: 'instSettings.fullscreen', desc: 'instSettings.fullscreenDesc' },
  cosmetics_enabled: { section: 'minecraft', icon: 'i-lucide-sparkles', title: 'settings.game.cosmeticsTitle', desc: 'settings.game.cosmeticsDesc' },
  resolution: { section: 'minecraft', icon: 'i-lucide-app-window', title: 'settings.game.resolution', desc: 'settings.game.resolutionDesc' },
  remember_game_window: { section: 'minecraft', icon: 'i-lucide-picture-in-picture-2', title: 'settings.game.rememberWindow', desc: 'settings.game.rememberWindowDesc' },
  default_memory_mb: { section: 'minecraft', icon: 'i-lucide-memory-stick', title: 'settings.defaults.memory', desc: 'settings.defaults.memoryDesc' },
  default_java_args: { section: 'minecraft', icon: 'i-lucide-terminal', title: 'instSettings.customJavaArgs', desc: 'settings.game.argsHint' },
  default_game_args: { section: 'minecraft', icon: 'i-lucide-play', title: 'settings.game.gameArgs', desc: 'settings.game.gameArgsDesc' },
  default_env_vars: { section: 'minecraft', icon: 'i-lucide-variable', title: 'instSettings.customEnv', desc: 'instSettings.customEnvDesc' },
  template: { section: 'minecraft', icon: 'i-lucide-layout-template', title: 'settings.game.template', desc: 'settings.game.templateDesc' },
  snapshot_before_updates: { section: 'minecraft', icon: 'i-lucide-history', title: 'settings.game.autoPoints', desc: 'snapshots.autoHint' },
  snapshot_keep: { section: 'minecraft', icon: 'i-lucide-archive', title: 'settings.game.keepPoints', desc: 'settings.game.keepPointsDesc' },
  sandbox: { section: 'minecraft', icon: 'i-lucide-shield', title: 'sandbox.title', desc: 'sandbox.desc' },
  default_pre_launch: { section: 'minecraft', icon: 'i-lucide-log-in', title: 'instSettings.preLaunch', desc: 'instSettings.preLaunchHint' },
  default_wrapper: { section: 'minecraft', icon: 'i-lucide-wrap-text', title: 'instSettings.wrapper', desc: 'settings.game.wrapperDesc' },
  default_post_exit: { section: 'minecraft', icon: 'i-lucide-log-out', title: 'instSettings.postExit', desc: 'instSettings.postExitHint' },

  accounts: { section: 'accounts', icon: 'i-lucide-users', title: 'settings.accounts.yours', desc: 'settings.accounts.offlineHint' },

  sync: { section: 'sync', icon: 'i-lucide-refresh-cw', title: 'sync.title', desc: 'sync.desc' },

  addon_dev_mode: { section: 'developer', icon: 'i-lucide-puzzle', title: 'addons.devMode', desc: 'addons.devModeDesc' },
  debug_log: { section: 'developer', icon: 'i-lucide-bug', title: 'settings.developer.debugLog', desc: 'settings.developer.debugLogDesc' },
  console: { section: 'developer', icon: 'i-lucide-square-terminal', title: 'settings.developer.console', desc: 'settings.developer.consoleDesc' },
  logs_folder: { section: 'developer', icon: 'i-lucide-folder-open', title: 'settings.developer.logs', desc: 'settings.developer.logsDesc' },

  changelog: { section: 'changelog', icon: 'i-lucide-scroll-text', title: 'settings.sections.changelog' },
} satisfies Record<string, SettingInfo>

export type SettingId = keyof typeof SETTINGS

export interface FoundSetting { id: string, section: SettingsSection, icon: string, title: string, desc: string }

/** The settings that have every word of the query; those named by it come first. */
export function findSettings(query: string, t: (key: string) => string, sections: SettingsSection[]): FoundSetting[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const has = (text: string) => words.every(word => text.toLowerCase().includes(word))
  return Object.entries(SETTINGS as Record<string, SettingInfo>)
    .map(([id, s]) => ({ id, section: s.section, icon: s.icon, title: t(s.title), desc: s.desc ? t(s.desc) : '' }))
    .filter(s => sections.includes(s.section) && has(`${s.title} ${s.desc} ${t(`settings.sections.${s.section}`)}`))
    .sort((a, b) => Number(has(b.title)) - Number(has(a.title)))
}

/** The sections of the old settings page, for links that still use them. */
export const OLD_SECTIONS: Record<string, SettingsSection> = { defaults: 'minecraft', privacy: 'launcher' }
