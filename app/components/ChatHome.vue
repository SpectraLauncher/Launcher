<template>
  <div class="flex min-w-0 flex-1 items-center gap-3">
    <PersonAvatar :person="account.user.value" :size="40" :status="PRESENCE_STATUS[account.presence.value]" :ring="ring" />
    <div class="min-w-0 flex-1">
      <h2 class="truncate text-[15px] font-semibold text-highlighted">{{ account.displayName.value }}</h2>
      <UDropdownMenu :items="items" :content="{ align: 'start' }">
        <button type="button" class="flex max-w-full items-center gap-1 rounded text-[13px] text-muted transition-colors hover:text-highlighted" :aria-label="`${$t('spectra.statusLabel')}: ${$t(`spectra.mode.${account.presence.value}`)}`" :title="error || undefined">
          <span class="truncate" :class="{ 'text-error': error }">{{ error || $t(`spectra.mode.${account.presence.value}`) }}</span>
          <UIcon name="i-lucide-chevron-down" class="size-3.5 shrink-0" />
        </button>
      </UDropdownMenu>
    </div>
  </div>
</template>

<script setup lang="ts">
defineProps<{ ring?: string }>()

const { t } = useI18n()
const account = useSpectraAccount()

const error = ref('')
async function pick(mode: typeof PRESENCE_MODES[number]) {
  error.value = ''
  await account.setPresence(mode).catch((e) => { error.value = errorText(e) })
}
const items = computed(() => PRESENCE_MODES.map(mode => ({
  label: t(`spectra.mode.${mode}`),
  type: 'checkbox' as const,
  checked: account.presence.value === mode,
  onSelect: () => { pick(mode) },
})))
</script>
