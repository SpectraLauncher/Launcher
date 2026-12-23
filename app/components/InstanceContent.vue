<template>
  <div class="space-y-4">
    <div class="flex flex-wrap items-center gap-2">
      <div class="flex flex-wrap items-center gap-0.5 rounded-lg bg-muted p-0.5 ring-1 ring-inset ring-(--ui-border)" role="radiogroup" :aria-label="$t('instance.tabs.content')">
        <button
          v-for="k in kindTabs"
          :key="k.key"
          type="button"
          role="radio"
          :aria-checked="kind === k.key"
          class="flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[13px] font-medium transition-colors"
          :class="kind === k.key
            ? 'bg-accented text-highlighted'
            : 'text-muted hover:text-highlighted'"
          @click="kind = k.key"
        >
          <UIcon :name="k.icon" class="size-3.5" />
          {{ $t(k.label) }}
          <span v-if="counts[k.key]" class="tabular-nums text-dimmed">{{ counts[k.key] }}</span>
        </button>
      </div>

      <div class="flex grow items-center gap-2">
        <UInput
          v-model="search"
          icon="i-lucide-search"
          variant="soft"
          :placeholder="$t('content.searchPlaceholder')"
          class="w-40 grow"
        />
        <UPopover v-if="mods.length" :content="{ align: 'end' }">
          <UButton
            icon="i-lucide-list-filter"
            :color="filtersOn ? 'primary' : 'neutral'"
            variant="soft"
            square
            :aria-label="$t('modrinth.filters')"
            :title="$t('modrinth.filters')"
          />
          <template #content>
            <div class="w-64 space-y-3 p-3">
              <UFormField :label="$t('content.side.label')">
                <USelect v-model="side" :items="sideItems" class="w-full" />
              </UFormField>
              <UFormField :label="$t('export.author')">
                <USelectMenu v-model="author" value-key="value" :items="authorItems" class="w-full" />
              </UFormField>
              <UButton v-if="filtersOn" size="xs" color="neutral" variant="ghost" icon="i-lucide-x" :label="$t('modrinth.clearPicked')" @click="clearFilters" />
            </div>
          </template>
        </UPopover>
        <UButton icon="i-lucide-plus" color="neutral" variant="soft" :label="$t('modrinth.add')" @click="openBrowser" />
        <UButton
          v-if="updateCount"
          icon="i-lucide-circle-arrow-up"
          color="primary"
          variant="soft"
          :loading="updatingAll"
          :label="$t('mods.updateAll', { n: updateCount })"
          @click="updatesOpen = true"
        />
        <UButton
          v-if="blockedCount"
          icon="i-lucide-file-warning"
          color="warning"
          variant="soft"
          :label="$t('blocked.resolve', { n: blockedCount })"
          @click="openBlocked"
        />
        <UDropdownMenu :items="moreItems" :content="{ align: 'end' }">
          <UButton icon="i-lucide-ellipsis" color="neutral" variant="ghost" square :loading="loading || linking" :aria-label="$t('content.refresh')" />
        </UDropdownMenu>
      </div>
    </div>

    <p v-if="error" class="text-sm text-error">{{ error }}</p>

    <div v-if="conflicts.length" class="rounded-lg border border-amber-500/40 bg-amber-500/10 p-3">
      <div class="flex items-center gap-1.5 text-sm font-medium text-amber-300">
        <UIcon name="i-lucide-triangle-alert" class="size-4" />
        {{ $t('conflicts.title', { n: conflicts.length }) }}
      </div>
      <ul class="mt-1 space-y-0.5 text-xs text-amber-200/80">
        <li v-for="c in conflicts" :key="c.filename + c.kind">
          {{ c.name }} — {{ c.kind === 'loader' ? $t('conflicts.loader', { detail: c.detail }) : $t('conflicts.duplicate') }}
        </li>
      </ul>
    </div>

    <div v-if="loading" class="overflow-hidden rounded-xl border border-default">
      <div v-for="n in 8" :key="`mod-sk-${n}`" class="flex items-center gap-3 border-b border-default/50 px-3 py-2.5 last:border-0">
        <div class="size-9 shrink-0 animate-pulse rounded-lg bg-elevated" />
        <div class="min-w-0 flex-1 space-y-2">
          <div class="h-3.5 w-1/3 animate-pulse rounded bg-elevated" />
          <div class="h-2.5 w-1/2 animate-pulse rounded bg-elevated" />
        </div>
        <div class="h-3 w-16 shrink-0 animate-pulse rounded bg-elevated" />
      </div>
    </div>

    <div v-else-if="!ofKind.length" class="flex flex-col items-center justify-center gap-3 py-16 text-center">
      <UIcon :name="kindIcon(browserKind)" class="size-10 text-neutral-600" />
      <p class="max-w-sm text-sm text-muted">{{ $t(kind === 'mod' || kind === 'all' ? 'instance.modsHint' : kind === 'schematic' ? 'content.schematicsHint' : 'content.empty') }}</p>
      <UButton icon="i-lucide-package-search" :label="$t('modrinth.add')" @click="openBrowser" />
    </div>

    <div v-else-if="!filtered.length" class="py-12 text-center text-sm text-muted">{{ $t('modrinth.noResults') }}</div>

    <template v-else>
      <div class="overflow-hidden rounded-xl border border-default">
        <div class="grid grid-cols-[auto_2.75rem_minmax(0,1fr)_8rem_7rem_6rem_auto] items-center gap-3 border-b border-default bg-muted px-3 py-2 text-[11px] font-medium tracking-wide text-neutral-500 uppercase">
          <span />
          <button type="button" class="flex items-center justify-center gap-1 transition hover:text-neutral-200" :class="{ 'text-primary': sortCol === 'state' }" @click="toggleSort('state')">
            {{ $t('mods.col.enabled') }}
            <UIcon :name="sortIcon('state')" class="size-3" :class="{ 'opacity-30': sortCol !== 'state' }" />
          </button>
          <button type="button" class="flex items-center gap-1 transition hover:text-neutral-200" :class="{ 'text-primary': sortCol === 'name' }" @click="toggleSort('name')">
            {{ $t('mods.col.name') }}
            <UIcon :name="sortIcon('name')" class="size-3" :class="{ 'opacity-30': sortCol !== 'name' }" />
          </button>
          <button type="button" class="flex items-center gap-1 transition hover:text-neutral-200" :class="{ 'text-primary': sortCol === 'version' }" @click="toggleSort('version')">
            {{ $t('mods.col.version') }}
            <UIcon :name="sortIcon('version')" class="size-3" :class="{ 'opacity-30': sortCol !== 'version' }" />
          </button>
          <button type="button" class="flex items-center gap-1 transition hover:text-neutral-200" :class="{ 'text-primary': sortCol === 'updated' }" @click="toggleSort('updated')">
            {{ $t('mods.col.updated') }}
            <UIcon :name="sortIcon('updated')" class="size-3" :class="{ 'opacity-30': sortCol !== 'updated' }" />
          </button>
          <button type="button" class="flex items-center justify-center gap-1 transition hover:text-neutral-200" :class="{ 'text-primary': sortCol === 'update' }" :title="$t('mods.col.update')" @click="toggleSort('update')">
            <UIcon name="i-lucide-circle-arrow-up" class="size-3.5" />
            <UIcon :name="sortIcon('update')" class="size-3" :class="{ 'opacity-30': sortCol !== 'update' }" />
          </button>
          <span />
        </div>

        <template v-for="row in paged" :key="row.group !== undefined ? `group/${row.group}` : `${row.mod.kind}/${row.mod.filename}`">
        <div v-if="row.group !== undefined" class="flex items-center gap-3 border-b border-default/50 bg-muted/60 px-3 py-1.5 last:border-0">
          <USwitch
            v-if="row.group"
            :model-value="row.mods.some(m => m.enabled)"
            :aria-label="$t('mods.groups.toggle', { name: row.group })"
            :title="$t('mods.groups.toggle', { name: row.group })"
            @update:model-value="toggleGroup(row.mods, $event)"
          />
          <button type="button" class="flex min-w-0 flex-1 items-center gap-2 py-1 text-left text-[13px] font-semibold text-highlighted" :aria-expanded="!closed.has(row.group)" @click="toggleClosed(row.group)">
            <UIcon name="i-lucide-chevron-down" class="size-4 shrink-0 text-muted transition-transform" :class="{ '-rotate-90': closed.has(row.group) }" />
            <span class="truncate">{{ row.group || $t('mods.groups.rest') }}</span>
            <span class="font-normal tabular-nums text-dimmed">{{ row.mods.length }}</span>
          </button>
          <UButton v-if="row.group" icon="i-lucide-pencil" color="neutral" variant="ghost" size="xs" :aria-label="`${$t('mods.groups.edit')}: ${row.group}`" :title="$t('mods.groups.edit')" @click="editGroup(row.group)" />
        </div>
        <div
          v-for="m in row.mod ? [row.mod] : []"
          :key="m.filename"
          class="grid grid-cols-[auto_2.75rem_minmax(0,1fr)_8rem_7rem_6rem_auto] items-center gap-3 border-b border-default/50 px-3 py-2 transition last:border-0 hover:bg-muted"
          :class="{ 'opacity-55': !m.enabled }"
        >
          <div class="flex justify-center">
            <USwitch
              :model-value="m.enabled"
              :title="m.enabled ? $t('mods.disable') : $t('mods.enable')"
              @update:model-value="toggle(m, $event)"
            />
          </div>
          <img v-if="contentIconUrl(m)" :src="contentIconUrl(m)" loading="lazy" class="size-9 rounded-lg object-cover" :alt="m.name ?? m.filename" />
          <div v-else class="flex size-9 items-center justify-center rounded-lg bg-elevated">
            <UIcon :name="kindIcon(m.kind)" class="size-4.5 text-neutral-500" />
          </div>

          <div class="min-w-0">
            <div class="group/n flex items-center gap-1">
              <span class="truncate font-medium" :title="m.filename">{{ m.name ?? m.filename }}</span>
              <UButton
                v-if="m.project_id"
                icon="i-lucide-external-link"
                color="neutral"
                variant="ghost"
                size="xs"
                class="shrink-0 opacity-0 transition group-hover/n:opacity-100"
                :title="$t('mods.openPage')"
                @click="openModPage(m)"
              />
            </div>
            <div class="mt-0.5 flex items-center gap-1.5">
              <span
                class="inline-flex items-center rounded-md px-1.5 py-0.5 text-[11px] font-medium"
                :class="providerBadgeClass(m.provider)"
              >
                {{ $t(`mods.provider.${m.provider}`) }}
              </span>
              <span v-if="kind === 'all'" class="shrink-0 text-[11px] text-neutral-500">{{ $t(kindLabel(m.kind)) }}</span>
              <span v-if="m.author" class="truncate text-[11px] text-neutral-500" :title="m.author">· {{ m.author }}</span>
              <UDropdownMenu v-if="m.kind === 'mod'" :items="sideMenu(m)">
                <button type="button" class="shrink-0 rounded text-[11px] text-neutral-500 transition hover:text-highlighted" :title="sideReason(m)" :aria-label="`${$t('content.side.label')}: ${$t(`content.side.${sideOf(m)}`)}`">
                  · {{ $t(`content.side.${sideOf(m)}`) }}{{ m.env_from === 'guess' ? '?' : '' }}
                </button>
              </UDropdownMenu>
            </div>
          </div>

          <span class="truncate tabular-nums text-xs text-neutral-400" :title="m.version ?? ''">{{ m.version ?? '—' }}</span>

          <span class="text-xs text-neutral-500">{{ formatDate(m.modified) }}</span>

          <div class="flex items-center justify-end gap-0.5">
            <UButton
              v-if="!m.project_id && m.kind === 'mod'"
              icon="i-lucide-search"
              color="neutral"
              variant="ghost"
              size="xs"
              :loading="linking"
              :title="$t('mods.checkModrinth')"
              @click="linkLocal"
            />
            <UButton
              v-if="!m.project_id && m.kind === 'mod'"
              :icon="m.cloud ? 'i-lucide-cloud' : 'i-lucide-cloud-off'"
              :color="m.cloud ? 'primary' : 'neutral'"
              :variant="m.cloud ? 'soft' : 'ghost'"
              size="xs"
              :title="m.cloud ? $t('mods.cloudSyncOn') : $t('mods.cloudSyncOff')"
              @click="toggleCloud(m)"
            />
            <UButton
              v-if="hasUpdate(m)"
              icon="i-lucide-circle-arrow-up"
              color="primary"
              variant="soft"
              size="xs"
              :loading="updatingId === m.filename"
              :title="$t('mods.updateTo', { v: updates[m.project_id!]?.version_number ?? '' })"
              @click="updateMod(m)"
            />
            <UButton
              v-if="m.project_id && m.kind === 'mod'"
              :icon="isLocked(m) ? 'i-lucide-lock' : 'i-lucide-lock-open'"
              :color="isLocked(m) ? 'primary' : 'neutral'"
              :variant="isLocked(m) ? 'soft' : 'ghost'"
              size="xs"
              :aria-pressed="isLocked(m)"
              :aria-label="$t('mods.lock')"
              :title="$t(isLocked(m) ? 'mods.unlock' : 'mods.lock')"
              @click="toggleLock(m)"
            />
            <UButton
              v-if="m.project_id && m.kind === 'mod'"
              icon="i-lucide-replace"
              color="neutral"
              variant="ghost"
              size="xs"
              :title="$t('mods.changeVersion')"
              @click="openVersions(m)"
            />
            <UButton
              icon="i-lucide-trash-2"
              color="neutral"
              variant="ghost"
              size="xs"
              class="hover:text-error"
              :title="$t('common.remove')"
              :aria-label="$t('common.remove')"
              @click="remove(m)"
            />
          </div>
        </div>
        </template>
      </div>

      <div class="flex items-center justify-between gap-3 pt-1">
        <p class="text-xs tabular-nums text-muted">{{ $t('content.count', { n: filtered.length }) }}</p>
        <UPagination v-if="rows.length > perPage" v-model:page="page" :total="rows.length" :items-per-page="perPage" />
      </div>
    </template>

    <UModal v-model:open="versionsOpen" :title="$t('mods.pickVersion')" :ui="{ content: 'max-w-lg' }">
      <template #footer>
        <ModalHint>{{ $t('mods.versionHint') }}</ModalHint>
      </template>
      <template #body>
        <div v-if="loadingVersions" class="py-8 text-center text-sm text-muted">{{ $t('common.loading') }}</div>
        <div v-else-if="!modVersions.length" class="py-8 text-center text-sm text-muted">{{ $t('modrinth.noVersions') }}</div>
        <div v-else class="max-h-[60vh] space-y-1.5 overflow-y-auto">
          <div
            v-for="v in modVersions"
            :key="v.id"
            class="flex items-center gap-3 rounded-lg border border-default bg-muted p-2.5"
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="truncate text-sm font-medium">{{ v.name || v.version_number }}</span>
                <UBadge v-if="versionsMod && installedVersionId === v.id" color="success" variant="subtle" size="xs" :label="$t('mods.installed')" />
              </div>
              <div class="mt-0.5 truncate text-[11px] text-neutral-500">
                {{ v.game_versions.slice(0, 4).join(', ') }}<span v-if="v.loaders.length"> · {{ v.loaders.join(', ') }}</span>
              </div>
            </div>
            <UButton
              size="xs"
              color="neutral"
              variant="soft"
              :loading="installingVersionId === v.id"
              :disabled="installedVersionId === v.id || !!installingVersionId"
              :label="$t('mods.useVersion')"
              @click="chooseVersion(v.id)"
            />
          </div>
        </div>
      </template>
    </UModal>

    <UModal v-model:open="depsOpen" :title="$t(needed.length ? 'mods.neededTitle' : 'mods.depsTitle', { name: depsTarget?.name ?? depsTarget?.filename ?? '' })" :ui="{ content: 'max-w-md' }">
      <template #body>
        <div v-if="needed.length" class="rounded-lg border border-warning/40 bg-warning/10 p-3 text-sm" :class="{ 'mb-4': deps.length }">
          <p class="font-medium text-warning">{{ $t('mods.needed') }}</p>
          <ul class="mt-1 max-h-40 list-inside list-disc overflow-y-auto text-toned">
            <li v-for="name in needed" :key="name">{{ name }}</li>
          </ul>
        </div>
        <p v-if="deps.length" class="mb-3 text-sm text-muted">{{ $t('mods.depsDesc') }}</p>
        <div v-if="deps.length" class="max-h-[50vh] space-y-1.5 overflow-y-auto">
          <label
            v-for="d in deps"
            :key="d.filename"
            class="flex cursor-pointer items-center gap-3 rounded-lg border border-default bg-muted p-2.5"
          >
            <UCheckbox
              :model-value="depsChecked.has(d.filename)"
              @update:model-value="toggleDep(d.filename, $event === true)"
            />
            <img v-if="d.icon_url" :src="d.icon_url" class="size-8 shrink-0 rounded-md object-cover" :alt="d.name" >
            <div v-else class="flex size-8 shrink-0 items-center justify-center rounded-md bg-elevated">
              <UIcon name="i-lucide-blocks" class="size-4 text-neutral-500" />
            </div>
            <span class="min-w-0 flex-1 truncate text-sm">{{ d.name }}</span>
          </label>
        </div>
      </template>
      <template #footer>
        <div v-if="!deps.length" class="flex w-full justify-end gap-2">
          <UButton variant="ghost" color="neutral" :label="$t('common.cancel')" @click="depsOpen = false" />
          <UButton color="error" icon="i-lucide-trash-2" :label="$t('mods.removeAnyway')" @click="keepDeps" />
        </div>
        <div v-else class="flex w-full justify-end gap-2">
          <UButton variant="ghost" color="neutral" :label="$t('mods.depsKeep')" @click="keepDeps" />
          <UButton
            color="error"
            icon="i-lucide-trash-2"
            :label="allDepsChecked ? $t('mods.depsDeleteAll') : $t('mods.depsDeleteSelected')"
            @click="confirmDeps"
          />
        </div>
      </template>
    </UModal>

    <UpdateModsModal v-model:open="updatesOpen" :mods="updatable" :versions-of="versionsOf" @update="updatePicked" />
    <ModGroupModal
      v-model:open="groupOpen"
      :group="groupEdited"
      :names="lists.groups.map(g => g.name)"
      :mods="mods.map(m => ({ key: keyOf(m), name: m.name ?? m.filename }))"
      @save="saveGroup"
      @remove="saveLists({ groups: lists.groups.filter(g => g !== groupEdited) })"
    />
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { openExternal as openUrl } from '~/utils/openExternal'
import type { ModEntry, ModGroup, ModLists, ModSide, Instance } from '~/types/launcher'
import type { ModUpdate, ModrinthVersion, ContentKind } from '~/types/modrinth'

