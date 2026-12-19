import type { Group, Object3D, Texture } from 'three'
import { loadParticlePreview, wearParticlePreview } from './particlePreview'
import { cosmeticShift, type CosmeticLook } from './cosmeticLook'
import { bakeTints, channelMap } from './bedrock'
import { holdPlayerVisibility } from './playerVisibility'

export const COSMETICS_VERSION = '0.7.2'

export const COSMETICS = [
  { id: 'crystal_crown', slot: 'head' },
  { id: 'moth_wings', slot: 'back' },
  { id: 'fox_tail', slot: 'tail' },
  { id: 'wisp', slot: 'companion' },
  { id: 'stardust_aura', slot: 'particles' },
  { id: 'stardust_trail', slot: 'particles' },
] as const

export type CosmeticId = typeof COSMETICS[number]['id']
// Bundled onboarding samples; these do not add items to the player's wardrobe.
export const ONBOARDING_COSMETICS = ['ender_dragon_wings', 'enchanted_arm', 'fire_cloak_overlay'] as const
export type PreviewCosmeticId = string
/** Every place the website has, in the order the wardrobe lists them. */
export const COSMETIC_SLOTS = ['particles', 'aura', 'head', 'hat', 'ears', 'face', 'headpet', 'back', 'cloak', 'cape', 'arms', 'shoes', 'tail', 'companion', 'pet'] as const
export type CosmeticSlot = typeof COSMETIC_SLOTS[number]

/** A published decoration as the website's catalog lists it. */
export interface WardrobeItem {
  id: string
  title: string
  slot: CosmeticSlot
  slug?: string
  /** Catalog price in euro cents, VAT included. The server prices checkout. */
  priceMinor?: number
  builtinId?: string
  assetUrl?: string
  cape?: { custom?: boolean, presets?: { id: string, label: string }[] }
  /** Color channels of an uploaded model. */
  channels?: { label: string, default: string }[]
  allowOutline?: boolean
  /** The side an uploaded companion or arm decoration was made for. */
  side?: 'left' | 'right'
  variants?: { id: string, label: string, hide?: string[] }[]
}

const catalog = new Map<string, WardrobeItem>()
/** What the wardrobe last read, so the preview knows where each decoration goes and what it is drawn from. */
export function registerCosmetics(items: WardrobeItem[]) {
  for (const item of items) catalog.set(item.id, item)
}
export const cosmeticSlot = (id: string): CosmeticSlot | undefined => catalog.get(id)?.slot ?? COSMETICS.find(c => c.id === id)?.slot

interface Bundle { slot: string, files: Record<string, unknown> }
const bundles = new Map<string, Promise<Bundle>>()
/** The sha512 of a published decoration's bundle, read from its asset URL. */
export const bundleHash = (assetUrl?: string) => /\/files\/([a-f0-9]{128})\/bundle\.spectra-cosmetic$/.exec(assetUrl ?? '')?.[1]
/** A published decoration's files, checked against its hash by the launcher and kept for offline use. */
function bundleOf(id: string): Promise<Bundle> | null {
  const hash = bundleHash(catalog.get(id)?.assetUrl)
  if (!hash) return null
  let loading = bundles.get(hash)
  if (!loading) {
    loading = import('@tauri-apps/api/core').then(({ invoke }) => invoke<Bundle>('cosmetic_bundle', { hash }))
    bundles.set(hash, loading)
    loading.catch(() => bundles.delete(hash))
  }
  return loading
}

const pngUrl = (value: unknown) => typeof value === 'string' && value ? `data:image/png;base64,${value}` : null

/** The picture a cape decoration shows for the chosen design, or its first. */
export async function capeTexture(id: string, design?: string): Promise<string | null> {
  if (cosmeticSlot(id) !== 'cloak') return null
  const bundle = await bundleOf(id)
  if (!bundle) return null
  const presets = (bundle.files['cape.json'] as { presets?: { id: string, texture: string }[] } | undefined)?.presets ?? []
  return pngUrl((presets.find(p => p.id === design) ?? presets[0])?.texture ?? bundle.files['texture.png'])
}

