<template>
  <div>
    <SettingsGroup :title="$t('settings.appearance.theme')">
      <div id="setting-theme" class="flex gap-3" role="radiogroup" :aria-label="$t('settings.appearance.theme')">
        <button
          v-for="opt in themes"
          :key="opt.value"
          type="button"
          role="radio"
          class="flex-1 rounded-xl border p-2.5 text-left transition-colors"
          :class="theme.mode === opt.value ? 'border-primary bg-primary/10 ring-1 ring-primary' : 'border-default hover:border-(--ui-border-accented)'"
          :aria-checked="theme.mode === opt.value"
          @click="theme.setMode(opt.value)"
        >
          <ThemeSwatch :mode="opt.value" />
          <span class="mt-2.5 flex items-center gap-2 px-0.5">
            <span class="min-w-0 flex-1 text-sm font-medium text-highlighted">{{ opt.label }}</span>
            <UIcon v-if="theme.mode === opt.value" name="i-lucide-circle-check" class="size-4.5 shrink-0 text-primary" />
          </span>
        </button>
      </div>
    </SettingsGroup>

    <SettingsGroup :title="$t('settings.heads.colours')">
      <SettingsRow id="accent">
        <div class="flex max-w-48 flex-wrap justify-end gap-2 xl:max-w-96" role="radiogroup" :aria-label="$t('settings.appearance.accent')">
          <button
            v-for="c in ACCENT_COLORS"
            :key="c"
            type="button"
            role="radio"
            :title="c"
            :aria-label="c"
            :aria-checked="theme.accent === c"
            class="size-6 rounded-full transition-transform"
            :class="theme.accent === c ? 'ring-2 ring-(--ui-text-highlighted) ring-offset-2 ring-offset-(--ui-bg-muted)' : 'hover:scale-110'"
            :style="{ background: accentHex[c] }"
            @click="theme.setAccent(c)"
          />
        </div>
        <UButton
          icon="i-lucide-rotate-ccw"
          color="neutral"
          variant="ghost"
          size="sm"
          square
          class="disabled:opacity-25"
          :disabled="theme.accent === 'sky'"
          :aria-label="`${$t('settings.reset')}: ${$t('settings.appearance.accent')}`"
          :title="$t('settings.reset')"
          @click="theme.setAccent('sky')"
        />
      </SettingsRow>
    </SettingsGroup>

    <SettingsGroup v-if="addons.themes.length" :title="$t('addons.themes')">
      <p class="pb-1 text-[13px] text-muted">{{ $t('addons.themesDesc') }}</p>
      <div class="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-3">
        <button
          v-for="th in addons.themes"
          :key="th.key"
          type="button"
          class="rounded-xl border p-3 text-left transition-colors"
          :class="theme.addonTheme === th.key ? 'border-primary bg-primary/10 ring-1 ring-primary' : 'border-default hover:border-(--ui-border-accented)'"
          :aria-pressed="theme.addonTheme === th.key"
          @click="theme.applyAddonTheme(th)"
        >
          <span class="block h-10 rounded-lg bg-cover bg-center" :style="swatch(th)" />
          <span class="mt-2.5 block truncate text-sm font-medium text-highlighted">{{ addons.text(th.addonId, th.name, locale) }}</span>
          <span class="block truncate text-[13px] text-muted">{{ $t('addons.themeBy', { name: th.addonName }) }}</span>
        </button>
      </div>
    </SettingsGroup>
  </div>
</template>

<script setup lang="ts">
import { convertFileSrc } from '@tauri-apps/api/core'
import { ACCENT_COLORS, type ThemeMode } from '~/stores/useThemeStore'
import type { InstalledTheme } from '~/stores/useAddonsStore'

const { t, locale } = useI18n()
const theme = useThemeStore()
const addons = useAddonsStore()

const themes = computed<{ value: ThemeMode, label: string }[]>(() => [
  { value: 'dark', label: t('settings.appearance.themeDark') },
  { value: 'oled', label: t('settings.appearance.themeOled') },
  { value: 'squared', label: t('settings.appearance.themeSquared') },
])

const accentHex: Record<string, string> = {
  sky: '#0ea5e9', blue: '#3b82f6', indigo: '#6366f1', violet: '#8b5cf6',
  purple: '#a855f7', pink: '#ec4899', rose: '#f43f5e', red: '#ef4444',
  orange: '#f97316', amber: '#f59e0b', green: '#22c55e', emerald: '#10b981',
  teal: '#14b8a6', cyan: '#06b6d4',
}

function swatch(th: InstalledTheme) {
  if (th.background) return { backgroundImage: `url('${convertFileSrc(th.background)}')` }
  if (th.accent && accentHex[th.accent]) return { background: accentHex[th.accent] }
  return { background: th.mode === 'oled' ? '#000000' : '#16181c' }
}
</script>