const KINDS = ['mod', 'resourcepack', 'shader', 'datapack', 'schematic'] as const
type Kind = typeof KINDS[number]
type Entry = ModEntry & { kind: Kind }

const props = defineProps<{ instanceId: string; initialKind?: Kind }>()
const toast = useToast()
const { t } = useI18n()
const browser = useContentWindow()
const modList = useModListModal()
const linkModal = useLinkModsModal()
const blockedModal = useBlockedModsModal()
const instances = useInstancesStore()
const modrinth = useModrinth()
const curseforge = useCurseforge()
const spectra = useSpectraContent()
const activity = useActivityCenter()

const mods = ref<Entry[]>([])
const loading = ref(false)
const error = ref<string | null>(null)

const kind = ref<Kind | 'all'>(props.initialKind ?? 'all')

const KIND_META: Record<Kind, { label: string; icon: string }> = {
  mod: { label: 'instance.tabs.mods', icon: 'i-lucide-blocks' },
  resourcepack: { label: 'instance.tabs.resourcepacks', icon: 'i-lucide-image' },
  shader: { label: 'instance.tabs.shaders', icon: 'i-lucide-sparkles' },
  datapack: { label: 'instance.tabs.datapacks', icon: 'i-lucide-package' },
  schematic: { label: 'instance.tabs.schematics', icon: 'i-lucide-ruler' },
}
const kindIcon = (k: Kind) => KIND_META[k].icon
const kindLabel = (k: Kind) => KIND_META[k].label

