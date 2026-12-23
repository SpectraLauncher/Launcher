<template>
  <div class="flex h-full flex-col">
        <div class="space-y-2 border-b border-default py-3" :class="gutter">
          <div class="flex flex-wrap items-center gap-2">
            <USelect
              v-if="providerItems.length > 1"
              v-model="provider"
              :items="providerItems"
              value-key="value"
              class="w-32"
              :aria-label="$t('modrinth.contentProvider')"
            />
            <UInput
              ref="searchInput"
              v-model="query"
              icon="i-lucide-search"
              variant="soft"
              :placeholder="$t('modrinth.searchPlaceholder', { provider: providerLabels[provider] })"
              :aria-label="$t('modrinth.searchPlaceholder', { provider: providerLabels[provider] })"
              class="min-w-32 flex-1"
            />
            <USelectMenu
              v-model="gameVersion"
              :items="gameVersionItems"
              value-key="value"
              :placeholder="$t('modrinth.anyVersion')"
              class="w-40"
            />
            <USelect
              v-if="showLoaderFilter"
              v-model="loader"
              :items="loaderItems"
              value-key="value"
              class="w-36"
            />
            <USelect v-model="sort" :items="sortItems" value-key="value" class="w-36" />
            <UFieldGroup size="sm">
              <UButton
                :color="view === 'grid' ? 'primary' : 'neutral'"
                :variant="view === 'grid' ? 'subtle' : 'ghost'"
                icon="i-lucide-layout-grid"
                :title="$t('modrinth.viewGrid')"
                @click="() => { view = 'grid' }"
              />
              <UButton
                :color="view === 'list' ? 'primary' : 'neutral'"
                :variant="view === 'list' ? 'subtle' : 'ghost'"
                icon="i-lucide-list"
                :title="$t('modrinth.viewList')"
                @click="() => { view = 'list' }"
              />
              <UButton
                color="neutral"
                variant="ghost"
                :icon="density === 'compact' ? 'i-lucide-rows-3' : 'i-lucide-rows-2'"
                :title="$t('modrinth.density')"
                @click="() => { density = density === 'compact' ? 'cosy' : 'compact' }"
              />
            </UFieldGroup>
            <UButton
              icon="i-lucide-sliders-horizontal"
              :color="showFilters ? 'primary' : 'neutral'"
              variant="soft"
              square
              :title="$t('modrinth.filters')"
              :aria-expanded="showFilters"
              :disabled="!categories.length"
              @click="() => { showFilters = !showFilters }"
            />
          </div>

          <div v-if="showFilters" class="flex flex-wrap gap-1.5 pt-1">
            <button
              v-for="c in categories"
              :key="c.name"
              type="button"
              class="rounded-md px-2 py-1 text-xs font-medium capitalize transition"
              :class="selectedCategories.includes(c.name)
 ? 'bg-primary/15 text-primary'
 : 'bg-elevated text-neutral-400 hover:bg-accented'"
              @click="toggleCategory(c.name)"
            >
              {{ c.name }}
            </button>
          </div>
        </div>

        <div v-if="recentForProvider.length && !query" class="flex items-center gap-2 overflow-x-auto border-b border-default py-2" :class="gutter">
          <span class="shrink-0 text-[11px] font-semibold tracking-[0.14em] text-neutral-500 uppercase">{{ $t('modrinth.recent') }}</span>
          <button
            v-for="hit in recentForProvider"
            :key="hit.project_id"
            type="button"
            class="flex shrink-0 items-center gap-1.5 rounded-lg border border-default bg-muted px-2 py-1 text-xs text-neutral-300 transition hover:bg-accented"
            @click="selectHit(hit)"
          >
            <img v-if="hit.icon_url" :src="hit.icon_url" alt="" class="size-4 rounded">
            <span class="max-w-32 truncate">{{ hit.title }}</span>
          </button>
        </div>

        <div class="flex min-h-0 flex-1">
          <div class="flex min-h-0 flex-col border-r border-default" :class="resultsClass">
           <div ref="scroller" class="min-h-0 flex-1 overflow-y-auto">
            <div v-if="searchError && !hits.length" class="space-y-2 p-4">
              <p class="text-sm text-error">{{ searchError }}</p>
              <UButton size="xs" color="neutral" variant="soft" :label="$t('common.retry')" @click="runSearch()" />
            </div>
            <div v-else-if="loadingSearch && !hits.length" class="p-4 text-sm text-muted">{{ $t('common.loading') }}</div>
            <div v-else-if="!hits.length" class="p-8 text-center text-sm text-muted">{{ $t('modrinth.noResults') }}</div>

            <div v-if="view === 'grid' && hits.length" class="grid py-3" :class="[gridClass, config.mode === 'createModpack' ? 'px-6' : 'px-3']">
              <div
                v-for="hit in hits"
                :key="hit.project_id"
                class="group relative flex cursor-pointer flex-col overflow-hidden rounded-xl border transition"
                tabindex="0"
                :class="selected?.project_id === hit.project_id
 ? 'border-primary/60 bg-primary/10'
 : 'border-default bg-muted hover:border-(--ui-border-accented) hover:bg-elevated'"
                @click="selectHit(hit)"
                @keydown.enter.self="selectHit(hit)"
                @keydown.space.self.prevent="selectHit(hit)"
              >
                <UCheckbox
                  v-if="canPick"
                  :model-value="isPicked(hit)"
                  :aria-label="$t('modrinth.pickProject', { name: hit.title })"
                  :disabled="busy"
                  class="absolute top-2 right-2 z-10"
                  @update:model-value="togglePick(hit)"
                  @click.stop
                />
                <div class="flex items-start gap-3 p-3">
                  <img v-if="hit.icon_url" :src="hit.icon_url" class="size-12 shrink-0 rounded-lg object-cover" :alt="hit.title">
                  <div v-else class="flex size-12 shrink-0 items-center justify-center rounded-lg bg-elevated">
                    <UIcon name="i-lucide-box" class="size-5 text-neutral-500" />
                  </div>
                  <div class="min-w-0 flex-1" :class="{ 'pr-5': canPick }">
                    <div class="flex items-center gap-1.5">
                      <span class="truncate text-sm font-semibold">{{ hit.title }}</span>
                      <UIcon
                        v-if="installedIds.has(hit.project_id)"
                        name="i-lucide-circle-check"
                        class="size-3.5 shrink-0 text-success"
                        :title="$t('modrinth.installedShort')"
                      />
                    </div>
                    <div v-if="hit.author" class="truncate text-[11px] text-neutral-500">{{ $t('modrinth.by', { author: hit.author }) }}</div>
                  </div>
                </div>
                <p v-if="density === 'cosy'" class="line-clamp-2 px-3 text-[12px] text-neutral-400">{{ hit.description }}</p>
                <div class="mt-auto flex items-center gap-1 p-3 pt-2 text-[11px] text-neutral-500">
                  <UIcon name="i-lucide-download" class="size-3" />{{ compactNumber(hit.downloads) }}
                </div>
              </div>
            </div>

            <div
              v-for="hit in (view === 'list' ? hits : [])"
              :key="hit.project_id"
              class="flex w-full items-start border-b border-default/60 transition"
              :class="selected?.project_id === hit.project_id ? 'bg-primary/10' : 'hover:bg-muted'"
            >
              <UCheckbox
                v-if="canPick"
                :model-value="isPicked(hit)"
                :aria-label="$t('modrinth.pickProject', { name: hit.title })"
                :disabled="busy"
                class="mt-3 ml-3 shrink-0"
                @update:model-value="togglePick(hit)"
              />
              <button
                type="button"
                class="flex min-w-0 flex-1 items-start gap-3 text-left"
                :class="density === 'compact' ? 'p-2' : 'p-3'"
                @click="selectHit(hit)"
              >
              <img v-if="hit.icon_url" :src="hit.icon_url" class="size-11 shrink-0 rounded-lg object-cover" :alt="hit.title" />
              <div v-else class="flex size-11 shrink-0 items-center justify-center rounded-lg bg-elevated">
                <UIcon name="i-lucide-box" class="size-5 text-neutral-500" />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <span class="truncate text-sm font-semibold">{{ hit.title }}</span>
                  <UIcon
                    v-if="installedIds.has(hit.project_id)"
                    name="i-lucide-circle-check"
                    class="size-3.5 shrink-0 text-success"
                    :title="$t('modrinth.installedShort')"
                  />
                </div>
                <div v-if="hit.author" class="truncate text-[11px] text-neutral-500">{{ $t('modrinth.by', { author: hit.author }) }}</div>
                <p class="mt-1 line-clamp-2 text-[12px] text-neutral-400">{{ hit.description }}</p>
                <div class="mt-1 flex items-center gap-1 text-[11px] text-neutral-500">
                  <UIcon name="i-lucide-download" class="size-3" />{{ compactNumber(hit.downloads) }}
                </div>
              </div>
              </button>
            </div>

            <div v-if="hits.length && hits.length < totalHits" class="space-y-2 p-3">
              <p v-if="searchError" class="text-xs text-error">{{ searchError }}</p>
              <UButton
                v-if="searchError"
                block
                color="neutral"
                variant="soft"
                size="sm"
                :loading="loadingSearch"
                :label="$t('common.retry')"
                @click="loadMore"
              />
              <div v-else-if="loadingSearch" class="flex justify-center py-1">
                <UIcon name="i-lucide-loader-circle" class="size-4 animate-spin text-muted" />
              </div>
            </div>

            <div ref="sentinel" class="h-px w-full" />
           </div>

           <div v-if="picked.length" class="shrink-0 border-t border-default bg-muted">
             <ul v-if="showPicked" id="picked-content" class="max-h-44 divide-y divide-default/70 overflow-y-auto px-3">
               <li v-for="entry in picked" :key="entry.key" class="flex items-center gap-2.5 py-2">
                 <img v-if="entry.hit.icon_url" :src="entry.hit.icon_url" alt="" class="size-8 shrink-0 rounded-md object-cover">
                 <span v-else class="grid size-8 shrink-0 place-items-center rounded-md bg-elevated text-muted">
                   <UIcon name="i-lucide-package" class="size-4" />
                 </span>
                 <div class="min-w-0 flex-1">
                   <div class="truncate text-xs font-medium text-highlighted" :title="entry.hit.title">{{ entry.hit.title }}</div>
                   <div class="text-[11px] text-muted">{{ providerLabels[entry.provider] }}</div>
                 </div>
                 <UButton
                   color="neutral"
                   variant="ghost"
                   size="xs"
                   icon="i-lucide-x"
                   :disabled="busy"
                   :aria-label="$t('modrinth.removePicked', { name: entry.hit.title })"
                   @click="removePick(entry.key)"
                 />
               </li>
             </ul>
             <div class="flex flex-wrap items-center gap-1 border-t border-default/60 px-3 py-2">
               <UButton
                 size="xs"
                 color="neutral"
                 variant="ghost"
                 icon="i-lucide-list-checks"
                 :trailing-icon="showPicked ? 'i-lucide-chevron-up' : 'i-lucide-chevron-down'"
                 :label="$t('modrinth.picked', { n: picked.length })"
                 :aria-expanded="showPicked"
                 :aria-controls="showPicked ? 'picked-content' : undefined"
                 @click="() => { showPicked = !showPicked }"
               />
               <UButton size="xs" color="neutral" variant="ghost" :disabled="busy" :label="$t('modrinth.clearPicked')" @click="clearPicked" />
               <UButton size="xs" class="ml-auto" :loading="batchBusy" :disabled="busy" :label="$t('modrinth.installPicked')" @click="installPicked" />
             </div>
           </div>
          </div>

          <div v-if="selected || view === 'list'" class="min-w-0 flex-1 overflow-y-auto">
            <div v-if="!selected" class="flex h-full items-center justify-center p-8 text-center text-sm text-muted">
              {{ $t('modrinth.selectHint') }}
            </div>
            <div v-else class="p-4">
              <div class="flex items-start justify-between gap-3">
                <div class="flex min-w-0 items-start gap-3">
                  <img v-if="selected.icon_url" :src="selected.icon_url" class="size-14 shrink-0 rounded-xl object-cover" :alt="selected.title" />
                  <div class="min-w-0">
                    <div class="flex items-center gap-2">
                      <button
                        type="button"
                        class="group/title flex min-w-0 items-center gap-1.5 text-left transition hover:text-primary"
                        :title="$t('mods.openPage')"
                        @click="openProjectPage(selected)"
                      >
                        <span class="truncate text-lg font-bold">{{ selected.title }}</span>
                        <UIcon name="i-lucide-external-link" class="size-4 shrink-0 opacity-0 transition group-hover/title:opacity-100" />
                      </button>
                      <UBadge v-if="installedIds.has(selected.project_id)" color="success" variant="subtle" size="xs" :label="$t('modrinth.installedShort')" />
                    </div>
                    <div v-if="selectedAuthor" class="text-xs text-neutral-500">{{ $t('modrinth.by', { author: selectedAuthor }) }}</div>
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-1.5">
                <template v-if="selectedInstalled">
                  <UButton
                    icon="i-lucide-replace"
                    color="neutral"
                    variant="soft"
                    :disabled="loadingVersions || !versions.length || busy"
                    :label="$t('mods.changeVersion')"
                    @click="() => { showAllVersions = true }"
                  />
                  <UButton
                    icon="i-lucide-trash-2"
                    color="error"
                    variant="soft"
                    square
                    :loading="uninstalling"
                    :disabled="busy"
                    :title="$t('common.remove')"
                    @click="doUninstall()"
                  />
                </template>
                <UButton
                  v-else
                  :loading="!!installing"
                  :disabled="!latest || loadingVersions || busy"
                  :label="installLabel"
                  @click="() => { if (latest) return doInstall(latest) }"
                />
                <UButton
                  icon="i-lucide-x"
                  color="neutral"
                  variant="ghost"
                  square
                  :title="`${$t('common.close')} (Esc)`"
                  :aria-label="$t('common.close')"
                  @click="clearDetail"
                />
                </div>
              </div>

              <p class="mt-2 text-[13px] text-neutral-400">{{ selected.description }}</p>
              <p v-if="latest" class="mt-1 text-[11px] text-neutral-500">
                {{ $t('modrinth.latest') }}: <span class="tabular-nums">{{ latest.version_number }}</span>
              </p>

              <button
                v-if="versions.length > 1"
                type="button"
                class="mt-5 flex items-center gap-1.5 text-sm text-muted transition hover:text-default"
                @click="showAllVersions = !showAllVersions"
              >
                <UIcon :name="showAllVersions ? 'i-lucide-chevron-down' : 'i-lucide-chevron-right'" class="size-4" />
                {{ $t('modrinth.chooseVersion') }}
              </button>

              <div v-if="loadingVersions" class="py-6 text-center text-sm text-muted">{{ $t('common.loading') }}</div>
              <div v-else-if="!versions.length" class="py-6 text-center text-sm text-muted">{{ $t('modrinth.noVersions') }}</div>
              <div v-else-if="showAllVersions" class="mt-3 space-y-2">
                <div
                  v-for="v in versions"
                  :key="v.id"
                  class="flex items-center gap-3 rounded-lg border border-default bg-muted p-2.5"
                >
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2">
                      <span class="truncate text-sm font-medium">{{ v.name || v.version_number }}</span>
                      <UBadge :color="versionTypeColor(v.version_type)" variant="subtle" size="xs" :label="v.version_type" />
                    </div>
                    <div class="mt-0.5 truncate text-[11px] text-neutral-500">
                      {{ v.game_versions.slice(0, 4).join(', ') }}
                      <span v-if="v.loaders.length"> · {{ v.loaders.join(', ') }}</span>
                    </div>
                  </div>
                  <UButton
                    size="xs"
                    color="neutral"
                    variant="soft"
                    :loading="installing === v.id"
                    :disabled="busy"
                    :label="installLabel"
                    @click="doInstall(v)"
                  />
                </div>
              </div>

              <div class="mt-5 border-t border-default pt-3">
                <div class="mb-3 flex gap-1.5">
                  <button
                    type="button"
                    class="rounded-md px-3 py-1 text-sm font-medium transition"
                    :class="detailTab === 'description' ? 'bg-primary/15 text-primary' : 'text-neutral-400 hover:bg-elevated hover:text-neutral-200'"
                    @click="detailTab = 'description'"
                  >
                    {{ $t('modrinth.tabDescription') }}
                  </button>
                  <button
                    type="button"
                    class="flex items-center gap-1.5 rounded-md px-3 py-1 text-sm font-medium transition"
                    :class="detailTab === 'gallery' ? 'bg-primary/15 text-primary' : 'text-neutral-400 hover:bg-elevated hover:text-neutral-200'"
                    @click="detailTab = 'gallery'"
                  >
                    {{ $t('modrinth.tabGallery') }}
                    <span v-if="gallery.length" class="text-[11px] text-neutral-500">{{ gallery.length }}</span>
                  </button>
                  <UButton
                    v-if="detailTab === 'description' && !loadingBody"
                    class="ml-auto"
                    icon="i-lucide-languages"
                    color="neutral"
                    variant="ghost"
                    size="xs"
                    :loading="translating"
                    :label="$t(translatedHtml ? 'modrinth.showOriginal' : 'modrinth.translate')"
                    @click="translate"
                  />
                </div>

                <div v-if="loadingBody" class="py-8 text-center text-sm text-muted">{{ $t('common.loading') }}</div>

                <div v-else-if="detailTab === 'description'">
                  <div v-if="translatedHtml || bodyHtml" class="mk-md" v-html="translatedHtml || bodyHtml" />
                  <p v-else class="py-6 text-center text-sm text-muted">{{ selected.description }}</p>
                </div>

                <div v-else>
                  <div v-if="!gallery.length" class="py-8 text-center text-sm text-muted">{{ $t('modrinth.noGallery') }}</div>
                  <div v-else class="grid grid-cols-2 gap-2">
                    <button
                      v-for="(g, i) in gallery"
                      :key="g.url"
                      type="button"
                      class="overflow-hidden rounded-lg border border-default bg-muted transition hover:border-primary/40"
                      @click="galleryIndex = i"
                    >
                      <img :src="g.url" loading="lazy" class="aspect-video w-full object-cover" :alt="g.title ?? ''" >
                      <div v-if="g.title" class="truncate px-2 py-1 text-left text-[11px] text-neutral-400">{{ g.title }}</div>
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
        <section v-if="installState" class="shrink-0 space-y-2 border-t border-default bg-elevated/60 py-3" :class="gutter" :aria-label="$t('modrinth.installProgress')">
          <div class="flex items-center gap-2">
            <UIcon name="i-lucide-download" class="size-4 shrink-0 text-primary" />
            <div class="min-w-0 flex-1" role="status">
              <div class="truncate text-xs font-semibold text-highlighted" :title="installState.title">{{ installState.title }}</div>
              <div class="truncate text-xs text-muted" :title="installState.progress?.filename ?? undefined">
                {{ installState.progress?.filename ?? $t(installState.progress ? 'modrinth.finishingInstall' : 'modrinth.preparingInstall') }}
              </div>
            </div>
            <span v-if="installState.total > 1" class="shrink-0 text-xs tabular-nums text-muted">
              {{ $t('modrinth.installPosition', { current: installState.position, total: installState.total }) }}
            </span>
            <span v-if="progressLabel" class="shrink-0 text-xs tabular-nums text-highlighted">{{ progressLabel }}</span>
          </div>
          <UProgress size="sm" :model-value="progressValue" :aria-label="$t('modrinth.installProgress')" />
        </section>
      </div>

  <UModal v-model:open="galleryOpen" :ui="{ content: 'max-w-5xl w-[92vw]' }">
    <template #content>
      <div v-if="galleryImage" class="flex flex-col">
        <div class="flex items-center justify-between gap-2 border-b border-default px-4 py-2.5">
          <div class="min-w-0">
            <div class="truncate text-sm font-medium">{{ galleryImage.title || `${(galleryIndex ?? 0) + 1} / ${gallery.length}` }}</div>
            <div v-if="galleryImage.description" class="truncate text-xs text-muted">{{ galleryImage.description }}</div>
          </div>
          <UButton icon="i-lucide-x" size="xs" color="neutral" variant="ghost" square @click="() => { galleryIndex = null }" />
        </div>
        <div class="relative bg-black/40">
          <img :src="galleryImage.raw_url || galleryImage.url" class="max-h-[78vh] w-full object-contain" :alt="galleryImage.title ?? ''" >
          <UButton v-if="gallery.length > 1" icon="i-lucide-chevron-left" color="neutral" class="absolute top-1/2 left-2 -translate-y-1/2 rounded-full opacity-80 hover:opacity-100" @click="stepGallery(-1)" />
          <UButton v-if="gallery.length > 1" icon="i-lucide-chevron-right" color="neutral" class="absolute top-1/2 right-2 -translate-y-1/2 rounded-full opacity-80 hover:opacity-100" @click="stepGallery(1)" />
        </div>
      </div>
    </template>
  </UModal>

  <UModal :open="!!neededBy.length" :title="$t('mods.neededTitle', { name: selectedInstalled?.name ?? '' })" :ui="{ content: 'max-w-md' }" @update:open="neededBy = []">
    <template #body>
      <p class="text-sm text-warning">{{ $t('mods.needed') }}</p>
      <ul class="mt-1 list-inside list-disc text-sm text-toned"><li v-for="name in neededBy" :key="name">{{ name }}</li></ul>
    </template>
    <template #footer>
      <div class="flex w-full justify-end gap-2">
        <UButton variant="ghost" color="neutral" :label="$t('common.cancel')" @click="neededBy = []" />
        <UButton color="error" icon="i-lucide-trash-2" :label="$t('mods.removeAnyway')" @click="doUninstall(true)" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { Channel, invoke } from '@tauri-apps/api/core'
