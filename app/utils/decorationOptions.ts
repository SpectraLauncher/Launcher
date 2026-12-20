/**
 * The options a decoration offers in the website wardrobe, and how they look.
 * Mirrors Spectra-Web's shared/utils/decoration-options.ts: the website checks
 * every save again, so this only has to agree with it, not guard it.
 */
import type { CosmeticLook } from './cosmeticLook'
import type { WardrobeItem } from './cosmeticModel'

type Layer = 'base' | 'glow' | 'outline' | 'particles' | 'tint'
export type DecorationSide = 'right' | 'left'
interface Channel { id: string, label: string, layer: Layer, default: string }
interface Variant { id: string, label: string, hide?: string[], glow?: false }

export interface DecorationCapabilities {
  height?: boolean
  colors: Channel[]
  variants: Variant[]
  outline: boolean
  sides: DecorationSide[]
}

export interface DecorationSettings {
  cape?: string
  height?: number
  colors?: Record<string, string>
  variant?: string
  outline?: boolean
  side?: DecorationSide
}

export const DECORATION_HEIGHT = { min: -4, max: 4, step: 0.25 } as const
const CAPE_UPLOAD = /^upload:[a-f0-9]{128}$/

const OUTLINE: Channel = { id: 'outline', label: 'Outline', layer: 'outline', default: '#080a0c' }
const STARS: Channel = { id: 'stars', label: 'Stars', layer: 'particles', default: '#d24dff' }
const BUILTIN: Record<string, DecorationCapabilities> = {
  crystal_crown: {
    colors: [{ id: 'metal', label: 'Metal', layer: 'base', default: '#e8b446' }, { id: 'crystals', label: 'Crystals', layer: 'glow', default: '#5fe1f3' }, OUTLINE],
    variants: [{ id: 'crystals', label: 'With crystals' }, { id: 'band', label: 'Band only', hide: ['gem', 'ring'] }],
    outline: true, sides: [],
  },
  moth_wings: {
    colors: [{ id: 'wings', label: 'Wings', layer: 'base', default: '#8868a1' }, { id: 'pattern', label: 'Pattern', layer: 'glow', default: '#f4cd7d' }, OUTLINE],
    variants: [{ id: 'glowing', label: 'Glowing pattern' }, { id: 'matte', label: 'Matte', glow: false }],
    outline: true, sides: [],
  },
  fox_tail: { colors: [{ id: 'fur', label: 'Fur', layer: 'base', default: '#d27430' }, OUTLINE], variants: [], outline: true, sides: [] },
  wisp: { colors: [{ id: 'glow', label: 'Color', layer: 'tint', default: '#89dfe6' }], variants: [], outline: false, sides: ['left', 'right'] },
  stardust_aura: { colors: [STARS], variants: [], outline: false, sides: [] },
  stardust_trail: { colors: [STARS], variants: [], outline: false, sides: [] },
}
const FIXED: DecorationCapabilities = { colors: [], variants: [], outline: false, sides: [] }
const SIDED_SLOTS = ['companion', 'arms']

export function decorationCapabilities(item: WardrobeItem): DecorationCapabilities {
  if (item.slot === 'cloak') return FIXED
  const builtin = BUILTIN[item.builtinId || item.id]
  if (builtin && item.channels?.length) {
    const outline = item.allowOutline ?? builtin.outline
    const sides: DecorationSide[] = item.side && SIDED_SLOTS.includes(item.slot) ? [item.side, item.side === 'left' ? 'right' : 'left'] : builtin.sides
    const colors = item.channels.map((channel, index): Channel => ({ id: (item.builtinId || item.id) === 'wisp' && index === 0 ? 'glow' : `color_${index}`, label: channel.label, layer: 'tint', default: channel.default }))
    return { ...builtin, height: item.slot !== 'particles', variants: item.variants ?? [], sides, outline, colors: [...colors, ...(outline ? [OUTLINE] : [])] }
  }
  if ((item.builtinId || item.id) === 'wisp' && !item.channels?.length) return { ...builtin!, height: true, colors: [{ ...builtin!.colors[0]!, layer: 'glow' }] }
  if (builtin) return { ...builtin, height: item.slot !== 'particles' }
  if (item.slot === 'particles') return FIXED
  const outline = item.allowOutline !== false
  const sides: DecorationSide[] = item.side && SIDED_SLOTS.includes(item.slot) ? [item.side, item.side === 'left' ? 'right' : 'left'] : []
  const tints = (item.channels ?? []).map((channel, index): Channel => ({ id: `color_${index}`, label: channel.label, layer: 'tint', default: channel.default }))
  return { variants: item.variants ?? [], height: true, outline, sides, colors: [...tints, ...(outline ? [OUTLINE] : [])] }
}