const kindTabs = [
  { key: 'all' as const, label: 'content.all', icon: 'i-lucide-layers' },
  ...KINDS.map(k => ({ key: k, label: KIND_META[k].label, icon: KIND_META[k].icon })),
]

const ofKind = computed(() => (kind.value === 'all' ? mods.value : mods.value.filter(m => m.kind === kind.value)))
const counts = computed(() => {
  const out: Record<string, number> = { all: mods.value.length }
  for (const k of KINDS) out[k] = mods.value.filter(m => m.kind === k).length
  return out
})

const browserKind = computed<Kind>(() => (kind.value === 'all' ? 'mod' : kind.value))
const hasMods = computed(() => mods.value.some(m => m.kind === 'mod'))

const instance = computed(() => instances.instances.find((i: Instance) => i.id === props.instanceId))
const filterLoaders = computed(() => {
  const lt = instance.value?.loader.type
  return lt && lt !== 'vanilla' ? [lt] : undefined
})
const filterGv = computed(() => (instance.value ? [instance.value.mc_version] : undefined))

const updates = ref<Record<string, ModUpdate>>({})
const updatingId = ref<string | null>(null)
const updatingAll = ref(false)
const updatesOpen = ref(false)
const updatable = computed(() => mods.value.filter(hasUpdate).map(m => ({
  project_id: m.project_id!, name: m.name ?? m.filename, version: m.version, icon: contentIconUrl(m), update: updates.value[m.project_id!]!,
})))
const updateCount = computed(() => updatable.value.length)

