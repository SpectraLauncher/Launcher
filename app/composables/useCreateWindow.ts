import { invoke } from '@tauri-apps/api/core'

/** The separate window that creates an instance. */
export const useCreateWindow = () => {
  const open = () => invoke<void>('open_create_window', { code: null })

  /** Opens on the import tab with a friend's share code filled in. */
  const openWithCode = (code: string) => invoke<void>('open_create_window', { code })

  const close = () => invoke<void>('close_create_window').catch(() => {})

  return { open, openWithCode, close }
}
