import { invoke } from '@tauri-apps/api/core'
import { save } from '@tauri-apps/plugin-dialog'

/** Asks where to save the package that helps others find out what is wrong. */
export const useDiagnostics = () => {
  const toast = useToast()
  const { t } = useI18n()
  return async (id: string, name: string) => {
    try {
      const dest = await save({ defaultPath: `${name.replace(/[\\/:*?"<>|]/g, '')} diagnostics.zip`, filters: [{ name: 'Zip', extensions: ['zip'] }] })
      if (!dest) return
      await invoke('export_diagnostics', { id, dest })
      toast.add({ title: t('logs.diagnosticsSaved'), color: 'success' })
    } catch (e) {
      toast.add({ title: errorText(e), color: 'error' })
    }
  }
}