const lists = ref<ModLists>({ locked: [], groups: [] })
const keyOf = (m: Entry) => m.project_id ?? m.filename
const isLocked = (m: Entry) => !!m.project_id && lists.value.locked.includes(m.project_id)

async function loadLists() {
  const id = props.instanceId
  const loaded = await invoke<ModLists>('get_mod_lists', { instanceId: id })
  if (id === props.instanceId) lists.value = loaded
}

async function saveLists(change: Partial<ModLists>) {
  const before = lists.value
  lists.value = { ...before, ...change }
  try {
    await invoke('save_mod_lists', { instanceId: props.instanceId, lists: lists.value })
  } catch (e) {
    lists.value = before
    toast.add({ title: errorText(e), color: 'error' })
  }
}

function toggleLock(mod: Entry) {
  const others = lists.value.locked.filter(id => id !== mod.project_id)
  void saveLists({ locked: isLocked(mod) ? others : [...others, mod.project_id!] })
}

const groupOpen = ref(false)
const groupEdited = ref<ModGroup | null>(null)
const closed = ref(new Set<string>())

function editGroup(name: string | null) {
  groupEdited.value = lists.value.groups.find(g => g.name === name) ?? null
  groupOpen.value = true
}

function saveGroup(group: ModGroup) {
  const edited = groupEdited.value
  const groups = lists.value.groups.map(g => (g === edited ? group : { ...g, mods: g.mods.filter(key => !group.mods.includes(key)) }))
  void saveLists({ groups: edited ? groups : [...groups, group] })
}

