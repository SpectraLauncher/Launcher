import { invoke } from '@tauri-apps/api/core'
import type { Instance } from '~/types/launcher'

/** Brings an instance up to the live revision of the pack it came from. */
export const usePackUpdate = () => {
  const { t } = useI18n()
  const toast = useToast()
  const instances = useInstancesStore()
  const activity = useActivityCenter()
  const notifications = useSpectraNotifications()
  const localModsWarning = useLocalModsWarning()

  return async (target: Pick<Instance, 'id' | 'name'>, code: string) => {
    const res = await activity.withTask(t('spectra.updating', { name: target.name }), () =>
      invoke<{ failed: string[], needs_curseforge: number } | null>('sync_share', {
        id: target.id,
        code,
        warning: localModsWarning('update'),
      }))
    if (!res) return false
    await instances.load()
    if (res.needs_curseforge) toast.add({ title: t('share.needsCurseforge', { n: res.needs_curseforge }), color: 'warning' })
    if (res.failed.length) toast.add({ title: t('share.someFailed', { n: res.failed.length }), description: res.failed.join(', '), color: 'warning' })
    else toast.add({ title: t('instance.updated'), color: 'success' })
    notifications.poll()
    return true
  }
}
