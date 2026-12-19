export function useLocalModsWarning() {
  const { t } = useI18n()

  return (action: 'install' | 'update') => ({
    title: t('share.localMods.title'),
    message: t('share.localMods.message'),
    confirm: t(action === 'install' ? 'share.localMods.install' : 'share.localMods.update'),
    cancel: t('common.cancel'),
  })
}