function toggleClosed(name: string) {
  const next = new Set(closed.value)
  if (!next.delete(name)) next.add(name)
  closed.value = next
}

async function toggleGroup(group: Entry[], enabled: boolean) {
  for (const mod of group) if (mod.enabled !== enabled) await toggle(mod, enabled)
}

async function listAll(): Promise<Entry[]> {
  const lists = await Promise.all(KINDS.map(async k =>
    (await invoke<ModEntry[]>('list_content', { instanceId: props.instanceId, kind: k })).map(m => ({ ...m, kind: k })),
  ))
  return lists.flat()
}

async function refreshUpdates() {
  try {
    const list = await modrinth.checkUpdates(props.instanceId, filterLoaders.value, filterGv.value)
    updates.value = Object.fromEntries(list.map(u => [u.project_id, u]))
  } catch {
    updates.value = {}
  }
}

async function applyVersion(mod: Entry, versionId: string) {
  if (mod.provider === 'curseforge' && mod.project_id) {
    const res = await curseforge.installWithDeps(props.instanceId, mod.project_id, versionId, filterGv.value?.[0], filterLoaders.value?.[0])
    for (const b of res.blocked) {
      toast.add({
        title: t('modrinth.blocked', { name: b.name }),
        color: 'warning',
        actions: [{ label: t('logs.openLink'), onClick: () => openUrl(b.url) }],
      })
    }
  } else if (mod.provider === 'spectra' && mod.project_id) {
    await spectra.installWithDeps(props.instanceId, mod.project_id, versionId, filterGv.value?.[0], filterLoaders.value?.[0])
  } else {
    await modrinth.installWithDeps(props.instanceId, versionId, filterGv.value?.[0], filterLoaders.value?.[0])
  }
}

