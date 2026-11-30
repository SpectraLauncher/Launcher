<template>
  <div class="flex h-80 w-72 flex-col">
    <div class="shrink-0 p-2 pb-1.5">
      <UInput v-model="query" autofocus icon="i-lucide-search" size="sm" class="w-full" :placeholder="$t('chat.emojiSearch')" :aria-label="$t('chat.emojiSearch')" @keydown.enter.prevent="shown[0] && pick(shown[0].emojis[0]!.unicode)" />
    </div>

    <div v-if="!query.trim() && set" role="tablist" class="flex shrink-0 border-b border-default px-1">
      <button
        v-for="g in set.groups"
        :key="g.key"
        type="button"
        role="tab"
        :aria-selected="group === g.key"
        :aria-label="g.label"
        :title="g.label"
        class="-mb-px flex h-8 min-w-0 flex-1 items-center justify-center border-b-2 transition-colors"
        :class="group === g.key ? 'border-primary text-highlighted' : 'border-transparent text-muted hover:text-highlighted'"
        @click="group = g.key"
      >
        <UIcon :name="ICONS[g.key] ?? 'i-lucide-smile'" class="size-4" />
      </button>
    </div>

    <div ref="scroller" class="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
      <p v-if="failed" role="alert" class="py-6 text-center text-[13px] text-error">{{ failed }}</p>
      <p v-else-if="set && !shown.length" class="py-6 text-center text-[13px] text-muted">{{ $t('chat.emojiNone') }}</p>
      <section v-for="part in shown" :key="part.key">
        <h3 class="sticky top-0 bg-default py-1.5 text-[13px] font-medium text-toned">{{ part.label }}</h3>
        <div class="grid grid-cols-8">
          <button
            v-for="e in part.emojis"
            :key="e.unicode"
            type="button"
            class="flex aspect-square items-center justify-center rounded-md text-xl leading-none transition-colors hover:bg-accented focus-visible:bg-accented"
            :aria-label="e.label"
            :title="e.label"
            @click="pick(e.unicode)"
          >{{ e.unicode }}</button>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
const emit = defineEmits<{ pick: [emoji: string] }>()

const ICONS: Record<string, string> = {
  'smileys-emotion': 'i-lucide-smile',
  'people-body': 'i-lucide-hand',
  'animals-nature': 'i-lucide-leaf',
  'food-drink': 'i-lucide-utensils',
  'travel-places': 'i-lucide-plane',
  'activities': 'i-lucide-trophy',
  'objects': 'i-lucide-lightbulb',
  'symbols': 'i-lucide-hash',
  'flags': 'i-lucide-flag',
}
const MAX_FOUND = 80

const { t, locale } = useI18n()
const { platform } = usePlatform()

const set = shallowRef<EmojiSet | null>(null)
const failed = ref('')
const query = ref('')
const group = ref('smileys-emotion')
const recent = recentEmoji()
const scroller = ref<HTMLElement | null>(null)
watch([group, query], () => scroller.value?.scrollTo(0, 0))

onMounted(async () => {
  try {
    set.value = await loadEmoji(locale.value, platform.value !== 'windows')
  } catch (e) {
    failed.value = errorText(e)
  }
})

const shown = computed(() => {
  if (!set.value) return []
  const q = query.value.trim().toLowerCase()
  if (q) {
    const starts = (e: Emoji) => e.label.toLowerCase().startsWith(q)
    const found = set.value.all
      .filter(e => e.label.toLowerCase().includes(q) || e.tags?.some(tag => tag.toLowerCase().startsWith(q)))
      .sort((a, b) => Number(starts(b)) - Number(starts(a)))
      .slice(0, MAX_FOUND)
    return found.length ? [{ key: 'found', label: t('chat.emojiFound'), emojis: found }] : []
  }
  const parts = set.value.groups.filter(g => g.key === group.value)
  if (group.value !== set.value.groups[0]?.key) return parts
  const known = recent.map(u => set.value!.all.find(e => e.unicode === u)).filter(e => !!e)
  return [{ key: 'recent', label: t('chat.emojiRecent'), emojis: known }, ...parts]
})

function pick(emoji: string) {
  rememberEmoji(emoji)
  emit('pick', emoji)
}
</script>