import { openExternal as openUrl } from '~/utils/openExternal'
import type { ContentInstallProgress, ContentProvider, ModrinthHit, ModrinthVersion, ModrinthCategory, InstalledItem } from '~/types/modrinth'
import type { LoaderType, Instance } from '~/types/launcher'
import type { ContentWindowConfig } from '~/composables/useContentWindow'

const props = defineProps<{ config: ContentWindowConfig }>()
const emit = defineEmits<{ installed: [Instance | undefined]; close: []; busy: [boolean] }>()

const config = computed(() => props.config)
/** In the create window the edges line up with the tabs above. */
const gutter = computed(() => (props.config.mode === 'createModpack' ? 'px-6' : 'px-4'))
const close = () => emit('close')
const modrinth = useModrinth()
const curseforge = useCurseforge()
const spectra = useSpectraContent()
const providers = { modrinth, curseforge, spectra }
const blockedModal = useBlockedModsModal()
const meta = useMinecraftMeta()

const providerLabels: Record<ContentProvider, string> = { modrinth: 'Modrinth', curseforge: 'CurseForge', spectra: 'Spectra' }
const kind = computed(() => config.value?.kind ?? 'mod')
const provider = ref<ContentProvider>(ONLY_IN[kind.value] ?? 'modrinth')
const cfEnabled = ref(false)
const providerItems = computed(() => (Object.keys(providerLabels) as ContentProvider[])
  .filter(source => (ONLY_IN[kind.value] ?? source) === source && (source !== 'curseforge' || cfEnabled.value))
  .map(value => ({ label: providerLabels[value], value })))
