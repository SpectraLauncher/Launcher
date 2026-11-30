<template>
  <div id="setting-changelog" class="space-y-1.5">
    <details
      v-for="(r, i) in releases"
      :key="r.version"
      class="group rounded-xl bg-muted"
      :open="r.version === version || (!listed && i === 0)"
    >
      <summary class="flex cursor-pointer list-none items-center gap-3 rounded-xl px-4 py-3 transition-colors hover:bg-elevated [&::-webkit-details-marker]:hidden">
        <span class="text-[15px] font-semibold tabular-nums text-highlighted">{{ r.version }}</span>
        <span v-if="r.version === version" class="text-[13px] text-muted">{{ $t('settings.changelog.current') }}</span>
        <UIcon name="i-lucide-chevron-right" class="ml-auto size-4 text-muted transition-transform group-open:rotate-90" />
      </summary>
      <!-- eslint-disable-next-line vue/no-v-html -- sanitised below -->
      <div class="mk-md max-w-[80ch] px-4 pb-4" v-html="r.html" />
    </details>
    <p v-if="error" role="alert" class="text-[13px] text-error">{{ error }}</p>
  </div>
</template>

<script setup lang="ts">
const props = defineProps<{ version: string }>()

const releases = shallowRef<{ version: string, html: string }[]>([])
const error = ref('')
const listed = computed(() => releases.value.some(r => r.version === props.version))

onMounted(async () => {
  try {
    const [{ default: raw }, { marked }, { default: DOMPurify }] = await Promise.all([
      import('~~/release.txt?raw'), import('marked'), import('dompurify'),
    ])
    releases.value = parseReleases(raw).map(({ version, body }) => ({
      version,
      html: DOMPurify.sanitize(marked.parse(body, { async: false })),
    }))
  } catch (e) {
    error.value = errorText(e)
  }
})
</script>