async function updateMod(mod: Entry) {
  const u = mod.project_id ? updates.value[mod.project_id] : null
  if (!u) return
  updatingId.value = mod.filename
  const tid = activity.startTask(t('activity.updatingMod', { name: mod.name ?? mod.filename }))
  try {
    await applyVersion(mod, u.version_id)
    await load()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    activity.endTask(tid)
    updatingId.value = null
  }
}

async function updatePicked(picks: { project_id: string, version_id: string }[]) {
  updatingAll.value = true
  try {
    const updated = await invoke<number>('update_mods', {
      instanceId: props.instanceId, picks, loader: filterLoaders.value?.[0] ?? null, gameVersion: filterGv.value?.[0] ?? null,
    })
    if (updated < picks.length) toast.add({ title: t('mods.updateSome', { n: updated, total: picks.length }), color: 'warning' })
    await load()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    updatingAll.value = false
  }
}

const versionsMod = ref<Entry | null>(null)
const versionsOpen = computed({
  get: () => versionsMod.value !== null,
  set: (v: boolean) => { if (!v) versionsMod.value = null },
})
const modVersions = ref<ModrinthVersion[]>([])
const loadingVersions = ref(false)
const installingVersionId = ref<string | null>(null)
const installedVersionId = computed(() => versionsMod.value?.version_id ?? null)

async function versionsOf(projectId: string) {
  const sources = { curseforge, modrinth, spectra, local: modrinth }
  const provider = mods.value.find(m => m.project_id === projectId)?.provider ?? 'modrinth'
  return sources[provider].versions(projectId, filterLoaders.value, filterGv.value)
}

async function openVersions(mod: Entry) {
  if (!mod.project_id) return
  versionsMod.value = mod
  modVersions.value = []
  loadingVersions.value = true
  try {
    modVersions.value = await versionsOf(mod.project_id)
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    loadingVersions.value = false
  }
}

async function chooseVersion(versionId: string) {
  const mod = versionsMod.value
  if (!mod) return
  installingVersionId.value = versionId
  const tid = activity.startTask(t('activity.changingVersion', { name: mod.name ?? mod.filename }))
  try {
    await applyVersion(mod, versionId)
    versionsMod.value = null
    await load()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    activity.endTask(tid)
    installingVersionId.value = null
  }
}

function openModPage(mod: Entry) {
  if (!mod.project_id) return
  if (mod.provider === 'curseforge') {
    openUrl(`https://www.curseforge.com/projects/${mod.project_id}`)
  } else if (mod.provider === 'spectra') {
    openUrl(`https://usespectra.app/project/${encodeURIComponent(mod.project_id)}`)
  } else {
    openUrl(`https://modrinth.com/project/${mod.project_id}`)
  }
}

type SortCol = 'name' | 'version' | 'updated' | 'state' | 'update'
const search = ref('')
const ANY = 'any'
const side = ref(ANY)
const author = ref(ANY)
const filtersOn = computed(() => side.value !== ANY || author.value !== ANY)
const sideOf = (m: Entry) => m.env ?? 'unknown'
const sideReason = (m: Entry) => m.env_from ? t(`content.from.${m.env_from}`) : t('content.from.nobody')

const sideMenu = (m: Entry) => [
  [{ label: sideReason(m), type: 'label' as const }],
  ([null, 'client', 'server', 'both'] as const).map(value => ({
    label: value ? t(`content.side.${value}`) : t('content.side.auto'),
    type: 'checkbox' as const,
    checked: value ? m.env_from === 'you' && m.env === value : m.env_from !== 'you',
    onSelect: () => setSide(m, value),
  })),
]