const instances = useInstancesStore()
const activity = useActivityCenter()
const toast = useToast()
const { t } = useI18n()

const mode = computed(() => config.value?.mode ?? 'install')
const showLoaderFilter = computed(() => usesLoaderFilter(kind.value))

const installLabel = computed(() =>
  mode.value === 'createModpack' ? t('modrinth.createInstance') : t('modrinth.install'),
)

const ANY = 'any'
const prefs = useBrowserPrefs()
const sort = prefs.sort
const query = ref('')
const gameVersion = ref<string>(ANY)
const loader = ref<LoaderType | typeof ANY>(ANY)
const selectedCategories = ref<string[]>([])
const showFilters = ref(false)

const gameVersionValue = computed(() => (gameVersion.value === ANY ? undefined : gameVersion.value))
const loaderValue = computed(() => (loader.value === ANY ? undefined : loader.value))

const sortItems = computed(() => (['relevance', 'downloads', 'follows', 'newest', 'updated'] as const)
  .filter(value => provider.value !== 'spectra' || value !== 'follows')
  .map(value => ({ label: t(`modrinth.sort.${value}`), value })))
const loaderItems = computed(() => [
  { label: t('modrinth.anyLoader'), value: ANY },
  { label: 'Fabric', value: 'fabric' },
  { label: 'NeoForge', value: 'neoforge' },
  { label: 'Forge', value: 'forge' },
  { label: 'Quilt', value: 'quilt' },
])

