import { invoke } from '@tauri-apps/api/core'
import type { Settings } from '~/types/launcher'

const SAVE_MS = 500

let timer: ReturnType<typeof setTimeout> | undefined
const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)

/** The launcher's settings while the settings page is open; edits save themselves. */
export const useSettings = () => {
  const settings = useState<Settings | null>('settings', () => null)
  const defaults = useState<Settings | null>('settings-defaults', () => null)
  const error = useState('settings-error', () => '')

  async function load() {
    try {
      // Read again every time: launching, syncing and restore points write to it too.
      const [current, initial] = await Promise.all([
        invoke<Settings>('get_settings'),
        invoke<Settings>('get_default_settings'),
      ])
      settings.value = current
      defaults.value = initial
      error.value = ''
    } catch (e) {
      error.value = errorText(e)
    }
  }

  async function save() {
    clearTimeout(timer)
    timer = undefined
    if (!settings.value) return
    try {
      await invoke('save_settings', { settings: JSON.parse(JSON.stringify(settings.value)) })
      error.value = ''
    } catch (e) {
      error.value = errorText(e)
    }
  }

  /** Text fields are saved once the typing stops. */
  function saveSoon() {
    clearTimeout(timer)
    timer = setTimeout(save, SAVE_MS)
  }

  /** Leaving the page must not lose what was typed a moment ago. */
  const flush = () => (timer ? save() : Promise.resolve())

  const isChanged = (...keys: (keyof Settings)[]) =>
    !!settings.value && !!defaults.value && keys.some(k => !same(settings.value![k], defaults.value![k]))

  function reset(...keys: (keyof Settings)[]) {
    if (!settings.value || !defaults.value) return
    const initial = JSON.parse(JSON.stringify(defaults.value)) as Settings
    for (const k of keys) (settings.value as unknown as Record<string, unknown>)[k] = initial[k]
  }

  return { settings, defaults, error, load, save, saveSoon, flush, isChanged, reset }
}

/** Keeps the tray icon in step with the settings and the language. */
export const useTray = () => {
  const { t } = useI18n()
  return () => invoke('update_tray', { openLabel: t('settings.launcher.trayOpen'), quitLabel: t('settings.launcher.trayQuit') }).catch(() => {})
}