async function setSide(mod: Entry, side: ModSide | null) {
  const id = props.instanceId
  try {
    await invoke('set_mod_side', { instanceId: id, filename: mod.filename, side })
    // Mods that need this one can change with it.
    const all = await listAll()
    if (id === props.instanceId) mods.value = all
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

/** The choices that are there, each with how many items it leaves. */
function choices(values: string[], label: (value: string) => string, any: string) {
  const counts = new Map<string, number>()
  for (const value of values) counts.set(value, (counts.get(value) ?? 0) + 1)
  return [
    { label: any, value: ANY },
    ...[...counts].map(([value, n]) => ({ label: `${label(value)} (${n})`, value })).sort((a, b) => a.label.localeCompare(b.label)),
  ]
}
const sideItems = computed(() => choices(ofKind.value.map(sideOf), value => t(`content.side.${value}`), t('content.side.any')))
const authorItems = computed(() => choices(ofKind.value.flatMap(m => m.author ?? []), value => value, t('content.anyAuthor')))

function clearFilters() {
  side.value = ANY
  author.value = ANY
}
const perPage = ref(25)
const page = ref(1)

const sortCol = ref<SortCol | null>('update')
const sortDir = ref<'asc' | 'desc'>('asc')

function hasUpdate(m: Entry) {
  return !!(m.project_id && updates.value[m.project_id]) && !isLocked(m)
}

function toggleSort(col: SortCol) {
  if (sortCol.value !== col) {
    sortCol.value = col
    sortDir.value = 'asc'
  } else if (sortDir.value === 'asc') {
    sortDir.value = 'desc'
  } else {
    sortCol.value = null
  }
}
const sortIcon = (col: SortCol) =>
  sortCol.value === col ? (sortDir.value === 'asc' ? 'i-lucide-arrow-up' : 'i-lucide-arrow-down') : 'i-lucide-chevrons-up-down'

// Occasional actions live behind the "…" menu so the toolbar stays one row.
const moreItems = computed(() => [
  [
    ...(hasMods.value ? [{ label: t('modlist.export'), icon: 'i-lucide-file-text', onSelect: () => modList.open(props.instanceId) }] : []),
    ...(hasLocal.value ? [{ label: t('mods.link'), icon: 'i-lucide-link', onSelect: () => linkLocal() }] : []),
    ...(mods.value.length ? [{ label: t('mods.groups.new'), icon: 'i-lucide-folder-plus', onSelect: () => editGroup(null) }] : []),
    {
      label: t('mods.channel.label'),
      icon: 'i-lucide-circle-arrow-up',
      children: ([undefined, 'beta', 'release'] as const).map(channel => ({
        label: t(`mods.channel.${channel ?? 'all'}`),
        type: 'checkbox' as const,
        checked: lists.value.channel === channel,
        onSelect: async () => { await saveLists({ channel }); void refreshUpdates() },
      })),
    },
    { label: t('content.refresh'), icon: 'i-lucide-refresh-cw', onSelect: () => load() },
  ],
  [
    ...[10, 25, 50, 100].map(n => ({
      label: t('mods.perPage', { n }),
      type: 'checkbox' as const,
      checked: perPage.value === n,
      onSelect: (e: Event) => { e.preventDefault(); perPage.value = n },
    })),
  ],
])

const nameOf = (m: Entry) => (m.name ?? m.filename).toLowerCase()
const formatDate = (ms: number) => (ms ? new Date(ms).toLocaleDateString() : '—')

const providerBadgeClass = (_provider: string) => 'bg-elevated text-muted ring-1 ring-inset ring-(--ui-border)'

function compare(a: Entry, b: Entry, col: SortCol): number {
  switch (col) {
    case 'name': return nameOf(a).localeCompare(nameOf(b))
    case 'version': return (a.version ?? '').localeCompare(b.version ?? '', undefined, { numeric: true })
    case 'updated': return a.modified - b.modified
    case 'state': return Number(b.enabled) - Number(a.enabled)
    case 'update': return Number(hasUpdate(b)) - Number(hasUpdate(a))
  }
}

const filtered = computed(() => {
  const q = search.value.trim().toLowerCase()
  let list = ofKind.value
  if (q) list = list.filter(m => nameOf(m).includes(q) || m.filename.toLowerCase().includes(q))
  if (side.value !== ANY) list = list.filter(m => sideOf(m) === side.value)
  if (author.value !== ANY) list = list.filter(m => m.author === author.value)

  const col = sortCol.value
  if (!col) return list
  const dir = sortDir.value === 'asc' ? 1 : -1
  return [...list].sort((a, b) => compare(a, b, col) * dir || nameOf(a).localeCompare(nameOf(b)))
})

type Row = { group?: undefined, mod: Entry } | { group: string, mods: Entry[], mod?: undefined }

const rows = computed<Row[]>(() => {
  const groupOf = new Map(lists.value.groups.flatMap(g => g.mods.map(key => [key, g.name] as const)))
  if (!filtered.value.some(m => groupOf.has(keyOf(m)))) return filtered.value.map(mod => ({ mod }))
  return [...lists.value.groups.map(g => g.name), ''].flatMap((group) => {
    const inside = filtered.value.filter(m => (groupOf.get(keyOf(m)) ?? '') === group)
    if (!inside.length) return []
    return [{ group, mods: inside }, ...(closed.value.has(group) ? [] : inside.map(mod => ({ mod })))]
  })
})

const paged = computed(() => {
  const start = (page.value - 1) * perPage.value
  return rows.value.slice(start, start + perPage.value)
})

watch([search, side, author, sortCol, sortDir, perPage, kind], () => { page.value = 1 })
watch(rows, () => {
  const max = Math.max(1, Math.ceil(rows.value.length / perPage.value))
  if (page.value > max) page.value = max
})

async function load() {
  loading.value = true
  error.value = null
  try {
    ;[mods.value] = await Promise.all([listAll(), loadLists()])
  } catch (e) {
    error.value = errorText(e)
  } finally {
    loading.value = false
  }
  void linkAndCheck()
  void loadBlocked()
  void loadConflicts()
}

const cfEnabled = ref(false)
curseforge.enabled().then(v => (cfEnabled.value = v)).catch(() => {})

const conflicts = ref<{ filename: string, name: string, kind: string, detail: string }[]>([])
async function loadConflicts() {
  try { conflicts.value = await invoke('check_conflicts', { instanceId: props.instanceId }) }
  catch { conflicts.value = [] }
}

const blockedCount = ref(0)
async function loadBlocked() {
  try { blockedCount.value = (await curseforge.getBlocked(props.instanceId)).length }
  catch { blockedCount.value = 0 }
}
function openBlocked() {
  blockedModal.open(props.instanceId, () => { load(); loadBlocked() })
}

async function linkAndCheck() {
  const id = props.instanceId
  try {
    const matched = await modrinth.matchLocal(props.instanceId)
    if (matched > 0) {
      mods.value = await listAll()
    }
  } catch {  }
  refreshUpdates()
  // Authors and sides come from the catalogs, once for each project.
  if (await invoke<boolean>('look_up_projects', { instanceId: id }).catch(() => false) && id === props.instanceId) {
    mods.value = await listAll()
  }
}

const hasLocal = computed(() => mods.value.some(m => m.kind === 'mod' && !m.project_id))
const linking = ref(false)

function linkLocal() {
  const files = mods.value.filter(m => m.kind === 'mod' && !m.project_id).map(m => m.filename)
  if (!files.length) {
    toast.add({ title: t('mods.noMatch'), color: 'neutral' })
    return
  }
  linkModal.open({
    instanceId: props.instanceId,
    files,
    cfEnabled: cfEnabled.value,
    onDone: async () => {
      mods.value = await listAll()
      refreshUpdates()
    },
  })
}

async function toggle(mod: Entry, enabled: boolean) {
  try {
    if (mod.kind === 'mod') {
      await invoke('set_mod_enabled', { instanceId: props.instanceId, filename: mod.filename, enabled })
    } else {
      await invoke('set_content_enabled', { id: props.instanceId, kind: mod.kind, filename: mod.filename, enabled })
    }
    mod.enabled = enabled
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

// Marks by the mod's name, so another build of the same mod in the folder follows along.
async function toggleCloud(mod: Entry) {
  try {
    await invoke('cloud_sync_set_mod_file', { instanceId: props.instanceId, filename: mod.filename, enabled: !mod.cloud })
    mods.value = await listAll()
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

interface RemovableDep { project_id: string; name: string; filename: string; icon_url: string | null; kind: string }
const depsOpen = ref(false)
const depsTarget = ref<Entry | null>(null)
const deps = ref<RemovableDep[]>([])
/** Mods that stop working without the one being removed. */
const needed = ref<string[]>([])
const depsChecked = ref<Set<string>>(new Set())
const allDepsChecked = computed(() => deps.value.length > 0 && depsChecked.value.size === deps.value.length)

function toggleDep(filename: string, on: boolean) {
  const next = new Set(depsChecked.value)
  if (on) next.add(filename)
  else next.delete(filename)
  depsChecked.value = next
}

async function deleteMods(mod: Entry, depFilenames: string[]) {
  try {
    const all = [mod.filename, ...depFilenames]
    for (const filename of all) {
      await invoke('delete_mod', { instanceId: props.instanceId, filename })
    }
    const removed = new Set(all)
    mods.value = mods.value.filter(m => !removed.has(m.filename))
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

async function remove(mod: Entry) {
  if (mod.kind !== 'mod') {
    try {
      await invoke('delete_content', { id: props.instanceId, kind: mod.kind, filename: mod.filename })
      mods.value = mods.value.filter(m => m !== mod)
    } catch (e) {
      toast.add({ title: errorText(e), color: 'error' })
    }
    return
  }
  try {
    const [found, need] = await Promise.all([
      invoke<RemovableDep[]>('get_removable_dependencies', { instanceId: props.instanceId, filename: mod.filename }),
      mod.enabled ? invoke<{ name: string }[]>('mods_that_need', { instanceId: props.instanceId, filenames: [mod.filename] }) : [],
    ])
    needed.value = need.map(n => n.name)
    if (!found.length && !need.length) {
      await deleteMods(mod, [])
      return
    }
    depsTarget.value = mod
    deps.value = found
    depsChecked.value = new Set(found.map(d => d.filename))
    depsOpen.value = true
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  }
}

async function confirmDeps() {
  const mod = depsTarget.value
  if (!mod) return
  const selected = deps.value.filter(d => depsChecked.value.has(d.filename)).map(d => d.filename)
  depsOpen.value = false
  await deleteMods(mod, selected)
}

async function keepDeps() {
  const mod = depsTarget.value
  if (!mod) return
  depsOpen.value = false
  await deleteMods(mod, [])
}

function openBrowser() {
  const instance = instances.instances.find((i: Instance) => i.id === props.instanceId)
  browser.open({
    kind: browserKind.value as ContentKind,
    mode: 'install',
    instanceId: props.instanceId,
    gameVersion: instance?.mc_version,
    loader: instance?.loader.type,
  })
}

watch(() => props.instanceId, load, { immediate: true })

let unlistenContent: UnlistenFn | null = null

onMounted(async () => {
  unlistenContent = await browser.onInstalled(({ instanceId }) => {
    if (instanceId === props.instanceId) load()
  })
})

onBeforeUnmount(() => unlistenContent?.())
</script>