const mcVersions = ref<string[]>([])
const gameVersionItems = computed(() => [
  { label: t('modrinth.anyVersion'), value: ANY },
  ...mcVersions.value.map(v => ({ label: v, value: v })),
])

const { view, density, recent, loadPrefs, rememberRecent } = prefs
const recentForProvider = computed(() => recent.value.filter(hit =>
  (hit.provider ?? 'modrinth') === provider.value && hit.project_type === (provider.value === 'modrinth' ? searchProjectType(kind.value) : kind.value)
  && (provider.value !== 'modrinth' || (kind.value === 'datapack') === hit.categories.includes('datapack')),
))
const picked = ref<{ key: string, hit: ModrinthHit, provider: ContentProvider }[]>([])
const showPicked = ref(false)
const contentKey = (source: ContentProvider, id: string) => `${source}:${id}`
const searchInput = ref<{ inputRef?: HTMLInputElement, $el?: HTMLElement } | null>(null)

const resultsClass = computed(() => {
  if (view.value === 'list') return 'w-2/5 min-w-72'
  return selected.value ? 'w-3/5 min-w-96' : 'flex-1'
})

const gridClass = computed(() => (density.value === 'compact'
  ? 'grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-2'
  : 'grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3'))

const hits = ref<ModrinthHit[]>([])
const totalHits = ref(0)
const offset = ref(0)
const loadingSearch = ref(false)
const searchError = ref<string | null>(null)
const LIMIT = 20

