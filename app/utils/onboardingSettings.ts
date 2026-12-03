import type { Settings } from '../types/launcher'

export const ONBOARDING_PRIVACY_KEYS = ['track_playtime', 'share_activity', 'discord_rpc', 'anonymous_stats', 'crash_reports'] as const

export function onboardingSettings(current: Settings, draft: Settings, memoryMb: number, minMb: number, maxMb: number): Settings {
  const memory = Number.isFinite(memoryMb) ? Math.round(memoryMb) : current.default_memory_mb
  const next = { ...current, default_memory_mb: Math.max(minMb, Math.min(memory, maxMb)), cosmetics_enabled: draft.cosmetics_enabled ?? true }
  for (const key of ONBOARDING_PRIVACY_KEYS) next[key] = draft[key]
  return next
}