/** The skin of a skinview3d player: a part per limb, y up. */
export type SkinParts = Object3D & Record<'head' | 'body' | 'rightArm' | 'leftArm' | 'rightLeg' | 'leftLeg', Object3D>

export interface WornCosmetic {
  /** Moves it to where it is `seconds` into its idle animation. */
  update: (seconds: number) => void
  remove: () => void
}

/** Pixels each cube grows by to make its outline, as in the game. */
const OUTLINE_WIDTH = 0.2

interface Files { geometry: unknown, channels: string[] | null, idle: BedrockAnimation | null, texture: Texture | null, emissive: Texture | null, particles: Awaited<ReturnType<typeof loadParticlePreview>> | null }
const files = new Map<string, Promise<Files>>()

function load(id: PreviewCosmeticId, classic = false): Promise<Files> {
  const key = `${id}:${classic ? 'classic' : 'slim'}`
  const known = files.get(key)
  if (known) return known
  const loading = (async () => {
    const three = await import('three')
    // The bundled six and the onboarding samples ship with the launcher; the rest come published.
    const bundle = COSMETICS.some(c => c.id === id) || ONBOARDING_COSMETICS.some(sample => sample === id) ? null : await bundleOf(id)
    const json = async (name: string) => {
      if (bundle) return bundle.files[name] ?? null
      const res = await fetch(`/cosmetics/${id}/${name}`)
      return res.ok ? await res.json() : null
    }
    const picture = async (name: string) => {
      const url = bundle ? pngUrl(bundle.files[name]) : `/cosmetics/${id}/${name}`
      if (!url) throw new Error(`Missing ${name}`)
      const texture = await new three.TextureLoader().loadAsync(url)
      texture.magFilter = texture.minFilter = three.NearestFilter
      texture.generateMipmaps = false
      texture.flipY = false
      return texture
    }
    const particleOnly = bundle ? !bundle.files['geometry.json'] : cosmeticSlot(id) === 'particles'
    const effect = bundle?.files['particle.json']
    const [geometry, animations, particles, channels] = await Promise.all([
      particleOnly ? null : json(classic && !bundle ? 'classic.geometry.json' : 'geometry.json'),
      particleOnly ? null : json('animations.json'),
      bundle
        ? (effect ? { id: `${id}:${catalog.get(id)?.assetUrl}`, file: effect, picture: pngUrl(bundle.files['particle.png']) ?? undefined } : null)
        : ONBOARDING_COSMETICS.some(sample => sample === id) ? null : loadParticlePreview(id),
      particleOnly ? null : json('channels.json').catch(() => null),
    ])
    return {
      geometry,
      // Defaults of the color_<n> channels; the bundled six have none.
      channels: Array.isArray(channels) ? channels.map((channel: { default?: string }) => channel.default ?? '#ffffff') : null,
      idle: animations ? parseAnimation(animations, 'idle') : null,
      texture: geometry ? await picture('texture.png') : null,
      emissive: geometry ? await picture('emissive.png').catch(() => null) : null,
      particles: particles as Files['particles'],
    }
  })()
  files.set(key, loading)
  // Tried again the next time it is put on.
  loading.catch(() => files.delete(key))
  return loading
}

type Shift = ReturnType<typeof cosmeticShift>

function pixels(image: unknown) {
  const source = image as (CanvasImageSource & { width: number, height: number }) | undefined
  if (!source?.width || typeof document === 'undefined') return null
  const canvas = document.createElement('canvas')
  canvas.width = source.width
  canvas.height = source.height
  const context = canvas.getContext('2d', { willReadFrequently: true })
  if (!context) return null
  context.drawImage(source, 0, 0)
  return { canvas, context, data: context.getImageData(0, 0, canvas.width, canvas.height) }
}

/**
 * Copies of the textures with the base and glow layers moved (the emissive mask decides
 * which is which) and every color_<n> channel's texels multiplied by its color.
 */
