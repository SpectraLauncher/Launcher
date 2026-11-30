<template>
  <SettingsGroup :title="$t('settings.language.available')">
    <p class="pb-1 text-[13px] text-muted">{{ $t('settings.language.auto') }}</p>
    <div id="setting-language" class="space-y-1.5" role="radiogroup" :aria-label="$t('settings.language.label')">
      <button
        v-for="l in languages"
        :key="l.code"
        type="button"
        role="radio"
        :aria-checked="locale === l.code"
        class="flex w-full items-center gap-4 rounded-xl px-4 py-3 text-left transition-colors"
        :class="locale === l.code ? 'bg-primary/10' : 'bg-muted hover:bg-elevated'"
        @click="setLocale(l.code as typeof locale)"
      >
        <FlagIcon :code="l.code" class="h-5 w-7 shrink-0" />
        <span class="min-w-0 flex-1">
          <span class="block truncate text-sm font-medium text-highlighted">{{ l.name }}</span>
          <span v-if="l.local !== l.name" class="block truncate text-[13px] text-muted">{{ l.local }}</span>
        </span>
        <UIcon v-if="locale === l.code" name="i-lucide-check" class="size-5 shrink-0 text-primary" />
      </button>
    </div>
  </SettingsGroup>
</template>

<script setup lang="ts">
const { locale, locales, setLocale } = useI18n()

/** The language's name in the language the launcher is shown in now. */
function localName(code: string) {
  try {
    const name = new Intl.DisplayNames([locale.value], { type: 'language' }).of(code)
    return name ? name.charAt(0).toLocaleUpperCase(locale.value) + name.slice(1) : undefined
  } catch {
    return undefined
  }
}
const languages = computed(() => (locales.value as { code: string, name?: string }[]).map(l => ({
  code: l.code,
  name: l.name ?? l.code,
  local: localName(l.code) ?? l.name ?? l.code,
})))
</script>
