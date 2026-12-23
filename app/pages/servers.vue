<template>
  <div class="h-full overflow-y-auto px-8 pb-10 pt-7">
    <div class="mx-auto max-w-[1400px] space-y-5">
      <div>
        <h1 class="text-[22px] font-semibold tracking-[-0.01em] text-highlighted">{{ $t('servers.title') }}</h1>
        <p class="mt-1 text-sm text-muted">{{ $t('servers.subtitle') }}</p>
      </div>

      <div class="space-y-3">
        <div class="flex flex-wrap items-center gap-2">
          <UInput v-model="query" icon="i-lucide-search" variant="soft" :placeholder="$t('servers.search')" :aria-label="$t('servers.search')" class="min-w-48 flex-1" />
          <USelect v-model="sort" :items="sortItems" value-key="value" :aria-label="$t('servers.sortLabel')" class="w-44" />
          <UButton
            icon="i-lucide-sliders-horizontal"
            :color="filtersOpen ? 'primary' : 'neutral'"
            variant="soft"
            :label="$t('modrinth.filters')"
            :aria-expanded="filtersOpen"
            @click="() => { filtersOpen = !filtersOpen }"
          />
        </div>

        <div v-if="filtersOpen" class="space-y-3 rounded-xl border border-default bg-muted p-4">
          <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
            <UFormField :label="$t('servers.kind')"><USelect v-model="kind" :items="kindItems" value-key="value" class="w-full" /></UFormField>
            <UFormField :label="$t('servers.version')"><USelectMenu v-model="versions" multiple :items="versionItems" :placeholder="$t('modrinth.anyVersion')" class="w-full" /></UFormField>
            <UFormField :label="$t('servers.region')"><USelectMenu v-model="regions" multiple :search-input="false" :items="regionItems" value-key="value" :placeholder="$t('servers.any')" class="w-full" /></UFormField>
            <UFormField :label="$t('servers.languages')"><USelectMenu v-model="languages" multiple :items="languageItems(locale)" value-key="value" :placeholder="$t('servers.any')" class="w-full" /></UFormField>
            <UFormField :label="$t('servers.status')"><USelect v-model="status" :items="statusItems" value-key="value" class="w-full" /></UFormField>
          </div>
          <div v-if="categoryNames.length" class="flex flex-wrap gap-1.5">
            <button
              v-for="name in categoryNames"
              :key="name"
              type="button"
              class="rounded-md px-2 py-1 text-xs font-medium capitalize transition"
              :class="categories.includes(name) ? 'bg-primary/15 text-primary' : 'bg-elevated text-muted hover:bg-accented'"
              :aria-pressed="categories.includes(name)"
              @click="toggleCategory(name)"
            >
              {{ name.replaceAll('-', ' ') }}
            </button>
          </div>
        </div>
      </div>

      <div v-if="error && !hits.length" class="space-y-2">
        <p class="text-sm text-error">{{ error }}</p>
        <UButton size="xs" color="neutral" variant="soft" :label="$t('common.retry')" @click="search()" />
      </div>
      <div v-else-if="loading && !hits.length" class="space-y-2">
        <div v-for="n in 5" :key="n" class="h-24 animate-pulse rounded-xl bg-muted" />
      </div>
      <div v-else-if="!hits.length" class="flex flex-col items-center gap-3 py-24 text-center">
        <UIcon name="i-lucide-server" class="size-10 text-dimmed" />
        <p class="text-sm text-muted">{{ $t('servers.empty') }}</p>
      </div>

      <ul v-else class="space-y-2">
        <li v-for="hit in hits" :key="hit.slug" class="flex items-center gap-4 rounded-xl border border-default bg-muted p-4 transition hover:border-(--ui-border-accented)">
          <img v-if="hit.icon" :src="hit.icon" alt="" class="size-16 shrink-0 rounded-xl object-cover">
          <span v-else class="grid size-16 shrink-0 place-items-center rounded-xl bg-elevated text-muted"><UIcon name="i-lucide-server" class="size-6" /></span>
          <div class="min-w-0 flex-1 space-y-1.5">
            <button type="button" class="block max-w-full truncate text-left font-semibold text-highlighted hover:text-primary" @click="serverJoin.show(hit.slug)">{{ hit.title }}</button>
            <p class="line-clamp-2 text-sm text-muted">{{ hit.summary }}</p>
            <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
              <ServerFacts :server="hit" />
              <span v-for="name in hit.categories.slice(0, 4)" :key="name" class="text-xs capitalize text-dimmed">{{ name.replaceAll('-', ' ') }}</span>
            </div>
          </div>
          <UButton icon="i-lucide-play" variant="soft" :label="$t('servers.play')" @click="serverJoin.play(hit)" />
        </li>
      </ul>

      <div v-if="hits.length && hits.length < total" class="flex flex-col items-center gap-2">
        <p v-if="error" class="text-xs text-error">{{ error }}</p>
        <UButton color="neutral" variant="soft" :loading="loading" :label="$t('servers.more')" @click="search(true)" />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { ListedServer } from '~/utils/servers'

