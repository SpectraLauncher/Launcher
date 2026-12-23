<template>
  <UModal v-model:open="open" :dismissible="false" :title="stepTitle" :description="stepDescription" :ui="{ content: 'w-[min(1000px,calc(100vw-32px))] max-w-none overflow-hidden p-0' }">
    <template #content>
      <div class="onboarding-shell">
        <aside class="onboarding-rail">
          <div class="onboarding-brand"><img src="/logo-transparent.png" alt="" width="32" height="32" /><span>Spectra Launcher</span></div>
          <nav :aria-label="t('onboarding.progress')">
            <ol class="onboarding-steps">
              <li v-for="(entry, index) in stepEntries" :key="entry.key">
                <button type="button" class="onboarding-step-link" :class="{ selected: step === index }" :aria-current="step === index ? 'step' : undefined" :disabled="busy" @click="step = index">
                  <UIcon :name="index < step ? 'i-lucide-check' : entry.icon" aria-hidden="true" />
                  <span>{{ t(`onboarding.steps.${entry.key}`) }}</span>
                </button>
              </li>
            </ol>
          </nav>
          <p class="onboarding-progress">{{ t('onboarding.stepCount', { current: step + 1, total: stepEntries.length }) }}</p>
        </aside>

        <div class="onboarding-main">
          <header class="onboarding-heading">
            <h2 ref="heading" tabindex="-1">{{ stepTitle }}</h2>
            <p>{{ stepDescription }}</p>
          </header>
          <div ref="body" class="onboarding-body">
            <div v-if="currentStep.key === 'welcome'" class="space-y-5">
              <img src="/onboarding/woodland.webp" :alt="t('onboarding.imageAlt')" width="1200" height="675" class="onboarding-image" />
              <div v-for="feature in ['instances', 'choice']" :key="feature" class="onboarding-feature">
                <UIcon :name="feature === 'instances' ? 'i-lucide-layers' : 'i-lucide-sliders-horizontal'" aria-hidden="true" />
                <div><h3>{{ t(`onboarding.highlights.${feature}Title`) }}</h3><p>{{ t(`onboarding.highlights.${feature}Text`) }}</p></div>
              </div>
            </div>

            <div v-else-if="currentStep.key === 'account'" :class="accounts.activeAccount ? 'onboarding-account-scene' : 'space-y-5'">
              <div v-if="accounts.activeAccount" class="onboarding-greeting">
                <h3>{{ t('onboarding.greeting', { name: accounts.activeAccount.username }) }}</h3>
                <p>{{ t('onboarding.accountReadyText') }}</p>
                <div class="onboarding-signed-in"><UIcon name="i-lucide-circle-check" aria-hidden="true" /><div><strong>{{ accounts.activeAccount.username }}</strong><span>Minecraft: Java Edition</span></div></div>
              </div>
              <div v-if="accounts.activeAccount" class="onboarding-player-scene">
                <OnboardingCharacter :key="accounts.activeAccount.uuid" :account="accounts.activeAccount" greeting :reduced-motion="reducedMotion" />
              </div>
              <template v-else>
                <UButton block icon="i-lucide-user" :loading="loggingIn === 'microsoft'" :disabled="busy" :label="t('settings.accounts.microsoft')" @click="msLogin" />
                <div class="space-y-2">
                  <label for="onboarding-offline" class="text-[13px] font-medium">{{ t('settings.accounts.offlineUsername') }}</label>
                  <div class="flex flex-wrap gap-2">
                    <UInput id="onboarding-offline" v-model="offlineName" :placeholder="t('settings.accounts.offlineUsername')" :disabled="busy" class="min-w-0 flex-1" @keydown.enter.prevent="offlineLogin" />
                    <UButton color="neutral" variant="soft" :disabled="busy || !offlineName.trim()" :loading="loggingIn === 'offline'" :label="t('settings.accounts.offline')" @click="offlineLogin" />
                  </div>
                </div>
              </template>
              <p v-if="!accounts.activeAccount" class="text-[13px] leading-relaxed text-muted">{{ t('onboarding.accountLater') }}</p>
            </div>

            <div v-else-if="currentStep.key === 'appearance'" class="space-y-6">
              <div class="grid grid-cols-3 gap-3" :aria-label="t('settings.appearance.theme')">
                <button v-for="opt in themeOptions" :key="opt.value" type="button" class="onboarding-theme" :class="{ selected: theme.mode === opt.value }" :aria-pressed="theme.mode === opt.value" @click="theme.setMode(opt.value)">
                  <ThemeSwatch :mode="opt.value" />
                  <span class="mt-3 flex items-center justify-between gap-2 text-[13px] font-medium"><span>{{ opt.label }}</span><UIcon v-if="theme.mode === opt.value" name="i-lucide-check" class="size-4 shrink-0 text-primary" aria-hidden="true" /></span>
                </button>
              </div>
              <div class="space-y-3">
                <p class="text-[13px] font-medium">{{ t('settings.appearance.accent') }}</p>
                <div class="flex flex-wrap gap-3">
                  <button v-for="color in ACCENT_COLORS" :key="color" type="button" class="onboarding-accent" :class="{ selected: theme.accent === color }" :style="{ backgroundColor: accentHex[color] }" :aria-label="color" :title="color" :aria-pressed="theme.accent === color" @click="theme.setAccent(color)" />
                </div>
              </div>
            </div>

            <div v-else-if="currentStep.key === 'minecraft'" class="space-y-6">
              <div class="onboarding-java">
                <UIcon name="i-lucide-coffee" class="size-5 shrink-0 text-muted" aria-hidden="true" />
                <p class="min-w-0 flex-1 text-[13px] leading-relaxed">{{ java.scanning.value ? t('settings.java.scanning') : java.installations.value.length ? t('onboarding.javaFound', { n: java.installations.value.length }) : t('onboarding.javaAuto') }}</p>
                <UButton size="sm" color="neutral" variant="soft" :loading="java.scanning.value" :label="t('settings.java.autoDetect')" @click="java.scan()" />
              </div>
              <div class="space-y-4">
                <div class="flex flex-wrap items-center justify-between gap-2"><label for="onboarding-memory" class="text-[13px] font-medium">{{ t('onboarding.ram') }}</label><output class="tabular-nums text-[15px] font-semibold text-highlighted">{{ memoryLabel }}</output></div>
                <USlider id="onboarding-memory" v-model="ram" :min="sysMem.minMb" :max="sysMem.maxMb.value" :step="256" :aria-label="t('onboarding.ram')" />
              </div>
            </div>

            <div v-else-if="currentStep.key === 'privacy'" class="space-y-1">
              <div v-for="key in ONBOARDING_PRIVACY_KEYS" :key="key" class="onboarding-preference">
                <div class="min-w-0"><h3 class="flex flex-wrap items-center gap-2">{{ t(`settings.privacy.${key}`) }}<UBadge v-if="key === 'crash_reports'" color="neutral" variant="subtle" size="xs" label="WIP" /></h3><p>{{ t(`settings.privacy.${key}Desc`) }}</p></div>
                <USwitch v-if="settings" v-model="settings[key]" :aria-label="t(`settings.privacy.${key}`)" class="shrink-0" />
              </div>
            </div>

            <div v-else-if="currentStep.key === 'decorations'" class="onboarding-account-scene">
              <div class="onboarding-greeting">
                <h3>{{ t('settings.game.cosmeticsTitle') }}</h3>
                <p>{{ t('onboarding.decorationsChoice') }}</p>
                <div class="onboarding-outfit-choice"><span>{{ t('onboarding.useDecorations') }}</span><USwitch v-if="settings" v-model="settings.cosmetics_enabled" :aria-label="t('settings.game.cosmeticsTitle')" class="shrink-0" /></div>
                <p class="onboarding-preview-note">{{ t('onboarding.previewOnly') }}</p>
              </div>
              <div class="onboarding-player-scene">
                <OnboardingCharacter :key="accounts.activeAccount?.uuid || 'default'" :account="accounts.activeAccount" :outfit="decorationsEnabled" :reduced-motion="reducedMotion" />
              </div>
            </div>
          </div>

          <div v-if="problem" class="onboarding-error" role="alert"><p>{{ problem }}</p><UButton v-if="!settings" size="xs" color="neutral" variant="soft" :loading="loadingSettings" :label="t('onboarding.retry')" @click="loadSettings" /></div>
          <footer class="onboarding-footer">
            <div class="flex flex-wrap gap-1">
              <UButton v-if="step > 0" color="neutral" variant="ghost" :disabled="busy" :label="t('create.back')" @click="() => { step-- }" />
              <UButton color="neutral" variant="ghost" :disabled="busy || loadingSettings" :label="t('onboarding.skip')" @click="skipSetup" />
            </div>
            <UButton v-if="step < stepEntries.length - 1" :disabled="busy" :label="t('onboarding.next')" trailing-icon="i-lucide-arrow-right" @click="() => { step++ }" />
            <UButton v-else :loading="saving" :disabled="busy || loadingSettings || !settings" icon="i-lucide-check" :label="t('onboarding.openLauncher')" @click="complete" />
          </footer>
        </div>
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { invoke, isTauri } from '@tauri-apps/api/core'
import { ACCENT_COLORS, type ThemeMode } from '~/stores/useThemeStore'
import type { Settings } from '~/types/launcher'
import { ONBOARDING_PRIVACY_KEYS, onboardingSettings } from '~/utils/onboardingSettings'
import { ONBOARDING_STEPS } from '~/utils/onboardingPresentation'
import OnboardingCharacter from './OnboardingCharacter.vue'