const categories = ref<ModrinthCategory[]>([])

const selected = ref<ModrinthHit | null>(null)
const detailAuthor = ref<string | null>(null)
const selectedAuthor = computed(() => detailAuthor.value || selected.value?.author)
const versions = ref<ModrinthVersion[]>([])
const loadingVersions = ref(false)
const installing = ref<string | null>(null)
const uninstalling = ref(false)
const installState = ref<{
  title: string
  position: number
  total: number
  progress: ContentInstallProgress | null
} | null>(null)
const busy = computed(() => !!installState.value || uninstalling.value)
watch(busy, v => emit('busy', v))
const progressValue = computed(() => {
  const progress = installState.value?.progress
  if (!progress?.total) return null
  return Math.min(100, 100 * progress.current / progress.total)
})
const progressLabel = computed(() => {
  const progress = installState.value?.progress
  if (!progress) return null
  if (progress.kind === 'pack') return `${progress.current} / ${progress.total}`
  return progressValue.value === null ? null : `${Math.floor(progressValue.value)}%`
})
const showAllVersions = ref(false)

const {
  translatedHtml,
  translating,
  toggleTranslation,
  bodyHtml,
  loadingBody,
  detailTab,
  gallery,
  galleryIndex,
  galleryImage,
  galleryOpen,
  stepGallery,
  renderBody,
} = useProjectDetailView()