const { t, locale } = useI18n()
const serverJoin = useServerJoin()

const ANY = 'any'
const query = ref('')
const sort = ref('relevance')
const kind = ref(ANY)
const status = ref('online')
const versions = ref<string[]>([])
const regions = ref<string[]>([])
const languages = ref<string[]>([])
const categories = ref<string[]>([])
const filtersOpen = ref(false)

const items = (prefix: string, values: readonly string[]) => values.map(value => ({ value, label: t(`${prefix}.${value}`) }))
const sortItems = computed(() => items('servers.sort', ['relevance', 'plays', 'players', 'follows', 'created', 'updated']))
const kindItems = computed(() => [{ value: ANY, label: t('servers.any') }, ...items('servers.kinds', ['vanilla', 'modpack'])])
const statusItems = computed(() => [{ value: ANY, label: t('servers.any') }, { value: 'online', label: t('servers.online') }, { value: 'offline', label: t('servers.offline') }])
const regionItems = computed(() => items('servers.regions', SERVER_REGIONS))
const versionItems = ref<string[]>([])
const categoryNames = ref<string[]>([])

const hits = ref<ListedServer[]>([])
const total = ref(0)
const loading = ref(false)
const error = ref<string | null>(null)
let latest = 0

async function search(more = false) {
  const turn = ++latest
  loading.value = true
  error.value = null
  try {
    const found = await invoke<{ hits: ListedServer[], total: number }>('servers_search', { filters: {
      q: query.value.trim(),
      sort: sort.value,
      limit: '30',
      offset: String(more ? hits.value.length : 0),
      serverKinds: kind.value === ANY ? '' : kind.value,
      serverStatus: status.value === ANY ? '' : status.value,
      gameVersions: versions.value.join(),
      regions: regions.value.join(),
      languages: languages.value.join(),
      anyCategories: categories.value.join(),
    } })
    if (turn !== latest) return
    hits.value = more ? [...hits.value, ...found.hits] : found.hits
    total.value = found.total
  } catch (e) {
    if (turn !== latest) return
    if (!more) hits.value = []
    error.value = errorText(e)
  } finally {
    if (turn === latest) loading.value = false
  }
}

function toggleCategory(name: string) {
  categories.value = categories.value.includes(name) ? categories.value.filter(c => c !== name) : [...categories.value, name]
}

let debounce: ReturnType<typeof setTimeout> | undefined
watch([query, sort, kind, status, versions, regions, languages, categories], () => {
  clearTimeout(debounce)
  debounce = setTimeout(() => search(), 300)
})
onBeforeUnmount(() => clearTimeout(debounce))

onMounted(async () => {
  void search()
  const facets = await invoke<Record<'gameVersions' | 'categories', { value: string }[]> | null>('servers_facets').catch(() => null)
  versionItems.value = (facets?.gameVersions ?? []).map(f => f.value).sort((a, b) => b.localeCompare(a, 'en', { numeric: true }))
  categoryNames.value = (facets?.categories ?? []).map(f => f.value)
})
</script>
