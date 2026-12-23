<template>
  <div class="space-y-3">
    <div class="flex flex-wrap items-center gap-2">
      <nav class="flex min-w-0 flex-1 flex-wrap items-center gap-0.5 text-sm" :aria-label="$t('files.root')">
        <template v-for="(crumb, i) in crumbs" :key="crumb.rel">
          <UIcon v-if="i" name="i-lucide-chevron-right" class="size-3.5 text-dimmed" />
          <UButton color="neutral" variant="ghost" size="sm" :label="crumb.name" :disabled="i === crumbs.length - 1" @click="go(crumb.rel)" />
        </template>
      </nav>
      <UInput v-model="search" icon="i-lucide-search" variant="soft" size="sm" :placeholder="$t('files.search')" class="w-56" />
      <UButton icon="i-lucide-plus" color="neutral" variant="soft" size="sm" :label="$t('files.add')" @click="addFiles" />
      <UDropdownMenu :items="menu" :content="{ align: 'end' }">
        <UButton icon="i-lucide-ellipsis" color="neutral" variant="ghost" size="sm" square :loading="loading" :aria-label="$t('files.actions', { name: crumbs.at(-1)!.name })" />
      </UDropdownMenu>
    </div>

    <p v-if="error" role="alert" class="text-sm text-error">{{ error }}</p>
    <p v-else-if="!loading && !shown.length" class="py-16 text-center text-sm text-muted">{{ $t('files.empty') }}</p>
    <div v-else class="overflow-hidden rounded-xl border border-default">
      <div class="grid grid-cols-[minmax(0,1fr)_6rem_9rem_2rem] gap-3 border-b border-default bg-muted px-3 py-2 text-xs font-medium text-muted">
        <span>{{ $t('files.name') }}</span><span class="text-right">{{ $t('files.size') }}</span><span>{{ $t('files.modified') }}</span><span />
      </div>
      <div v-for="file in shown" :key="file.name" class="grid grid-cols-[minmax(0,1fr)_6rem_9rem_2rem] items-center gap-3 border-b border-default/50 px-3 py-1 text-sm last:border-0 hover:bg-muted">
        <button type="button" class="flex min-w-0 items-center gap-2.5 py-1 text-left" @click="openEntry(file)">
          <UIcon :name="iconOf(file)" class="size-4 shrink-0" :class="file.is_dir ? 'text-primary' : 'text-muted'" />
          <span class="truncate" :title="file.name">{{ file.name }}</span>
        </button>
        <span class="text-right text-xs tabular-nums text-muted">{{ file.is_dir ? '' : fileSize(file.size) }}</span>
        <span class="text-xs tabular-nums text-muted">{{ file.modified ? new Date(file.modified).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' }) : '' }}</span>
        <UDropdownMenu :items="actions(file)" :content="{ align: 'end' }">
          <UButton icon="i-lucide-ellipsis" color="neutral" variant="ghost" size="xs" square :aria-label="$t('files.actions', { name: file.name })" />
        </UDropdownMenu>
      </div>
    </div>

    <UModal :open="!!opened" :title="opened?.name" :ui="{ content: 'max-w-4xl' }" @update:open="closeFile">
      <template #body>
        <img v-if="opened?.image" :src="opened.image" :alt="opened.name" class="mx-auto max-h-[70vh] max-w-full object-contain [image-rendering:pixelated]">
        <textarea
          v-else-if="opened" v-model="opened.text" spellcheck="false" :aria-label="opened.name"
          class="h-[62vh] w-full resize-none rounded-lg bg-muted p-3 font-mono text-xs leading-relaxed text-default focus:outline-2 focus:outline-primary"
        />
      </template>
      <template v-if="opened && !opened.image" #footer>
        <div class="flex w-full justify-end gap-2">
          <UButton color="neutral" variant="ghost" :label="$t('common.close')" @click="closeFile" />
          <UButton :disabled="opened.text === opened.saved" :label="$t('common.save')" @click="saveFile" />
        </div>
      </template>
    </UModal>

    <UModal v-model:open="naming" :title="$t(`files.${named.action}`)" :ui="{ content: 'max-w-sm' }">
      <template #body>
        <form id="file-name" @submit.prevent="submitName">
          <UInput v-model="named.name" autofocus class="w-full" :aria-label="$t('files.name')" />
        </form>
      </template>
      <template #footer>
        <UButton type="submit" form="file-name" class="ml-auto" :disabled="!named.name.trim()" :label="$t('common.save')" />
      </template>
    </UModal>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { ask, open as pick } from '@tauri-apps/plugin-dialog'

interface Entry { name: string, path: string, is_dir: boolean, size: number, modified: number }

const props = defineProps<{ instanceId: string }>()
const toast = useToast()
const { t } = useI18n()

const rel = ref('')
const entries = ref<Entry[]>([])
const loading = ref(false)
const error = ref('')
const search = ref('')
const opened = ref<{ rel: string, name: string, image?: string, text: string, saved: string } | null>(null)

const IMAGE = /\.(png|jpe?g|gif|webp)$/i
const inFolder = (name: string) => (rel.value ? `${rel.value}/${name}` : name)
const crumbs = computed(() => {
  const parts = rel.value ? rel.value.split('/') : []
  return [{ name: t('files.root'), rel: '' }, ...parts.map((name, i) => ({ name, rel: parts.slice(0, i + 1).join('/') }))]
})
const shown = computed(() => {
  const query = search.value.trim().toLowerCase()
  return query ? entries.value.filter(e => e.name.toLowerCase().includes(query)) : entries.value
})
const iconOf = (file: Entry) => file.is_dir ? 'i-lucide-folder'
  : IMAGE.test(file.name) ? 'i-lucide-image'
    : /\.(jar|zip|gz|mrpack)$/i.test(file.name) ? 'i-lucide-file-archive' : 'i-lucide-file-text'

async function load() {
  loading.value = true
  error.value = ''
  const [id, folder] = [props.instanceId, rel.value]
  try {
    const list = await invoke<Entry[]>('files_list', { id, rel: folder })
    if (id === props.instanceId && folder === rel.value) entries.value = list
  } catch (e) {
    entries.value = []
    error.value = errorText(e)
  } finally {
    loading.value = false
  }
}

function go(folder: string) {
  rel.value = folder
  search.value = ''
  void load()
}

async function run(action: () => Promise<unknown>) {
  try {
    await action()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

function openEntry(file: Entry) {
  if (file.is_dir) return go(inFolder(file.name))
  const path = inFolder(file.name)
  if (IMAGE.test(file.name)) {
    opened.value = { rel: path, name: file.name, image: assetUrl(file.path), text: '', saved: '' }
    return
  }
  if (/\.(jar|zip|gz|mrpack|dat|dat_old|nbt|mca|lock|exe|dll|so|dylib)$/i.test(file.name)) {
    void run(() => invoke('reveal_in_explorer', { path: file.path }))
    return
  }
  void run(async () => {
    const text = await invoke<string>('files_read', { id: props.instanceId, rel: path })
    opened.value = { rel: path, name: file.name, text, saved: text }
  })
}

async function closeFile() {
  const file = opened.value
  if (file && file.text !== file.saved && !(await ask(t('files.discard'), { kind: 'warning' }))) return
  opened.value = null
}

const saveFile = () => run(async () => {
  const file = opened.value!
  const text = file.text
  await invoke('files_write', { id: props.instanceId, rel: file.rel, text })
  file.saved = text
  toast.add({ title: t('files.saved'), color: 'success' })
  await load()
})

const addFiles = () => run(async () => {
  const files = await pick({ multiple: true })
  if (!files?.length) return
  const taken = await invoke<string[]>('files_add', { id: props.instanceId, rel: rel.value, files })
  if (taken.length) toast.add({ title: t('files.taken', { names: taken.join(', ') }), color: 'warning' })
  await load()
})

const naming = ref(false)
const named = ref<{ action: 'rename' | 'newFolder' | 'newFile', name: string, from: string }>({ action: 'newFile', name: '', from: '' })

function askName(action: 'rename' | 'newFolder' | 'newFile', from = '') {
  named.value = { action, name: from, from }
  naming.value = true
}

const submitName = () => run(async () => {
  const { action, name, from } = named.value
  if (action === 'rename') await invoke('files_rename', { id: props.instanceId, rel: inFolder(from), name })
  else await invoke('files_create', { id: props.instanceId, rel: rel.value, name, folder: action === 'newFolder' })
  naming.value = false
  await load()
})

const remove = (file: Entry) => run(async () => {
  if (!(await ask(t('files.deleteAsk', { name: file.name }), { kind: 'warning' }))) return
  await invoke('files_delete', { id: props.instanceId, rel: inFolder(file.name) })
  await load()
})

const menu = computed(() => [[
  { label: t('files.newFolder'), icon: 'i-lucide-folder-plus', onSelect: () => askName('newFolder') },
  { label: t('files.newFile'), icon: 'i-lucide-file-plus', onSelect: () => askName('newFile') },
  { label: t('content.refresh'), icon: 'i-lucide-refresh-cw', onSelect: () => load() },
]])
const actions = (file: Entry) => [[
  { label: t('content.openLocation'), icon: 'i-lucide-folder-search', onSelect: () => run(() => invoke('reveal_in_explorer', { path: file.path })) },
  { label: t('files.rename'), icon: 'i-lucide-pencil', onSelect: () => askName('rename', file.name) },
  { label: t('common.remove'), icon: 'i-lucide-trash-2', color: 'error' as const, onSelect: () => remove(file) },
]]

watch(() => props.instanceId, () => go(''), { immediate: true })
</script>
