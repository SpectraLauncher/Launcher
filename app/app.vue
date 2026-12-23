<template>
  <UApp class="overflow-hidden">
    <Teleport to="body">
      <div
        data-tauri-drag-region
        class="pointer-events-auto fixed inset-x-0 top-0 z-[100] flex h-10 items-center gap-3 bg-(--mk-chrome) pr-2 text-sm text-toned select-none"
        :class="[isMac ? 'pl-[80px]' : '', DIM, panel.isOpen.value ? 'after:opacity-100' : 'after:opacity-0']"
        @pointerdown.self.stop
      >
        <div v-if="!isMac" data-tauri-drag-region class="flex w-16 shrink-0 justify-center">
          <img src="/logo-transparent.png" alt="" class="pointer-events-none h-5 object-contain" />
        </div>
        <span v-if="isContentWindow || booting" data-tauri-drag-region class="truncate font-medium text-highlighted">{{ windowTitle }}</span>
        <UInput
          v-else
          ref="searchInput"
          v-model="librarySearch"
          icon="i-lucide-search"
          size="sm"
          variant="soft"
          :placeholder="$t('library.search')"
          class="w-72"
          :ui="{ base: 'bg-elevated/70 hover:bg-elevated focus:bg-elevated' }"
          style="-webkit-app-region: no-drag"
          @update:model-value="onLibrarySearch"
          @keydown.esc="librarySearch = ''; searchInput?.inputRef?.blur()"
        >
          <template #trailing>
            <span v-if="!librarySearch" class="pointer-events-none flex gap-0.5">
              <UKbd value="meta" size="sm" />
              <UKbd value="k" size="sm" />
            </span>
          </template>
        </UInput>
        <div data-tauri-drag-region class="flex-1 self-stretch" />
        <div class="flex items-center gap-2">
          <template v-if="!isContentWindow && !booting">
            <AddonSlot name="titlebar" variant="icon" />
            <TitlebarActivity />
            <JobsButton />
            <AccountButton v-if="!spectra.hasRail.value" />
          </template>
          <WindowControls v-if="!isMac" />
        </div>
      </div>

      <NuxtLoadingIndicator color="var(--ui-primary)" error-color="var(--ui-error)" />
    </Teleport>

    <div class="h-10" />

    <div class="relative h-[calc(100vh-2.5rem)] w-screen overflow-hidden bg-(--mk-chrome) text-default">

      <div
        v-if="themeBackground"
        class="pointer-events-none absolute inset-0 bg-cover bg-center opacity-30"
        :style="{ backgroundImage: `url('${themeBackground}')` }"
      />

      <div class="relative z-[1] flex h-full flex-col">
        <div
          v-if="!isContentWindow && spectra.user.value?.emailVerified === false"
          role="status"
          class="relative flex shrink-0 flex-wrap items-center justify-center gap-x-3 gap-y-1 border-b border-amber-400/25 bg-amber-400/10 px-4 py-2 text-center text-xs text-amber-100"
          :class="[DIM, panel.isOpen.value ? 'after:opacity-100' : 'after:opacity-0']"
        >
          <UIcon name="i-lucide-mail-warning" class="size-4 shrink-0" />
          <span>{{ t('spectra.verifyEmailWarning') }}</span>
          <button type="button" class="font-semibold underline underline-offset-2 hover:text-white" @click="openAccountSettings">
            {{ t('spectra.verifyEmailAction') }}
          </button>
        </div>

        <div class="flex min-h-0 flex-1">
          <!-- clip, not hidden: focusing a field in the panel as it slides in must not scroll the app. -->
          <div class="relative min-w-0 flex-1 overflow-clip">
            <NuxtLayout :inert="panel.isOpen.value">
              <NuxtPage />
            </NuxtLayout>

            <PeoplePanel v-if="!isContentWindow" />
          </div>

          <PeopleRail v-if="!isContentWindow && !booting && spectra.hasRail.value" />
        </div>
      </div>
    </div>

    <ModGradePackWarning />

    <template v-if="!isContentWindow">
      <AddonMains />
      <CrashReportModal />
      <SandboxFailedModal />
      <StartupUpdate />
      <CloudSyncConflictModal />
      <DataFolderMissing />
    </template>
  </UApp>