const { open, isDone, finish } = useOnboarding()
const accounts = useAccountStore()
const theme = useThemeStore()
const java = useJava()
const sysMem = useSystemMemory()
const toast = useToast()
const { t, locale } = useI18n()
const step = ref(0)
const offlineName = ref('')
const loggingIn = ref<'microsoft' | 'offline' | null>(null)
const saving = ref(false)
const loadingSettings = ref(false)
const problem = ref('')
const ram = ref(4096)
const settings = ref<Settings | null>(null)
const heading = ref<HTMLElement>()
const body = ref<HTMLElement>()
const busy = computed(() => saving.value || loggingIn.value !== null)
const stepEntries = ONBOARDING_STEPS
const currentStep = computed(() => stepEntries[step.value]!)
const stepTitle = computed(() => t(`onboarding.${currentStep.value.key === 'account' && accounts.activeAccount ? 'accountReadyTitle' : currentStep.value.title}`))
const stepDescription = computed(() => t(`onboarding.${currentStep.value.key === 'account' && accounts.activeAccount ? 'accountReadyDescription' : currentStep.value.description}`))
const decorationsEnabled = computed(() => settings.value?.cosmetics_enabled !== false)
const reducedMotion = ref(window.matchMedia('(prefers-reduced-motion: reduce)').matches)
const motionPreference = window.matchMedia('(prefers-reduced-motion: reduce)')
function motionChanged() { reducedMotion.value = motionPreference.matches }
onMounted(() => { motionPreference.addEventListener('change', motionChanged) })
onBeforeUnmount(() => { motionPreference.removeEventListener('change', motionChanged) })
const memoryLabel = computed(() => `${new Intl.NumberFormat(locale.value, { maximumFractionDigits: 1 }).format(ram.value / 1024)} GB`)
const themeOptions = computed<{ value: ThemeMode, label: string }[]>(() => [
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

async function loadSettings() {
  loadingSettings.value = true
  problem.value = ''
  try {
    settings.value = await invoke<Settings>('get_settings')
    settings.value.cosmetics_enabled ??= true
    ram.value = Math.max(sysMem.minMb, Math.min(settings.value.default_memory_mb, sysMem.maxMb.value))
  } catch (error) { problem.value = errorText(error) }
  finally { loadingSettings.value = false }
}

onMounted(() => { if (!isDone()) open.value = true })
watch(open, async (value) => {
  if (!value) return
  // Named steps are development previews only; native onboarding always starts at Welcome.
  const previewStep = import.meta.dev && !isTauri() ? new URLSearchParams(window.location.search).get('onboarding') : null
  step.value = Math.max(0, stepEntries.findIndex(entry => entry.key === previewStep))
  void accounts.load()
  void java.scan()
  await sysMem.ensure()
  await loadSettings()
}, { immediate: true })
watch(step, async () => {
  await nextTick()
  if (body.value) body.value.scrollTop = 0
  heading.value?.focus({ preventScroll: true })
})

async function msLogin() {
  if (busy.value) return
  loggingIn.value = 'microsoft'
  try { await accounts.login() }
  catch (error) { toast.add({ title: errorText(error), color: 'error' }) }
  finally { loggingIn.value = null }
}
async function offlineLogin() {
  const name = offlineName.value.trim()
  if (!name || busy.value) return
  loggingIn.value = 'offline'
  try { await accounts.loginOffline(name) }
  catch (error) { toast.add({ title: errorText(error), color: 'error' }) }
  finally { loggingIn.value = null }
}
async function complete() {
  if (!settings.value || busy.value) return
  saving.value = true
  problem.value = ''
  try {
    const current = await invoke<Settings>('get_settings')
    await invoke('save_settings', { settings: onboardingSettings(current, settings.value, ram.value, sysMem.minMb, sysMem.maxMb.value) })
    finish()
  } catch (error) { problem.value = errorText(error) }
  finally { saving.value = false }
}
async function skipSetup() {
  if (busy.value || loadingSettings.value) return
  // A failed load can be dismissed, but setup must be offered again next time.
  if (!settings.value) { open.value = false; return }
  await complete()
}
</script>

<style scoped>
.onboarding-shell { display: grid; grid-template-columns: 210px minmax(0, 1fr); height: min(660px, calc(100dvh - 72px)); min-height: 0; background: var(--ui-bg); color: var(--ui-text); }
.onboarding-rail { display: flex; flex-direction: column; min-width: 0; gap: 28px; padding: 26px 16px 20px; border-right: 1px solid var(--ui-border); background: var(--ui-bg-muted); }
.onboarding-brand { display: flex; align-items: center; gap: 9px; color: var(--ui-text-highlighted); font-size: 13px; font-weight: 600; }
.onboarding-brand img { flex-shrink: 0; width: 30px; height: 30px; }
.onboarding-steps { display: flex; flex-direction: column; gap: 6px; }
.onboarding-step-link { display: flex; align-items: center; gap: 10px; width: 100%; padding: 10px; border: 1px solid transparent; border-radius: 8px; color: var(--ui-text-muted); text-align: left; font-size: 13px; line-height: 1.4; cursor: pointer; transition: background .16s ease, color .16s ease, border-color .16s ease; }
.onboarding-step-link .iconify { flex-shrink: 0; width: 16px; height: 16px; }
.onboarding-step-link:hover:not(:disabled) { background: var(--ui-bg-elevated); color: var(--ui-text-highlighted); }
.onboarding-step-link.selected { border-color: color-mix(in oklab, var(--ui-primary) 30%, transparent); background: color-mix(in oklab, var(--ui-primary) 10%, transparent); color: var(--ui-primary); }
.onboarding-step-link:disabled { cursor: wait; }
.onboarding-progress { margin-top: auto; padding: 0 10px; color: var(--ui-text-muted); font-size: 12px; font-variant-numeric: tabular-nums; }
.onboarding-main { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
.onboarding-heading { flex-shrink: 0; padding: 26px 28px 20px; }
.onboarding-heading h2 { color: var(--ui-text-highlighted); font-size: 22px; line-height: 1.25; font-weight: 600; letter-spacing: -.025em; overflow-wrap: anywhere; }
.onboarding-heading h2:focus { outline: none; }
.onboarding-heading > p { margin-top: 8px; max-width: 56ch; color: var(--ui-text-muted); font-size: 13px; line-height: 1.65; }
.onboarding-body { flex: 1; min-height: 0; overflow-y: auto; padding: 0 28px 24px; }
.onboarding-image { display: block; width: 100%; height: 164px; border-radius: 12px; object-fit: cover; object-position: center 56%; }
.onboarding-feature { display: flex; align-items: flex-start; gap: 12px; }
.onboarding-feature > .iconify { flex-shrink: 0; width: 18px; height: 18px; margin-top: 2px; color: var(--ui-text-muted); }
.onboarding-feature h3, .onboarding-preference h3 { color: var(--ui-text-highlighted); font-size: 13px; font-weight: 500; }
.onboarding-feature p, .onboarding-preference p { margin-top: 4px; color: var(--ui-text-muted); font-size: 12px; line-height: 1.6; }
.onboarding-account, .onboarding-java { display: flex; align-items: center; gap: 12px; padding: 16px; border: 1px solid var(--ui-border); border-radius: 12px; background: var(--ui-bg-muted); }
.onboarding-account-scene { display: grid; grid-template-columns: minmax(0, .9fr) minmax(0, 1.1fr); gap: 28px; min-height: 340px; }
.onboarding-greeting { align-self: center; }
.onboarding-greeting h3 { color: var(--ui-text-highlighted); font-size: clamp(22px, 2.5vw, 28px); line-height: 1.2; font-weight: 600; letter-spacing: -.025em; overflow-wrap: anywhere; }
.onboarding-greeting > p { margin-top: 12px; font-size: 13px; line-height: 1.65; color: var(--ui-text-muted); }
.onboarding-signed-in { display: flex; align-items: center; gap: 12px; margin-top: 24px; padding-block: 16px; border-top: 1px solid var(--ui-border); border-bottom: 1px solid var(--ui-border); }
.onboarding-signed-in > .iconify { width: 20px; height: 20px; flex-shrink: 0; color: var(--ui-primary); }
.onboarding-signed-in strong { display: block; font-size: 13px; font-weight: 500; color: var(--ui-text-highlighted); overflow-wrap: anywhere; }
.onboarding-signed-in span { display: block; margin-top: 4px; font-size: 11px; color: var(--ui-text-muted); }
.onboarding-player-scene { min-width: 0; }
.onboarding-theme { min-width: 0; padding: 10px; border: 1px solid var(--ui-border); border-radius: 12px; background: var(--ui-bg-muted); text-align: left; cursor: pointer; }
.onboarding-theme:hover { border-color: var(--ui-border-accented); }
.onboarding-theme.selected { border-color: var(--ui-primary); }
.onboarding-accent { width: 28px; height: 28px; border: 2px solid transparent; border-radius: 50%; cursor: pointer; }
.onboarding-accent.selected { outline: 2px solid var(--ui-text-highlighted); outline-offset: 3px; }
.onboarding-preference { display: flex; align-items: flex-start; justify-content: space-between; gap: 18px; padding: 14px 0; border-bottom: 1px solid var(--ui-border); }
.onboarding-preference:first-child { padding-top: 0; }
.onboarding-preference:last-child { border-bottom: 0; }
.onboarding-outfit-choice { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding-block: 18px; margin-top: 20px; border-top: 1px solid var(--ui-border); border-bottom: 1px solid var(--ui-border); font-size: 13px; font-weight: 500; color: var(--ui-text-highlighted); }
.onboarding-preview-note { font-size: 11px !important; }
.onboarding-error { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; margin: 0 28px 16px; padding: 12px; border: 1px solid var(--ui-border-accented); border-radius: 8px; font-size: 12px; line-height: 1.5; overflow-wrap: anywhere; }
.onboarding-footer { display: flex; align-items: center; justify-content: space-between; flex-shrink: 0; gap: 12px; padding: 16px 24px; border-top: 1px solid var(--ui-border); }
@media (max-width: 700px) { .onboarding-shell { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); height: calc(100dvh - 32px); }.onboarding-rail { gap: 16px; padding: 16px; border-right: 0; border-bottom: 1px solid var(--ui-border); }.onboarding-brand img { width: 24px; height: 24px; }.onboarding-steps { flex-direction: row; overflow-x: auto; }.onboarding-step-link { width: auto; white-space: nowrap; padding: 8px; }.onboarding-progress { display: none; }.onboarding-heading { padding: 20px 20px 16px; }.onboarding-body { padding: 0 20px 20px; }.onboarding-footer { padding: 14px; gap: 8px; flex-wrap: wrap; }.onboarding-error { margin-inline: 20px; }.onboarding-image { height: 140px; } }
@media (prefers-reduced-motion: reduce) { .onboarding-step-link { transition: none; } }
@media (max-width: 700px) { .onboarding-account-scene { grid-template-columns: minmax(0, 1fr); gap: 20px; }.onboarding-player-scene { height: 300px; }.onboarding-signed-in { margin-top: 16px; } }
</style>