const installedItems = ref<Map<string, InstalledItem>>(new Map())
const installedIds = computed(() => new Set([...installedItems.value.values()]
  .filter(item => (item.provider ?? 'modrinth') === provider.value && item.kind === kind.value)
  .map(item => item.project_id)))

const selectedInstalled = computed(() =>
  selected.value && kind.value === 'mod'
    ? installedItems.value.get(contentKey(provider.value, selected.value.project_id)) ?? null
    : null,
)

function newestVersion(list: ModrinthVersion[]) {
  return [...list].sort((a, b) => b.date_published.localeCompare(a.date_published))[0] ?? null
}

const latest = computed(() => newestVersion(versions.value))

async function loadInstalled() {
  const cfg = config.value
  if (cfg?.mode === 'install' && cfg.instanceId) {
    try {
      const items = await modrinth.getInstalled(cfg.instanceId)
      if (config.value === cfg) {
        installedItems.value = new Map(items.map(i => [contentKey(i.provider ?? 'modrinth', i.project_id), i]))
      }
    } catch {
      if (config.value === cfg) installedItems.value = new Map()
    }
  } else {
    installedItems.value = new Map()
  }
}

let searchSeq = 0

async function runSearch(append = false) {
  if (!config.value) return
  if (append && loadingSearch.value) return
  const seq = ++searchSeq
  loadingSearch.value = true
  searchError.value = null
  try {
    const params = {
      query: query.value,
      project_type: provider.value === 'modrinth' ? searchProjectType(kind.value) : kind.value,
      loaders: versionLoaders(provider.value),
      game_versions: gameVersionValue.value ? [gameVersionValue.value] : [],
      categories: provider.value === 'modrinth'
        ? [...baseCategories(kind.value), ...selectedCategories.value]
        : selectedCategories.value,
      index: sort.value,
      offset: append ? offset.value : 0,
      limit: LIMIT,
    }
    const res = await providers[provider.value].search(params)
    if (seq !== searchSeq) return

    totalHits.value = res.total_hits
    offset.value = res.offset + res.limit

    if (append) {
      const known = new Set(hits.value.map(h => h.project_id))
      hits.value = [...hits.value, ...res.hits.filter(h => !known.has(h.project_id))]
    } else {
      hits.value = res.hits
    }

    if (!res.hits.length) totalHits.value = hits.value.length

    nextTick(nudge)
  } catch (e) {
    if (seq === searchSeq) searchError.value = errorText(e)
  } finally {
    if (seq === searchSeq) loadingSearch.value = false
  }
}

function loadMore() {
  runSearch(true)
}

const scroller = ref<HTMLElement | null>(null)
const sentinel = ref<HTMLElement | null>(null)
let watcher: IntersectionObserver | null = null

const canLoadMore = computed(() =>
  !!hits.value.length && hits.value.length < totalHits.value && !searchError.value)

function nudge() {
  const el = sentinel.value
  if (!watcher || !el) return
  watcher.unobserve(el)
  watcher.observe(el)
}

async function reachedEnd() {
  if (!canLoadMore.value || loadingSearch.value) return
  await runSearch(true)
  await nextTick()
  nudge()
}

onMounted(() => {
  watcher = new IntersectionObserver(
    entries => { if (entries.some(e => e.isIntersecting)) reachedEnd() },
    { root: scroller.value, rootMargin: '400px 0px' },
  )
  if (sentinel.value) watcher.observe(sentinel.value)
})

onBeforeUnmount(() => {
  watcher?.disconnect()
  watcher = null
})

const batchBusy = ref(false)

function versionLoaders(source: ContentProvider, loader = loaderValue.value) {
  return source === 'spectra' && kind.value === 'datapack' ? [] : loaderFacetFor(kind.value, loader)
}

function startDownload(title: string, position = 1, total = 1) {
  installState.value = { title, position, total, progress: null }
}

function downloadChannel() {
  const state = installState.value
  return new Channel<ContentInstallProgress>((progress) => {
    if (state && installState.value === state) state.progress = progress
  })
}

