<template>
  <div class="flex min-h-0 flex-1 flex-col overflow-y-auto px-6 pb-6">
    <div class="flex items-center gap-4">
      <PersonAvatar :person="account.user.value" :size="64" :status="PRESENCE_STATUS[account.presence.value]" />
      <div class="min-w-0 flex-1">
        <p class="truncate text-lg font-semibold text-highlighted">{{ account.displayName.value }}</p>
        <p class="truncate text-[13px] text-muted">{{ account.user.value?.mcUsername || account.user.value?.email }}</p>
      </div>
    </div>

    <UButton
      v-if="account.user.value?.username"
      color="neutral"
      variant="soft"
      trailing-icon="i-lucide-arrow-up-right"
      class="mt-5 self-start"
      :label="$t('spectra.viewProfile')"
      @click="openProfile"
    />

    <fieldset class="mt-7" :disabled="busy">
      <legend class="mb-2 text-[15px] font-semibold text-highlighted">{{ $t('spectra.statusLabel') }}</legend>
      <label
        v-for="m in MODES"
        :key="m"
        class="relative -mx-3 flex cursor-pointer items-start gap-3 rounded-lg px-3 py-2.5 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-primary"
        :class="account.presence.value === m ? 'bg-primary/10' : 'hover:bg-elevated'"
      >
        <input :checked="account.presence.value === m" type="radio" name="presence" :value="m" class="sr-only" @change="setPresence(m)">
        <span class="mt-1.5 size-2.5 shrink-0 rounded-full" :style="{ background: SPECTRA_STATUS_COLOUR[PRESENCE_STATUS[m]] }" />
        <span class="min-w-0 flex-1">
          <span class="block text-sm font-medium text-highlighted">{{ $t(`spectra.mode.${m}`) }}</span>
          <span class="block text-[13px] text-muted">{{ $t(`spectra.mode.${m}Hint`) }}</span>
        </span>
        <UIcon v-if="account.presence.value === m" name="i-lucide-check" class="mt-0.5 size-4 shrink-0 text-primary" />
      </label>
    </fieldset>
    <p v-if="error" role="alert" class="mt-3 text-[13px] text-error">{{ error }}</p>

    <div class="mt-auto pt-8">
      <UButton color="neutral" variant="ghost" icon="i-lucide-log-out" class="-ml-2.5" :label="$t('spectra.signOut')" @click="account.logout()" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { PresenceMode } from '~/composables/useSpectraAccount'

const MODES: PresenceMode[] = ['visible', 'dnd', 'hidden']

const account = useSpectraAccount()
const busy = ref(false)
const error = ref('')

async function setPresence(mode: PresenceMode) {
  const before = account.presence.value
  busy.value = true
  error.value = ''
  account.presence.value = mode
  try {
    await account.api('POST', '/api/presence', { mode })
  } catch (e) {
    account.presence.value = before
    error.value = errorText(e)
  } finally {
    busy.value = false
  }
}

async function openProfile() {
  try {
    await openExternal(await invoke<string>('spectra_profile_url', { username: account.user.value?.username }))
  } catch (e) {
    error.value = errorText(e)
  }
}
</script>