async function recolor(texture: Texture | null, emissive: Texture | null, base: Shift, glow: Shift, tints: { bones: BedrockBone[], colors: string[] } | null) {
  if (!texture || (!base && !glow && !tints)) return null
  const color = pixels(texture.image)
  if (!color) return null
  const three = await import('three')
  const light = emissive ? pixels(emissive.image) : null
  const mask = light && light.canvas.width === color.canvas.width && light.canvas.height === color.canvas.height ? light.data.data : null
  const apply = (data: Uint8ClampedArray, pick: (index: number) => Shift) => {
    for (let i = 0; i < data.length; i += 4) {
      const move = pick(i)
      if (!move || data[i + 3] === 0) continue
      const [r, g, b] = move([data[i]! / 255, data[i + 1]! / 255, data[i + 2]! / 255])
      data[i] = Math.round(r * 255)
      data[i + 1] = Math.round(g * 255)
      data[i + 2] = Math.round(b * 255)
    }
  }
  apply(color.data.data, i => mask && mask[i + 3]! >= 128 ? glow : base)
  if (tints) bakeTints(color.data.data, channelMap(tints.bones, color.canvas.width, color.canvas.height).map, tints.colors)
  color.context.putImageData(color.data, 0, 0)
  if (light && glow) apply(light.data.data, () => glow)
  if (light && tints) bakeTints(light.data.data, channelMap(tints.bones, light.canvas.width, light.canvas.height).map, tints.colors)
  if (light && (glow || tints)) light.context.putImageData(light.data, 0, 0)
  const wrap = (canvas: HTMLCanvasElement) => {
    const result = new three.CanvasTexture(canvas)
    result.magFilter = result.minFilter = three.NearestFilter
    result.generateMipmaps = false
    result.flipY = false
    return result
  }
  return { texture: wrap(color.canvas), emissive: light && (glow || tints) ? wrap(light.canvas) : null }
}