const capePresets = (item: WardrobeItem) => item.slot === 'cloak' ? item.cape?.presets ?? [] : []

export function isConfigurable(item: WardrobeItem) {
  if (item.slot === 'cloak') return capePresets(item).length > 1
  const caps = decorationCapabilities(item)
  return caps.colors.length > 0 || caps.variants.length > 1 || caps.outline || caps.sides.length > 1 || caps.height === true
}

/** Keeps only options this decoration offers that differ from its defaults. */
export function cleanSettings(item: WardrobeItem, raw: DecorationSettings | undefined): DecorationSettings {
  if (!raw) return {}
  const caps = decorationCapabilities(item)
  const out: DecorationSettings = {}
  const presets = capePresets(item)
  if (raw.cape && (presets.slice(1).some(p => p.id === raw.cape) || (item.cape?.custom && CAPE_UPLOAD.test(raw.cape)))) out.cape = raw.cape
  const height = raw.height
  if (caps.height && typeof height === 'number' && height !== 0 && height >= DECORATION_HEIGHT.min && height <= DECORATION_HEIGHT.max && Number.isInteger(height / DECORATION_HEIGHT.step)) out.height = height
  for (const [id, value] of Object.entries(raw.colors ?? {})) {
    const channel = caps.colors.find(c => c.id === id)
    const color = value.toLowerCase()
    if (channel && /^#[0-9a-f]{6}$/.test(color) && color !== channel.default) (out.colors ??= {})[id] = color
  }
  if (caps.variants.findIndex(v => v.id === raw.variant) > 0) out.variant = raw.variant
  if (raw.outline && caps.outline) out.outline = true
  if (caps.sides.indexOf(raw.side as DecorationSide) > 0) out.side = raw.side
  return out
}

export function resolveSettings(item: WardrobeItem, raw: DecorationSettings | undefined) {
  const caps = decorationCapabilities(item)
  const saved = cleanSettings(item, raw)
  return {
    caps,
    colors: Object.fromEntries(caps.colors.map(c => [c.id, saved.colors?.[c.id] ?? c.default])) as Record<string, string>,
    variant: caps.variants.find(v => v.id === saved.variant) ?? caps.variants[0],
    outline: saved.outline === true,
    side: saved.side ?? caps.sides[0],
    height: saved.height ?? 0,
    cape: saved.cape ?? capePresets(item)[0]?.id,
  }
}

/** How the preview draws these options, as the website's looks would. */
export function settingsLook(item: WardrobeItem, raw: DecorationSettings | undefined): CosmeticLook {
  const saved = cleanSettings(item, raw)
  const r = resolveSettings(item, saved)
  const look: CosmeticLook = {}
  const colors = r.caps.colors
    .filter(c => c.layer !== 'outline' && c.layer !== 'tint' && r.colors[c.id] !== c.default)
    .map(c => ({ layer: c.layer as 'base' | 'glow' | 'particles', from: c.default, to: r.colors[c.id]! }))
  if (colors.length) look.colors = colors
  const tints = r.caps.colors.filter(c => c.layer === 'tint')
  if (tints.some(c => r.colors[c.id] !== c.default)) look.tints = tints.map(c => r.colors[c.id]!)
  if (r.variant?.hide?.length) look.hide = [...r.variant.hide]
  if (r.variant?.glow === false) look.glow = false
  if (r.outline) look.outline = r.colors.outline ?? OUTLINE.default
  if (saved.side) look.mirror = true
  if (saved.height) look.height = saved.height
  if (saved.cape) look.cape = saved.cape
  return look
}
