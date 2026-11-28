<template>
  <div class="flex h-full flex-col border-t border-default bg-default">
    <div class="flex shrink-0 gap-1 border-b border-default px-6" role="tablist">
      <button
        v-for="item in TABS"
        :id="`create-tab-${item.key}`"
        :key="item.key"
        type="button"
        role="tab"
        :aria-selected="tab === item.key"
        :aria-controls="`create-panel-${item.key}`"
        class="-mb-px flex shrink-0 items-center gap-1.5 border-b-2 px-3 py-3 text-sm font-medium transition-colors disabled:opacity-50"
        :class="tab === item.key ? 'border-primary text-highlighted' : 'border-transparent text-muted hover:text-highlighted'"
        :disabled="busy && tab !== item.key"
        @click="tab = item.key"
      >
        <UIcon :name="item.icon" class="size-4" />
        {{ $t(`create.tabs.${item.key}`) }}
      </button>
    </div>

    <div
      v-for="item in TABS"
      v-show="tab === item.key"
      :id="`create-panel-${item.key}`"
      :key="item.key"
      role="tabpanel"
      :aria-labelledby="`create-tab-${item.key}`"
      class="min-h-0 flex-1"
    >
      <CreateOwn v-if="item.key === 'own'" @busy="busy = $event" @created="finish" />
      <!-- Opened on first visit and then kept, so a search survives switching tabs. -->
      <ModrinthBrowser
        v-else-if="item.key === 'modpack' && visited.modpack"
        :config="MODPACKS"
        @busy="busy = $event"
        @installed="instance => instance && finish({ instance })"
      />
      <CreateImport
        v-else-if="item.key === 'import' && visited.import"
        ref="importTab"
        :code="code"
        @busy="busy = $event"
        @created="finish"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import type { ContentInstalled, ContentWindowConfig } from '~/composables/useContentWindow'

definePageMeta({ layout: 'browser' })

type Tab = 'own' | 'modpack' | 'import'
const TABS: { key: Tab, icon: string }[] = [
  { key: 'own', icon: 'i-lucide-box' },
  { key: 'modpack', icon: 'i-lucide-package' },
  { key: 'import', icon: 'i-lucide-download' },
]
const MODPACKS: ContentWindowConfig = { kind: 'modpack', mode: 'createModpack' }

const tab = ref<Tab>('own')
const visited = reactive<Record<Tab, boolean>>({ own: true, modpack: false, import: false })
watch(tab, (key) => { visited[key] = true })

const busy = ref(false)
const code = ref('')
const importTab = ref<{ importPath: (path: string) => void }[] | null>(null)

const contentWindow = useContentWindow()
const createWindow = useCreateWindow()

// The main window takes it from here: it reloads the library and shows the
// new instance, so nothing needs to be confirmed in a window about to close.
let done = false
async function finish(payload: ContentInstalled) {
  done = true
  await contentWindow.announce(payload)
  await createWindow.close()
}

async function takeCode() {
  if (busy.value || done) return
  const given = await invoke<string | null>('take_create_code').catch(() => null)
  if (!given) return
  code.value = given
  tab.value = 'import'
}

// A code that came in the middle of an install waits for it to end.
watch(busy, takeCode)

const unlisten: UnlistenFn[] = []
onMounted(async () => {
  await takeCode()
  unlisten.push(
    await listen('create://code', takeCode),
    await getCurrentWebview().onDragDropEvent(async (event) => {
      if (event.payload.type !== 'drop' || busy.value) return
      const path = event.payload.paths.find(p => /\.(mrpack|zip)$/i.test(p))
      if (!path) return
      tab.value = 'import'
      await nextTick()
      importTab.value?.[0]?.importPath(path)
    }),
  )
})
onBeforeUnmount(() => unlisten.forEach(stop => stop()))
</script>
