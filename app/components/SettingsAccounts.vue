<template>
  <div>
    <div class="flex flex-wrap items-center gap-6 rounded-xl bg-muted p-4">
      <div class="flex shrink-0 flex-col items-center">
        <div class="h-64 w-40 overflow-hidden rounded-lg border border-default bg-default">
          <canvas ref="canvas" class="size-full cursor-grab active:cursor-grabbing" :aria-label="active ? $t('settings.accounts.skinOf', { name: active.username }) : undefined" role="img" />
        </div>
        <p class="mt-2 text-[13px] text-muted">{{ $t('settings.accounts.drag') }}</p>
      </div>
      <div class="min-w-0 flex-1">
        <template v-if="active">
          <p class="truncate text-[22px] font-semibold tracking-[-0.01em] text-highlighted">{{ active.username }}</p>
          <p class="mt-0.5 text-[13px] text-muted">{{ $t('settings.accounts.activeLine', { kind: kindOf(active) }) }}</p>
        </template>
        <p v-else class="text-sm text-muted">{{ $t('settings.accounts.noAccounts') }}</p>
        <div class="mt-5 flex flex-wrap gap-2">
          <UButton icon="i-lucide-log-in" :label="$t('settings.accounts.addMicrosoft')" :loading="signingIn" @click="signIn" />
          <UButton icon="i-lucide-plus" color="neutral" variant="soft" :label="$t('settings.accounts.offline')" @click="() => { adding = true }" />
          <UButton v-if="active?.kind === 'microsoft'" icon="i-lucide-shirt" color="neutral" variant="soft" :label="$t('settings.accounts.skins')" to="/skins" />
        </div>
        <p v-if="error" role="alert" class="mt-3 text-[13px] wrap-anywhere text-error">{{ error }}</p>
      </div>
    </div>

    <SettingsGroup id="setting-accounts" :title="$t('settings.accounts.yours')" class="!mt-7">
      <template #actions>
        <UButton icon="i-lucide-refresh-cw" color="neutral" variant="soft" size="sm" :loading="accounts.loading" :label="$t('settings.refresh')" @click="accounts.load()" />
      </template>
      <p v-if="!list.length" class="text-[13px] text-muted">{{ $t('settings.accounts.noAccounts') }}</p>
      <ul v-else class="space-y-1.5">
        <li
          v-for="acc in list"
          :key="acc.uuid"
          class="flex items-center gap-4 rounded-xl border px-4 py-3"
          :class="acc.uuid === accounts.activeUuid ? 'border-primary bg-primary/5' : 'border-transparent bg-muted'"
        >
          <UAvatar :src="avatarOf(acc)" :alt="acc.username" size="lg" class="rounded-lg" />
          <div class="min-w-0 flex-1">
            <p class="flex items-center gap-2">
              <span class="truncate text-sm font-medium text-highlighted">{{ acc.username }}</span>
              <UBadge v-if="acc.uuid === accounts.activeUuid" color="primary" variant="subtle" size="sm" :label="$t('settings.accounts.active')" />
            </p>
            <p class="truncate text-[13px] text-muted">{{ kindOf(acc) }} · <span class="font-mono text-xs">{{ acc.uuid }}</span></p>
          </div>
          <UButton v-if="acc.uuid !== accounts.activeUuid" size="sm" color="neutral" variant="soft" :label="$t('settings.accounts.setActive')" @click="run(() => accounts.setActive(acc.uuid))" />
          <UButton
            icon="i-lucide-trash-2"
            size="sm"
            color="neutral"
            variant="ghost"
            class="hover:text-error"
            :class="{ 'text-error': confirming === acc.uuid }"
            :label="confirming === acc.uuid ? $t('settings.accounts.removeConfirm') : undefined"
            :aria-label="`${$t('settings.accounts.remove')}: ${acc.username}`"
            :title="$t('settings.accounts.remove')"
            @click="remove(acc.uuid)"
            @blur="confirming = ''"
          />
        </li>
      </ul>
    </SettingsGroup>

    <UModal v-model:open="adding" :title="$t('settings.accounts.offline')" :ui="{ content: 'max-w-sm' }">
      <template #body>
        <form id="offline-account" class="space-y-3" @submit.prevent="addOffline">
          <UFormField :label="$t('settings.accounts.offlineUsername')" :error="name && !valid ? $t('settings.accounts.nameRule') : undefined">
            <UInput v-model="name" autofocus placeholder="Steve" maxlength="16" class="w-full" />
          </UFormField>
          <p class="text-[13px] text-muted">{{ $t('settings.accounts.offlineHint') }}</p>
          <p v-if="addError" role="alert" class="text-[13px] text-error">{{ addError }}</p>
        </form>
      </template>
      <template #footer>
        <div class="flex w-full justify-end gap-2">
          <UButton color="neutral" variant="ghost" :label="$t('common.cancel')" @click="() => { adding = false }" />
          <UButton type="submit" form="offline-account" icon="i-lucide-plus" :label="$t('settings.accounts.add')" :disabled="!valid" :loading="busy" />
        </div>
      </template>
    </UModal>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { Account, PlayerSkin } from '~/types/launcher'