async function installProject(
  source: ContentProvider,
  instanceId: string,
  version: ModrinthVersion,
  gameVersion: string | undefined,
  loader: LoaderType | undefined,
  progress: Channel<ContentInstallProgress>,
) {
  switch (source) {
    case 'curseforge':
      return curseforge.installWithDeps(instanceId, version.project_id, version.id, gameVersion, loader, progress)
    case 'spectra':
      return { added: await spectra.installWithDeps(instanceId, version.project_id, version.id, gameVersion, loader, progress), blocked: [] }
    case 'modrinth':
      return { added: await modrinth.installWithDeps(instanceId, version.id, gameVersion, loader, progress), blocked: [] }
  }
}

async function installPicked() {
  const instanceId = config.value?.instanceId
  if (busy.value || !instanceId || !picked.value.length) return
  const targets = [...picked.value]
  const targetGame = gameVersionValue.value
  const targetLoader = loaderValue.value
  batchBusy.value = true
  const taskId = activity.startTask(t('activity.installingMods', { n: targets.length }))
  let done = 0
  let hasBlocked = false

  try {
    for (const [index, entry] of targets.entries()) {
      const { hit, provider: source } = entry
      startDownload(hit.title, index + 1, targets.length)
      try {
        const list = await providers[source].versions(
          hit.project_id,
          versionLoaders(source, targetLoader),
          targetGame ? [targetGame] : undefined,
        )
        const version = newestVersion(list)
        if (!version) throw new Error(t('modrinth.noVersions'))
        const result = await installProject(source, instanceId, version, targetGame, targetLoader, downloadChannel())
        hasBlocked ||= !!result.blocked.length
        removePick(entry.key)
        if (result.added.length) done++
      } catch (e) {
        toast.add({ title: `${hit.title}: ${errorText(e)}`, color: 'error' })
      }
    }

    if (done) toast.add({ title: t('modrinth.installedMany', { n: done }), color: 'success' })
    if (hasBlocked) blockedModal.open(instanceId)
  } finally {
    await loadInstalled()
    emit('installed', undefined)
    activity.endTask(taskId)
    batchBusy.value = false
    installState.value = null
  }
}

function onBrowserKey(e: KeyboardEvent) {
  if (galleryIndex.value !== null) return
  const typing = ['INPUT', 'TEXTAREA'].includes((e.target as HTMLElement)?.tagName)

  if (e.key === '/' && !typing) {
    e.preventDefault()
    const el = searchInput.value?.inputRef ?? searchInput.value?.$el?.querySelector('input')
    el?.focus()
    return
  }
  if (e.key === 'Escape') {
    if (typing || busy.value) return
    if (showPicked.value) showPicked.value = false
    else if (selected.value) clearDetail()
    else close()
  }
}

onMounted(() => window.addEventListener('keydown', onBrowserKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onBrowserKey))

let debounce: ReturnType<typeof setTimeout> | undefined
watch([query, sort, gameVersion, loader, selectedCategories], () => {
  clearTimeout(debounce)
  debounce = setTimeout(() => runSearch(false), 300)
}, { deep: true })
watch([gameVersion, loader], () => {
  if (selected.value) selectHit(selected.value)
})
onBeforeUnmount(() => {
  clearTimeout(debounce)
  detailSeq++
  searchSeq++
})

function toggleCategory(name: string) {
  selectedCategories.value = selectedCategories.value.includes(name)
    ? selectedCategories.value.filter(c => c !== name)
    : [...selectedCategories.value, name]
}

function isPicked(hit: ModrinthHit) {
  const key = contentKey(provider.value, hit.project_id)
  return picked.value.some(entry => entry.key === key)
}

function clearPicked() {
  picked.value = []
  showPicked.value = false
}

function removePick(key: string) {
  picked.value = picked.value.filter(entry => entry.key !== key)
  if (!picked.value.length) showPicked.value = false
}

function togglePick(hit: ModrinthHit) {
  if (busy.value) return
  const key = contentKey(provider.value, hit.project_id)
  if (isPicked(hit)) removePick(key)
  else picked.value.push({ key, hit, provider: provider.value })
}

const canPick = computed(() => mode.value === 'install' && !!config.value?.instanceId)
let detailSeq = 0

function clearDetail() {
  detailSeq++
  selected.value = null
  versions.value = []
  detailAuthor.value = null
  galleryIndex.value = null
}

async function loadVersions(hit: ModrinthHit, source: ContentProvider, isCurrent: () => boolean) {
  versions.value = []
  loadingVersions.value = true
  try {
    const list = await providers[source].versions(
      hit.project_id,
      versionLoaders(source),
      gameVersionValue.value ? [gameVersionValue.value] : undefined,
    )
    if (isCurrent()) versions.value = list
  } catch (e) {
    if (isCurrent()) toast.add({ title: errorText(e), color: 'error' })
  } finally {
    if (isCurrent()) loadingVersions.value = false
  }
}

async function translate() {
  try {
    await toggleTranslation(selected.value?.title, selected.value?.description)
  } catch {
    toast.add({ title: t('modrinth.translateFailed'), color: 'error' })
  }
}

function selectHit(hit: ModrinthHit) {
  const source = provider.value
  rememberRecent(hit, source)
  selected.value = hit
  const seq = ++detailSeq
  const isCurrent = () => seq === detailSeq && provider.value === source
  showAllVersions.value = false
  detailAuthor.value = null
  bodyHtml.value = ''
  translatedHtml.value = ''
  gallery.value = []
  galleryIndex.value = null
  detailTab.value = 'description'
  loadingBody.value = true

  void providers[source].project(hit.project_id)
    .then((project) => {
      if (!isCurrent()) return
      detailAuthor.value = project.author ?? null
      gallery.value = project.gallery ?? []
      return renderBody(project.body, isCurrent)
    })
    .catch(() => { if (isCurrent()) bodyHtml.value = '' })
    .finally(() => { if (isCurrent()) loadingBody.value = false })

  void loadVersions(hit, source, isCurrent)
}