/** Puts a cosmetic on a skinview3d player, hung on the parts the game hangs it on, in the look the website wardrobe chose. */
export async function wearCosmetic(id: PreviewCosmeticId, skin: SkinParts, look?: CosmeticLook, cape?: Object3D): Promise<WornCosmetic> {
  const three = await import('three')
  const classic = id === 'enchanted_arm' && (skin as SkinParts & { modelType?: string }).modelType !== 'slim'
  const { geometry, channels, idle, texture, emissive, particles } = await load(id, classic)
  const bones = geometry ? parseGeometry(geometry) : []
  const hulls = geometry && look?.outline ? parseGeometry(geometry, OUTLINE_WIDTH) : []
  const effect = particles ? await wearParticlePreview(particles, skin, cosmeticShift(look, 'particles')) : null
  const tints = channels?.length ? { bones, colors: channels.map((fallback, i) => look?.tints?.[i] ?? fallback) } : null
  const painted = await recolor(texture, emissive, cosmeticShift(look, 'base'), cosmeticShift(look, 'glow'), tints)
  const hidden = new Set(look?.hide ?? [])

  const translucent = (geometry as any)?.['minecraft:geometry']?.[0]?.description?.spectra_translucent === true
  const solid = new three.MeshStandardMaterial({ map: painted?.texture ?? texture, side: three.DoubleSide, alphaTest: translucent ? .001 : .1, transparent: translucent, depthWrite: !translucent })
  const ink = new three.MeshBasicMaterial({ color: look?.outline ?? 0x080a0c, side: three.BackSide })
  const glow = emissive && look?.glow !== false && new three.MeshBasicMaterial({
    map: painted?.emissive ?? emissive, side: three.DoubleSide, transparent: true, depthWrite: false, blending: three.AdditiveBlending,
  })
  const geometries: { dispose: () => void }[] = []
  const roots: Group[] = []
  const groups = new Map<string, { outer: Group, inner: Group, bone: BedrockBone }>()
  const mesh = (source: BedrockBone) => {
    const buffer = new three.BufferGeometry()
    buffer.setAttribute('position', new three.Float32BufferAttribute(source.positions, 3))
    buffer.setAttribute('uv', new three.Float32BufferAttribute(source.uvs, 2))
    buffer.setAttribute('normal', new three.Float32BufferAttribute(source.normals, 3))
    const faces = source.positions.length / 12
    buffer.setIndex(Array.from({ length: faces }, (_, i) => [0, 1, 2, 0, 2, 3].map(k => i * 4 + k)).flat())
    geometries.push(buffer)
    return buffer
  }

  bones.forEach((bone, index) => {
    const pivot: BedrockBone['pivot'] = bone.name === 'cape' && cape ? [0, 0, 2] : bone.part ? PART_PIVOT[bone.part] : bone.pivot
    const outer = new three.Group()
    const inner = new three.Group()
    outer.rotation.order = 'ZYX'
    inner.position.set(-pivot[0], -pivot[1], -pivot[2])
    outer.add(inner)
    // Whole cubes grown on every side, drawn from the inside, so the outline's edges meet at the corners.
    if (hulls[index]?.positions.length) inner.add(new three.Mesh(mesh(hulls[index]!), ink))
    if (bone.positions.length) {
      const buffer = mesh(bone)
      inner.add(new three.Mesh(buffer, solid))
      if (glow) inner.add(new three.Mesh(buffer, glow))
    }
    groups.set(bone.name, { outer, inner, bone })
  })

  for (const { outer, bone } of groups.values()) {
    const parent = bone.parent ? groups.get(bone.parent) : undefined
    // A bone that follows a body part does so whatever it is nested in.
    if (parent && !bone.part) {
      parent.inner.add(outer)
      continue
    }
    const root = new three.Group()
    // The game's model space has y down and the front at -z.
    root.rotation.x = Math.PI
    if (bone.name === 'cape' && cape) root.rotation.y = Math.PI
    // skinview3d turns the body around its middle, the game around the neck.
    if (bone.part === 'body') root.position.y = 6
    root.position.y += look?.height ?? 0
    root.add(outer)
    roots.push(root)
    const part = bone.name === 'cape' && cape ? cape : bone.part && bone.part !== 'root' ? skin[bone.part] : skin
    part.add(root)
  }

  function update(seconds: number) {
    effect?.update(seconds)
    for (const { outer, bone } of groups.values()) {
      const attached = bone.part || (bone.name === 'cape' && cape)
      const at = attached ? [0, 0, 0] : bone.pivot
      const rest = attached ? [0, 0, 0] : bone.rotation
      const p = idle && poseBone(idle, bone.name, seconds)
      // The other shoulder: free-hanging bones are reflected across the player's middle, as the game does.
      const flip = look?.mirror && !bone.parent && !bone.part ? -1 : 1
      outer.position.set(flip * (at[0]! + (p?.position[0] ?? 0)), at[1]! - (p?.position[1] ?? 0), at[2]! + (p?.position[2] ?? 0))
      outer.rotation.set(rest[0]! + (p?.rotation[0] ?? 0), flip * (rest[1]! + (p?.rotation[1] ?? 0)), flip * (rest[2]! + (p?.rotation[2] ?? 0)))
      const scale = p?.scale ?? [1, 1, 1]
      outer.visible = !hidden.has(bone.name) && scale.some(s => s !== 0)
      outer.scale.set(scale[0]!, scale[1]!, scale[2]!)
    }
  }
  update(0)

  const visibility = holdPlayerVisibility(skin, geometry)
  return {
    update(seconds) { visibility.update(); update(seconds) },
    remove() {
      visibility.remove()
      effect?.remove()
      for (const root of roots) root.removeFromParent()
      for (const geometry of geometries) geometry.dispose()
      solid.dispose()
      ink.dispose()
      if (glow) glow.dispose()
      painted?.texture.dispose()
      painted?.emissive?.dispose()
    },
  }
}
