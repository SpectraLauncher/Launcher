<template>
  <div>
    <p class="mb-5 max-w-[75ch] text-[13px] text-muted">{{ $t('skins.outfits.desc') }}</p>

    <p v-if="error" role="alert" class="mb-4 text-[13px] text-error">{{ error }}</p>
    <p v-if="!ready" class="text-[13px] text-muted">{{ $t('skins.outfits.needWardrobe') }}</p>
    <template v-else>
      <form class="flex flex-wrap items-center gap-2" @submit.prevent="saveCurrent">
        <UInput v-model="name" size="sm" class="w-64" maxlength="40" :placeholder="$t('skins.outfits.namePlaceholder')" :aria-label="$t('skins.outfits.name')" />
        <UButton type="submit" size="sm" icon="i-lucide-bookmark-plus" :disabled="!worn.length || !name.trim()" :label="$t('skins.outfits.saveCurrent')" />
        <span v-if="!worn.length" class="text-[13px] text-muted">{{ $t('skins.outfits.nothingWorn') }}</span>
      </form>

      <p v-if="!outfits.length" class="mt-6 text-[13px] text-muted">{{ $t('skins.outfits.empty') }}</p>
      <ul v-else class="mt-6 grid gap-3">
        <li v-for="o in outfits" :key="o.id" class="flex flex-wrap items-center gap-3 rounded-xl border px-4 py-3" :class="isWorn(o) ? 'border-primary bg-primary/10' : 'border-default bg-muted'">
          <div class="min-w-0 flex-1">
            <p class="flex items-center gap-2 text-sm font-medium text-highlighted">
              {{ o.name }}
              <UIcon v-if="isWorn(o)" name="i-lucide-circle-check" class="size-4 text-primary" :aria-label="$t('skins.outfits.worn')" :title="$t('skins.outfits.worn')" />
              <UIcon v-if="!o.account && !syncing" name="i-lucide-cloud-off" class="size-4 text-dimmed" :aria-label="$t('skins.outfits.onlyHere')" :title="$t('skins.outfits.onlyHere')" />
            </p>
            <p class="mt-0.5 text-[13px] text-muted">
              {{ o.wear.map(title).join(', ') }}
              <span v-if="missing(o)" class="text-warning"> · {{ $t('skins.outfits.unavailable', missing(o)) }}</span>
            </p>
          </div>
          <UButton size="sm" icon="i-lucide-shirt" :disabled="locked || isWorn(o) || !usable(o).length" :label="$t('skins.outfits.wear')" @click="apply(o)" />
          <UButton size="sm" color="neutral" variant="ghost" icon="i-lucide-trash-2" :aria-label="$t('skins.outfits.delete', { name: o.name })" :title="$t('skins.outfits.delete', { name: o.name })" @click="remove(o)" />
        </li>
      </ul>
    </template>
  </div>
</template>

<script setup lang="ts">
interface Outfit {
  id: string
  name: string
  wear: string[]
  settings: Record<string, DecorationSettings>
  /** The Spectra account that has it too. Without one it is still only on this computer. */
  account?: string
}

const props = defineProps<{
  items: WardrobeItem[]
  worn: string[]
  owned: string[]
  settings: Record<string, DecorationSettings>
  ready: boolean
  locked: boolean
  error: string
}>()
const emit = defineEmits<{ apply: [wear: string[], settings: Record<string, DecorationSettings>] }>()

const { user, api } = useSpectraAccount()
const { t } = useI18n()
const toast = useToast()

// The account has the outfits; the copy here is for when there is no connection.
const KEY = 'spectra:outfits'
const PATH = '/api/catalog/decorations/outfits'
const all = ref<Outfit[]>((() => {
  try { return JSON.parse(localStorage.getItem(KEY) ?? '[]') }
  catch { return [] }
})())
const store = () => localStorage.setItem(KEY, JSON.stringify(all.value))
const outfits = computed(() => all.value.filter(o => !o.account || o.account === user.value?.id))
const syncing = ref(false)

/** Sends the outfits the account does not have yet, then shows what it has. */
async function sync() {
  const me = user.value?.id
  if (!me || syncing.value) return
  syncing.value = true
  try {
    for (const o of all.value.filter(o => !o.account)) {
      await api('PUT', `${PATH}/${o.id}`, { name: o.name, wear: o.wear, settings: o.settings })
        .then(() => { o.account = me; store() })
        .catch(() => {})
    }
    const { outfits: there } = await api<{ outfits: Outfit[] }>('GET', PATH)
    all.value = [...all.value.filter(o => o.account !== me), ...there.map(o => ({ ...o, account: me }))]
    store()
  } catch {
    // No connection: the copy here stays, and what was not sent goes next time.
  } finally {
    syncing.value = false
  }
}
watch(() => props.ready && user.value?.id, (id) => { if (id) void sync() }, { immediate: true })
const name = ref('')

const itemOf = (id: string) => props.items.find(item => item.id === id)
const title = (id: string) => itemOf(id)?.title ?? id
/** Still listed and free or bought: what can be put on now. */
const usable = (o: Outfit) => o.wear.filter((id) => {
  const item = itemOf(id)
  return item && (!item.priceMinor || props.owned.includes(id))
})
const missing = (o: Outfit) => o.wear.length - usable(o).length
const optionsOf = (ids: string[], settings: Record<string, DecorationSettings>) =>
  Object.fromEntries(ids.flatMap((id) => {
    const item = itemOf(id)
    const clean = item ? cleanSettings(item, settings[id]) : {}
    return Object.keys(clean).length ? [[id, clean]] : []
  }))
const key = (wear: string[], settings: Record<string, DecorationSettings>) => JSON.stringify([[...wear].sort(), optionsOf([...wear].sort(), settings)])
const isWorn = (o: Outfit) => key(props.worn, props.settings) === key(usable(o), o.settings)

function saveCurrent() {
  if (!props.worn.length || !name.value.trim()) return
  all.value = [...all.value, { id: crypto.randomUUID(), name: name.value.trim(), wear: [...props.worn], settings: optionsOf(props.worn, props.settings) }]
  store()
  name.value = ''
  void sync()
}

async function remove(o: Outfit) {
  // Taken off the account first, or it would come back from there.
  if (o.account) {
    try { await api('DELETE', `${PATH}/${o.id}`) }
    catch (e) { return toast.add({ title: errorText(e), color: 'error' }) }
  }
  all.value = all.value.filter(one => one.id !== o.id)
  store()
}

function apply(o: Outfit) {
  const wear = usable(o)
  emit('apply', wear, optionsOf(wear, o.settings))
}
</script>