async function doInstall(version: ModrinthVersion) {
  const cfg = config.value
  const hit = selected.value
  if (!cfg || !hit || busy.value) return
  const source = provider.value
  const targetGame = gameVersionValue.value
  const targetLoader = loaderValue.value
  const name = hit.title
  startDownload(name)
  installing.value = version.id
  const taskId = activity.startTask(
    cfg.mode === 'createModpack' ? t('activity.installingModpack', { name }) : t('activity.installingMod', { name }),
  )
  try {
    if (cfg.mode === 'createModpack') {
      let instance
      if (source === 'curseforge') {
        instance = await curseforge.installModpack(version.project_id, version.id, null, downloadChannel())
      } else if (source === 'spectra') {
        instance = await spectra.installModpack(version.project_id, version.id, downloadChannel())
      } else {
        const file = version.files.find(f => f.primary) ?? version.files[0]
        if (!file) throw new Error(t('modrinth.noFile'))
        instance = await modrinth.installModpack(file, null, hit.icon_url, hit.project_id, version.id, downloadChannel())
      }
      await instances.load()
      toast.add({ title: t('modrinth.installed', { name: instance.name }), color: 'success' })
      emit('installed', instance)
      close()
    } else if (cfg.instanceId) {
      const result = await installProject(source, cfg.instanceId, version, targetGame, targetLoader, downloadChannel())
      const deps = result.added.filter(i => i.dependency).length
      if (result.added.length) {
        toast.add({
          title: deps > 0 ? t('modrinth.installedWithDeps', { name, n: deps }) : t('modrinth.installed', { name }),
          color: 'success',
        })
      }
      if (result.blocked.length) blockedModal.open(cfg.instanceId)
    }
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    if (cfg.mode === 'install') {
      await loadInstalled()
      emit('installed', undefined)
    }
    activity.endTask(taskId)
    installing.value = null
    installState.value = null
  }
}

function openProjectPage(hit: ModrinthHit) {
  const id = encodeURIComponent(hit.project_id)
  const url = {
    curseforge: `https://www.curseforge.com/projects/${id}`,
    modrinth: `https://modrinth.com/project/${encodeURIComponent(hit.slug || hit.project_id)}`,
    spectra: `https://usespectra.app/project/${id}`,
  }[provider.value]
  openUrl(url).catch(() => {  })
}

const neededBy = ref<string[]>([])

async function doUninstall(sure = false) {
  const cfg = config.value
  const hit = selected.value
  const item = selectedInstalled.value
  if (!cfg?.instanceId || !hit || !item || busy.value) return
  const name = item.name || hit.title
  uninstalling.value = true
  if (!sure) {
    const need = await invoke<{ name: string }[]>('mods_that_need', { instanceId: cfg.instanceId, filenames: [item.filename] }).catch(() => [])
    neededBy.value = need.map(n => n.name)
    if (need.length) {
      uninstalling.value = false
      return
    }
  }
  neededBy.value = []
  const taskId = activity.startTask(t('activity.uninstallingMod', { name }))
  try {
    await invoke('delete_mod', { instanceId: cfg.instanceId, filename: item.filename })
    await loadInstalled()
    toast.add({ title: t('modrinth.uninstalled', { name }), color: 'success' })
    emit('installed', undefined)
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    activity.endTask(taskId)
    uninstalling.value = false
  }
}

function versionTypeColor(type: string) {
  if (type === 'release') return 'success' as const
  if (type === 'beta') return 'warning' as const
  return 'neutral' as const
}

async function applyConfig() {
  if (!config.value) return
  loadPrefs()
  clearPicked()
  const cfg = config.value
  provider.value = ONLY_IN[cfg.kind] ?? 'modrinth'
  curseforge.enabled().then(v => (cfEnabled.value = v)).catch(() => (cfEnabled.value = false))
  query.value = cfg.query ?? ''
  if (cfg.query) sort.value = 'relevance'
  gameVersion.value = (cfg.kind !== 'schematic' && cfg.gameVersion) || ANY
  loader.value = usesLoaderFilter(cfg.kind) ? (cfg.loader ?? ANY) : ANY
  selectedCategories.value = []
  showFilters.value = false
  clearDetail()
  hits.value = []
  installedItems.value = new Map()
  loadInstalled()

  if (!mcVersions.value.length) {
    try {
      mcVersions.value = (await meta.getMinecraftVersions(true)).map(v => v.id)
    } catch {  }
  }
  loadCategories()
  runSearch(false)
}

watch(config, applyConfig, { immediate: true, deep: true })

function loadCategories() {
  const source = provider.value
  const k = kind.value
  categories.value = []
  const request = source === 'modrinth'
    ? modrinth.categories(searchProjectType(k))
    : providers[source].categories(k)
  request.then((results) => {
    if (provider.value === source && kind.value === k) categories.value = results
  }).catch(() => {})
}

watch(provider, () => {
  clearDetail()
  hits.value = []
  totalHits.value = 0
  if (provider.value === 'spectra' && sort.value === 'follows') sort.value = 'relevance'
  selectedCategories.value = []
  showFilters.value = false
  loadCategories()
  runSearch(false)
})

</script>

