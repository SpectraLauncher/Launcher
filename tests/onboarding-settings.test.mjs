import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ONBOARDING_PRIVACY_KEYS, onboardingSettings } from '../app/utils/onboardingSettings.ts'

const current = {
  default_memory_mb: 4096, cosmetics_enabled: true, theme: 'oled', tray_icon: true,
  last_instance_id: 'recent-world', default_java_args: ['-XX:+UseG1GC'],
  ...Object.fromEntries(ONBOARDING_PRIVACY_KEYS.map(key => [key, true])),
}

test('setup preserves fresh launcher settings instead of replacing them with an old draft', () => {
  const draft = { ...current, theme: 'dark', tray_icon: false, last_instance_id: 'old-world', cosmetics_enabled: false }
  const result = onboardingSettings(current, draft, 8192, 512, 16384)
  assert.equal(result.default_memory_mb, 8192)
  assert.equal(result.cosmetics_enabled, false)
  assert.equal(result.theme, 'oled')
  assert.equal(result.tray_icon, true)
  assert.equal(result.last_instance_id, 'recent-world')
  assert.deepEqual(result.default_java_args, ['-XX:+UseG1GC'])
})

test('every privacy opt-out is kept and the source settings are not mutated', () => {
  const draft = { ...current, ...Object.fromEntries(ONBOARDING_PRIVACY_KEYS.map(key => [key, false])) }
  const before = structuredClone(current)
  const result = onboardingSettings(current, draft, 4096, 512, 16384)
  for (const key of ONBOARDING_PRIVACY_KEYS) assert.equal(result[key], false)
  assert.deepEqual(current, before)
  for (const key of ONBOARDING_PRIVACY_KEYS) assert.equal(draft[key], false)
})

test('an older settings draft keeps the new decoration default on', () => {
  const draft = { ...current }
  delete draft.cosmetics_enabled
  assert.equal(onboardingSettings(current, draft, 4096, 512, 16384).cosmetics_enabled, true)
})

test('memory stays within the actual computer bounds, including an invalid input', () => {
  for (const [input, expected] of [[1,512],[32768,8192],[NaN,4096],[4096.4,4096]]) {
    assert.equal(onboardingSettings(current, current, input, 512, 8192).default_memory_mb, expected)
  }
})
