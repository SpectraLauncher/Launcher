<template>
  <div class="app flex h-full w-full">

      <nav class="flex w-16 shrink-0 flex-col items-center gap-1 pb-3 pt-1" :aria-label="$t('nav.home')">
        <UTooltip v-for="item in menu" :key="item.to" :text="$t(item.label)" :content="{ side: 'right' }">
          <NuxtLink
            :to="item.to"
            :aria-label="$t(item.label)"
            class="flex size-10 items-center justify-center rounded-xl text-muted transition-colors hover:bg-elevated hover:text-highlighted"
            exact-active-class="!bg-primary/15 !text-primary"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" v-html="item.icon"></svg>
          </NuxtLink>
        </UTooltip>
        <AddonSlot name="sidebar.menu" variant="rail" />

        <div class="my-2 h-px w-8 shrink-0 bg-(--ui-border-accented)" />

        <div class="flex min-h-0 w-full flex-1 flex-col items-center gap-1.5 overflow-y-auto [scrollbar-width:none]">
          <template v-if="instances.loading && !instances.loaded">
            <div v-for="n in 5" :key="`inst-sk-${n}`" class="size-10 shrink-0 animate-pulse rounded-xl bg-elevated" />
          </template>
          <SidebarInstanceItem
            v-for="instance in recent"
            :key="instance.id"
            :instance="instance"
          />
          <UTooltip :text="$t('nav.newInstance')" :content="{ side: 'right' }">
            <button
              type="button"
              :aria-label="$t('nav.newInstance')"
              class="flex size-10 shrink-0 items-center justify-center rounded-xl border border-dashed border-(--ui-border-accented) text-muted transition-colors hover:border-primary hover:text-primary"
              @click="openCreate()"
            >
              <UIcon name="i-lucide-plus" class="size-5" />
            </button>
          </UTooltip>
        </div>

        <AddonSlot name="sidebar.footer" variant="rail" />
        <UTooltip :text="$t(settingsItem.label)" :content="{ side: 'right' }">
          <NuxtLink
            :to="settingsItem.to"
            :aria-label="$t(settingsItem.label)"
            class="mt-1 flex size-10 items-center justify-center rounded-xl text-muted transition-colors hover:bg-elevated hover:text-highlighted"
            exact-active-class="!bg-primary/15 !text-primary"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" v-html="settingsItem.icon"></svg>
          </NuxtLink>
        </UTooltip>
      </nav>

      <main
        class="min-w-0 flex-1 overflow-hidden rounded-tl-xl border-l border-t border-default bg-default"
        :class="{ 'rounded-tr-xl border-r': spectra.hasRail.value }"
      >
        <slot />
      </main>

    <ExportInstanceModal />
    <ExportModListModal />
    <LinkModsModal />
    <BlockedModsModal />
    <OnboardingModal />
    <SyncAnnouncementModal />
    <AddonInstallModal />
    <ServerJoinModal />
    <WorldInviteModal />
    <WorldJoinModal />

    <Transition name="fade">
      <div v-if="dragging" class="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/70">
        <div class="flex flex-col items-center gap-3 rounded-2xl border-2 border-dashed border-primary/70 bg-elevated px-12 py-10 shadow-[0_24px_64px_rgba(0,0,0,0.5)]">
          <UIcon name="i-lucide-download" class="size-10 text-primary" />
          <p class="text-lg font-semibold">{{ $t('drop.title') }}</p>
          <p class="text-sm text-muted">{{ onInstance ? $t('drop.onInstance') : $t('drop.onHome') }}</p>
        </div>
      </div>
    </Transition>
	</div>
</template>

<style scoped>
.fade-enter-active, .fade-leave-active { transition: opacity 0.15s ease; }
.fade-enter-from, .fade-leave-to { opacity: 0; }
</style>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import type { UnlistenFn } from '@tauri-apps/api/event'
import type { Instance } from '~/types/launcher'

const addons = useAddonsStore()
const instances = useInstancesStore()
const accounts = useAccountStore()
const spectra = useSpectraAccount()
const router = useRouter()
const route = useRoute()
const toast = useToast()
const { t } = useI18n()
const { open: openCreate } = useCreateWindow()

onMounted(() => {
  instances.ensureLoaded()
  accounts.load()
})

const dragging = ref(false)
const currentInstanceId = computed(() => (route.path.startsWith('/instance/') ? String(route.params.id) : null))
const onInstance = computed(() => currentInstanceId.value !== null)

let unlistenDrop: UnlistenFn | null = null
onMounted(async () => {
  unlistenDrop = await getCurrentWebview().onDragDropEvent(async (event) => {
    const p = event.payload
    if (p.type === 'enter' || p.type === 'over') {
      dragging.value = true
    } else if (p.type === 'leave') {
      dragging.value = false
    } else if (p.type === 'drop') {
      dragging.value = false
      await handleDrop(p.paths)
    }
  })
})
onBeforeUnmount(() => unlistenDrop?.())

async function handleDrop(paths: string[]) {
  const wanted = paths.filter(p => /\.(mrpack|zip|jar|litematic|schem|schematic|nbt)$/i.test(p))
  if (!wanted.length) return
  try {
    const res = await invoke<{ instances: Instance[], added: number, skipped: number }>('import_dropped', {
      instanceId: currentInstanceId.value,
      paths: wanted,
    })
    if (res.instances.length) {
      await instances.load()
      toast.add({ title: t('drop.imported', { n: res.instances.length }), color: 'success' })
      const first = res.instances[0]
      if (first) router.push(`/instance/${first.id}`)
    }
    if (res.added) {
      toast.add({ title: t('drop.added', { n: res.added }), color: 'success' })
    }
    if (!res.instances.length && !res.added) {
      toast.add({ title: t('drop.nothing'), color: 'neutral' })
    }
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

interface MenuItem {
  to: string
  label: string
  icon: string
}

const allMenu: MenuItem[] = [
  {
    to: '/',
    label: 'nav.home',
    icon: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
  },
  {
    to: '/worlds',
    label: 'nav.worlds',
    icon: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a14 14 0 0 1 0 18 14 14 0 0 1 0-18z"/>',
  },
  {
    to: '/servers',
    label: 'nav.servers',
    icon: '<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01M7 16.5h.01"/>',
  },
  {
    to: '/screenshots',
    label: 'nav.screenshots',
    icon: '<rect x="3" y="3" width="18" height="18" rx="2.5"/><circle cx="8.5" cy="8.5" r="1.6"/><path d="M21 15l-5-5L5 21"/>',
  },
  {
    to: '/skins',
    label: 'nav.skins',
    icon: '<path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
  },
  {
    to: '/settings',
    label: 'nav.settings',
    icon: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>',
  },
]

// The list of servers is part of the website's catalog, which may be closed to this player.
const menu = computed(() => allMenu.filter(i => i.to !== '/settings' && (i.to !== '/servers' || addons.available)))
const settingsItem = allMenu.find(i => i.to === '/settings')!

const recent = computed(() =>
  [...instances.instances].sort((a, b) => (b.last_played || '').localeCompare(a.last_played || '')),
)
</script>