const { t } = useI18n()
const accounts = useAccountStore()
const list = computed(() => accounts.accounts)
const active = computed(() => accounts.activeAccount)
const avatarOf = (acc: Account) => acc.kind === 'microsoft' ? `https://crafatar.com/avatars/${acc.uuid}?overlay` : undefined
const kindOf = (acc: Account) => t(acc.kind === 'microsoft' ? 'settings.accounts.kindMicrosoft' : 'settings.accounts.kindOffline')

const error = ref('')
async function run(fn: () => Promise<unknown>) {
  error.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = errorText(e)
  }
}

const signingIn = ref(false)
async function signIn() {
  signingIn.value = true
  await run(() => accounts.login())
  signingIn.value = false
}

const confirming = ref('')
function remove(uuid: string) {
  if (confirming.value !== uuid) {
    confirming.value = uuid
    return
  }
  confirming.value = ''
  run(() => accounts.remove(uuid))
}

const adding = ref(false)
const name = ref('')
const addError = ref('')
const busy = ref(false)
const valid = computed(() => /^\w{3,16}$/.test(name.value.trim()))
watch(adding, (on) => { if (on) name.value = addError.value = '' })
async function addOffline() {
  if (!valid.value) return
  busy.value = true
  addError.value = ''
  try {
    await accounts.loginOffline(name.value.trim())
    adding.value = false
  } catch (e) {
    addError.value = errorText(e)
  } finally {
    busy.value = false
  }
}

// --- skin ------------------------------------------------------------------------
const canvas = ref<HTMLCanvasElement | null>(null)
// eslint-disable-next-line @typescript-eslint/no-explicit-any
let viewer: any = null

async function showSkin() {
  if (!viewer) return
  const acc = active.value
  try {
    if (acc?.kind === 'microsoft') {
      const { skin, slim } = await invoke<PlayerSkin>('get_player_skin', { uuid: acc.uuid })
      // Another account was picked while this one was on its way.
      if (acc.uuid !== active.value?.uuid) return
      if (skin) return await viewer?.loadSkin(skin, { model: slim ? 'slim' : 'default' })
    }
    const [steve] = await invoke<{ url: string }[]>('list_default_skins')
    if (steve) await viewer?.loadSkin(await invoke<string>('fetch_skin_data_url', { url: steve.url }))
  } catch {
    viewer?.loadSkin(null)
  }
}
onMounted(async () => {
  if (!accounts.accounts.length) accounts.load()
  const { SkinViewer } = await import('skinview3d')
  if (!canvas.value) return
  viewer = new SkinViewer({ canvas: canvas.value, width: 160, height: 256 })
  viewer.zoom = 0.85
  viewer.playerObject.rotation.y = -0.4
  viewer.controls.enablePan = false
  viewer.controls.enableZoom = false
  showSkin()
})
watch(() => active.value?.uuid, showSkin)
onBeforeUnmount(() => {
  viewer?.dispose?.()
  viewer = null
})
</script>