</template>

<script setup lang="ts">
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { emitTo, listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'

/** Darkens the bars above the page while the people panel is open; they stay clickable. */
const DIM = "after:pointer-events-none after:absolute after:inset-0 after:bg-black/60 after:transition-opacity after:duration-200 after:content-['']"

const panel = useAccountPanel()
const { t, locale } = useI18n()
const theme = useThemeStore()
const toast = useToast()

const route = useRoute()
const isAddonWindow = computed(() => route.path.startsWith('/addon-window'))
const isConsoleWindow = computed(() => route.path.startsWith('/console'))
const isContentWindow = computed(() => route.path.startsWith('/browser') || route.path.startsWith('/create') || route.path.startsWith('/chat') || route.path.startsWith('/server-pack') || isAddonWindow.value || isConsoleWindow.value)
const windowTitle = computed(() => {
  if (isAddonWindow.value) {
    const addon = addons.active.find(a => a.id === route.query.addon)
    const win = addon?.windows.find(w => w.id === route.query.window)
    return addon && win ? `${win.title} — ${addon.name}` : 'Spectra'
  }
  if (isConsoleWindow.value) return t('logs.window')
  if (route.path.startsWith('/create')) return t('create.title')
  if (route.path.startsWith('/chat')) return t('chat.title')
  if (route.path.startsWith('/server-pack')) return t('serverPack.title')
  return isContentWindow.value ? 'Spectra — content' : 'Spectra Launcher'
})

const librarySearch = useState('library-search', () => '')
const searchInput = ref<{ inputRef?: HTMLInputElement } | null>(null)
defineShortcuts({ meta_k: { usingInput: true, handler: () => searchInput.value?.inputRef?.focus() } })
function onLibrarySearch() {
  if (route.path !== '/') router.push('/')
}

const { platform } = usePlatform()
const isMac = computed(() => platform.value === 'macos')

const activity = useActivityCenter()
const jobs = useJobs()
const instances = useInstancesStore()
const router = useRouter()
const mc = useMinecraftLaunch()
const updater = useAutoUpdate()
const booting = computed(() => !isContentWindow.value && updater.gate.value !== 'done')

// The content browser is a second window running the same app. Only the main
// window owns the update — otherwise opening the browser would kick off its own
// check and could restart the launcher out from under someone mid-browse.
const bootGate = () => (isContentWindow.value ? Promise.resolve() : updater.updateOnStartup())
const telemetry = useTelemetry()
const createWindow = useCreateWindow()
const curseforge = useCurseforge()
const blockedModal = useBlockedModsModal()
const spectra = useSpectraAccount()
const spectraNotifications = useSpectraNotifications()
const cloud = useCloudSync()
const updateTray = useTray()
const addons = useAddonsStore()
const addonInstall = useAddonInstall()
const serverJoin = useServerJoin()
const friendWorld = useFriendWorld()

initAddonBridge({
  toast: value => toast.add(value),
  navigate: (addonId, page) => {
    if (isContentWindow.value) emitTo('main', 'addon://navigate', { addonId, page }).catch(() => {})
    else router.push(`/addon/${addonId}/${page}`)
  },
  launch: instanceId => (isContentWindow.value ? emitTo('main', 'addon://launch', instanceId) : mc.launch(instanceId)),
  locale: () => locale.value,
  theme: () => ({ mode: theme.mode, accent: theme.accent }),
  addonName: id => addons.addons.find(a => a.id === id)?.name ?? id,
  openUrl: url => openExternal(url),
  t: (key, params) => t(key, params ?? {}),
})

let knownInstances: Set<string> | null = null
watch(() => (instances.loaded ? instances.instances.map(i => i.id) : null), (ids) => {
  if (!ids || isContentWindow.value) return
  if (knownInstances) {
    for (const id of ids) {
      if (!knownInstances.has(id)) broadcastAddonEvent('instance:created', { instanceId: id })
    }
    for (const id of knownInstances) {
      if (!ids.includes(id)) broadcastAddonEvent('instance:removed', { instanceId: id })
    }
  }
  knownInstances = new Set(ids)
})

const themeBackground = computed(() => {
  const picked = addons.themes.find(t => t.key === theme.addonTheme)
  return picked?.background ? convertFileSrc(picked.background) : null
})

watch(
  () => (addons.loaded ? addons.themes.find(t => t.key === theme.addonTheme)?.tint ?? null : undefined),
  (tint) => {
    if (tint !== undefined) theme.syncTint(tint)
  },
  { immediate: true },
)

// The tray menu speaks the launcher's language.
watch(locale, () => { if (!isContentWindow.value) updateTray() })

async function openAccountSettings() {
  const url = await invoke<string>('spectra_account_settings_url')
  await openExternal(url)
}

function refreshAccount() {
  if (spectra.hasRail.value) spectra.refresh()
}

let accountRefreshTimer: ReturnType<typeof setInterval> | null = null
let cloudTimer: ReturnType<typeof setInterval> | null = null

const contentWindow = useContentWindow()

let unlistenContent: UnlistenFn | null = null
let unlistenShare: UnlistenFn | null = null
let unlistenAccount: UnlistenFn | null = null
let unlistenAuthFailed: UnlistenFn | null = null
let unlistenLaunch: UnlistenFn | null = null
let unlistenCloudExit: UnlistenFn | null = null
let unlistenAddon: UnlistenFn | null = null
const addonUnlisteners: UnlistenFn[] = []
onMounted(async () => {
  await bootGate()

  addons.load().catch(() => {})
  await addons.checkAvailable()
  if (!isContentWindow.value && addons.available) {
    addons.checkRevoked()
      .then((names) => {
        if (names.length) toast.add({ title: t('addons.revokedToast', { names: names.join(', ') }), color: 'error' })
      })
      .catch(() => {})
    addons.checkUpdates()
      .then((updates) => {
        if (updates.length) toast.add({ title: t('addons.updatesFound', { n: updates.length }), color: 'info' })
      })
      .catch(() => {})
  }
  addonUnlisteners.push(
    await listen<{ name: string; payload: Record<string, unknown> }>('addon://event', (e) => {
      emitAddonEvent(e.payload.name, e.payload.payload)
    }),
    await listen<{ instance_id: string; code: number | null }>('mc://exited', (e) => {
      emitAddonEvent('game:exit', { instanceId: e.payload.instance_id, code: e.payload.code })
      if (!isContentWindow.value) void instances.load()
    }),
  )
  if (!isContentWindow.value) {
    addonUnlisteners.push(
      await listen<{ addonId: string; page: string }>('addon://navigate', (e) => {
        router.push(`/addon/${e.payload.addonId}/${e.payload.page}`)
      }),
      await listen<string>('addon://launch', (e) => {
        mc.launch(e.payload).catch(() => {})
      }),
    )
    unlistenAddon = await listen<string>('addon://open', async (e) => {
      await invoke('take_pending_addon').catch(() => {})
      if (await addons.checkAvailable()) addonInstall.fromCatalog(e.payload)
    })
    const pendingAddon = await invoke<string | null>('take_pending_addon')
    if (pendingAddon && addons.available) addonInstall.fromCatalog(pendingAddon)

    addonUnlisteners.push(await listen<string>('server://open', async (e) => {
      await invoke('take_pending_server').catch(() => {})
      void serverJoin.show(e.payload)
    }))
    const pendingServer = await invoke<string | null>('take_pending_server')
    if (pendingServer) void serverJoin.show(pendingServer)
    friendWorld.attach().then(stop => addonUnlisteners.push(stop)).catch(() => {})
  }

  if (!isContentWindow.value) {
    unlistenShare = await listen<string>('share://open', async (e) => {
      await invoke('take_pending_share').catch(() => {})
      createWindow.openWithCode(e.payload)
    })
    const pending = await invoke<string | null>('take_pending_share')
    if (pending) createWindow.openWithCode(pending)
  }

  unlistenLaunch = await listen<string>('launch://open', async (e) => {
    await invoke('take_pending_launch').catch(() => {})
    playInstance(e.payload)
  })
  const pendingLaunch = await invoke<string | null>('take_pending_launch')
  if (pendingLaunch) playInstance(pendingLaunch)

  if (!isContentWindow.value) {
    unlistenCloudExit = await listen('mc://exited', () => { void cloud.tick().catch(() => {}) })
  }

  unlistenAccount = await listen('spectra://account', async () => {
    await spectra.refresh()
    addons.checkAvailable()
    void cloud.tick().catch(() => {})
    spectraNotifications.start()
    spectra.linkMinecraft()
  })
  if (!isContentWindow.value) {
    unlistenAuthFailed = await listen<{ message: string }>('spectra://auth-failed', (e) => {
      toast.add({ title: t('spectra.signInFailed'), description: e.payload.message, color: 'error' })
    })
  }

  if (!isContentWindow.value) {
    unlistenContent = await contentWindow.onInstalled(async ({ instance, failed, needsCurseforge, warning }) => {
      await instances.load()
      if (!instance) return
      router.push(`/instance/${instance.id}`)
      if (warning) toast.add({ title: warning, color: 'warning' })
      if (needsCurseforge) toast.add({ title: t('share.needsCurseforge', { n: needsCurseforge }), color: 'warning' })
      if (failed?.length) toast.add({ title: t('share.someFailed', { n: failed.length }), description: failed.join(', '), color: 'warning' })
      const blocked = await curseforge.getBlocked(instance.id).catch(() => [])
      if (blocked.length) blockedModal.open(instance.id)
    })
  }
})
onBeforeUnmount(() => {
  unlistenShare?.()
  unlistenAccount?.()
  unlistenAuthFailed?.()
  unlistenLaunch?.()
  unlistenCloudExit?.()
  unlistenContent?.()
  unlistenAddon?.()
  for (const unlisten of addonUnlisteners) unlisten()
})

async function playInstance(instanceId: string) {
  await instances.ensureLoaded()
  if (!instances.instances.some(i => i.id === instanceId)) return
  await router.push(`/instance/${instanceId}`)
  mc.launch(instanceId).catch(() => {  })
}

onMounted(async () => {
  // Returns immediately when there is nothing to install; when there is, the
  // launcher restarts and none of this runs.
  await bootGate()

  activity.attach()
  instances.ensureLoaded()
  telemetry.init()
  if (!isContentWindow.value) {
    jobs.attach().then(stop => addonUnlisteners.push(stop)).catch(() => {})
    updateTray()
    invoke<boolean>('in_onedrive').then((inside) => {
      if (inside) toast.add({ title: t('settings.launcher.onedrive'), color: 'warning', duration: 20_000 })
    }).catch(() => {})
    accountRefreshTimer = setInterval(() => {
      if (spectra.user.value?.emailVerified === false) refreshAccount()
    }, 60_000)
    window.addEventListener('focus', refreshAccount)
    await cloud.load().catch(() => {})
    cloudTimer = setInterval(() => { void cloud.tick().catch(() => {}) }, 180_000)
    window.addEventListener('focus', refreshCloud)
  }
  spectra.refresh().then(() => {
    if (!isContentWindow.value) void cloud.tick().catch(() => {})
    if (!spectra.isSignedIn.value) return
    spectraNotifications.start()
    spectra.linkMinecraft()
  })
})
onBeforeUnmount(() => {
  activity.detach()
  spectraNotifications.stop()
  if (accountRefreshTimer) clearInterval(accountRefreshTimer)
  if (cloudTimer) clearInterval(cloudTimer)
  window.removeEventListener('focus', refreshAccount)
  window.removeEventListener('focus', refreshCloud)
})

function refreshCloud() {
  void cloud.tick().catch(() => {})
}
</script>
