<template>
  <div ref="box" class="onboarding-character landscape" :class="{ ready: loaded }" :aria-busy="loading">
    <img src="/onboarding/woodland.webp" alt="" class="character-landscape" width="1200" height="675" />
    <canvas ref="canvas" role="img" tabindex="0" :aria-label="t('skins.previewOf', { name: account?.username || 'Steve' })" :aria-description="t('onboarding.rotateHint')" @keydown.left.prevent="turn(-1)" @keydown.right.prevent="turn(1)" />
    <div v-if="loading || problem" class="character-status" role="status">
      <UIcon :name="loading ? 'i-lucide-loader-circle' : 'i-lucide-image-off'" :class="{ 'animate-spin': loading && !reducedMotion }" aria-hidden="true" />
      <p>{{ t(loading ? 'onboarding.characterLoading' : 'onboarding.characterUnavailable') }}</p>
      <UButton v-if="problem" size="xs" color="neutral" variant="soft" :label="t('onboarding.retry')" @click="start" />
    </div>
    <p v-if="fallback && loaded && account" class="character-fallback">{{ t('onboarding.defaultCharacter') }}</p>
    <p v-if="decorationProblem && !loading && !problem" class="character-fallback" role="status">{{ t('onboarding.decorationUnavailable') }}</p>
    <div v-if="loaded" class="character-replay">
      <UButton v-if="greeting && !reducedMotion" color="neutral" variant="soft" size="xs" icon="i-lucide-hand" :disabled="waving || motionPaused" :label="t('onboarding.waveAgain')" @click="wave" />
      <UButton v-if="!reducedMotion" color="neutral" variant="soft" size="xs" :icon="motionPaused ? 'i-lucide-play' : 'i-lucide-pause'" :aria-label="t(motionPaused ? 'onboarding.playPreview' : 'onboarding.pausePreview')" @click="() => { motionPaused = !motionPaused }" />
    </div>
    <p v-if="loaded" class="character-rotate-hint">{{ t('onboarding.dragCharacter') }}</p>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { SkinViewer } from 'skinview3d'
import type { Group } from 'three'
import type { Account, PlayerSkin } from '~/types/launcher'
import { wearCosmetic, ONBOARDING_COSMETICS, type SkinParts, type WornCosmetic } from '~/utils/cosmeticModel'
import { onboardingPose } from '~/utils/onboardingMotion'

const props = withDefaults(defineProps<{
  account?: Account | null
  outfit?: boolean
  playing?: boolean
  greeting?: boolean
  reducedMotion?: boolean
}>(), { account: null, outfit: false, playing: true, greeting: false, reducedMotion: false })
const { t } = useI18n()
const box = ref<HTMLElement>()
const canvas = ref<HTMLCanvasElement>()
const loading = ref(true)
const loaded = ref(false)
const problem = ref(false)
const fallback = ref(false)
const decorationProblem = ref(false)
const motionPaused = ref(false)
const waving = ref(false)
let viewer: SkinViewer | null = null
let worn: WornCosmetic[] = []
let observer: ResizeObserver | null = null
let disposed = false
let generation = 0
let dressing = 0
let frame = 0
let elapsed = 0
let lastFrame = 0
let visible = !document.hidden
let ground: Group | null = null
let waveAt: number | null = null

function turn(direction: number) {
  if (!viewer) return
  const { camera, controls } = viewer
  const angle = direction * Math.PI / 12
  const x = camera.position.x - controls.target.x, z = camera.position.z - controls.target.z
  camera.position.x = controls.target.x + x * Math.cos(angle) + z * Math.sin(angle)
  camera.position.z = controls.target.z + z * Math.cos(angle) - x * Math.sin(angle)
  controls.update()
  render()
}

function wave() {
  if (!viewer || props.reducedMotion || waving.value || motionPaused.value) return
  waveAt = elapsed
  waving.value = true
}

function pose() {
  if (!viewer) return
  const at = onboardingPose(props.reducedMotion ? 0 : elapsed, props.reducedMotion ? null : waveAt)
  const skin = viewer.playerObject.skin
  skin.head.rotation.set(...at.head)
  skin.body.rotation.set(...at.body)
  skin.rightArm.rotation.set(...at.rightArm)
  skin.leftArm.rotation.set(...at.leftArm)
  skin.head.position.set(at.shift, at.breath, 0)
  skin.body.position.set(at.shift, -6 + at.breath, 0)
  skin.rightArm.position.y = skin.leftArm.position.y = -2 + at.breath
  // Idle moves the torso and shoulders, never the character's feet or world position.
  viewer.playerObject.cape.rotation.x = Math.PI * 0.06 + Math.sin(elapsed * Math.PI / 2) * 0.015
  waving.value = at.waving
}

// One clock for the player and its decoration. Pausing never advances either.
function render() { if (viewer && visible) viewer.render() }
function syncMotion() {
  cancelAnimationFrame(frame)
  lastFrame = 0
  if (!viewer || !loaded.value || !visible) return
  if (!props.playing || props.reducedMotion || motionPaused.value) {
    if (props.reducedMotion) pose()
    render()
    return
  }
  const tick = (now: number) => {
    if (!viewer || disposed) return
    const delta = lastFrame ? Math.min((now - lastFrame) / 1000, 0.05) : 0
    lastFrame = now
    elapsed += delta
    pose()
    for (const item of worn) item.update(elapsed)
    render()
    frame = requestAnimationFrame(tick)
  }
  frame = requestAnimationFrame(tick)
}

async function dress() {
  const request = ++dressing
  for (const item of worn) item.remove()
  worn = []
  decorationProblem.value = false
  const scene = viewer
  if (!scene || !loaded.value) return
  scene.resetCape()
  render()
  if (!props.outfit) return
  const items: WornCosmetic[] = []
  try {
    // Load the cape before its overlay; late results are discarded after any toggle.
    const capeImage = new Image()
    capeImage.src = '/onboarding/spectra-cape.png'
    await capeImage.decode()
    if (disposed || request !== dressing || scene !== viewer) return
    await scene.loadCape(capeImage, { backEquipment: 'cape' })
    if (disposed || request !== dressing || scene !== viewer) { if (!props.outfit) scene.resetCape(); return }
    for (const id of ONBOARDING_COSMETICS) {
      items.push(await wearCosmetic(id, scene.playerObject.skin as unknown as SkinParts, undefined, scene.playerObject.cape))
      if (disposed || request !== dressing || scene !== viewer) { items.forEach(item => item.remove()); return }
    }
    worn = items
    items.forEach(item => item.update(props.reducedMotion ? 0 : elapsed))
    render()
  } catch {
    items.forEach(item => item.remove())
    if (!disposed && request === dressing) { scene.resetCape(); decorationProblem.value = true; render() }
  }
}

async function skin(): Promise<PlayerSkin> {
  fallback.value = false
  if (props.account?.kind === 'microsoft') {
    try { return await invoke<PlayerSkin>('get_player_skin', { uuid: props.account.uuid }) }
    catch { fallback.value = true }
  }
  const defaults = await invoke<{ name: string, model: string, path: string | null, url: string | null }[]>('list_default_skins')
  const first = defaults[0]
  if (!first) throw new Error('No default skin')
  const data = first.path
    ? await invoke<string>('read_image_data_url', { path: first.path })
    : await invoke<string>('fetch_skin_data_url', { url: first.url })
  fallback.value = !!props.account
  return { skin: data, slim: first.model === 'slim' }
}

function release() {
  ++dressing
  cancelAnimationFrame(frame)
  observer?.disconnect()
  observer = null
  for (const item of worn) item.remove()
  worn = []
  ground?.traverse(object => {
    const mesh = object as import('three').Mesh
    mesh.geometry?.dispose()
    if (Array.isArray(mesh.material)) mesh.material.forEach(material => material.dispose())
    else mesh.material?.dispose()
  })
  ground?.removeFromParent()
  ground = null
  viewer?.controls.removeEventListener('change', render)
  viewer?.dispose()
  viewer = null
}

async function start() {
  const request = ++generation
  release()
  loading.value = true
  loaded.value = false
  problem.value = false
  elapsed = 0
  try {
    const [lib, three, texture] = await Promise.all([import('skinview3d'), import('three'), skin()])
    if (disposed || request !== generation || !canvas.value || !box.value) return
    const scene = new lib.SkinViewer({ canvas: canvas.value, width: box.value.clientWidth, height: box.value.clientHeight, renderPaused: true })
    viewer = scene
    scene.controls.enableRotate = true
    scene.controls.enablePan = false
    scene.controls.enableZoom = false
    scene.controls.enableDamping = false
    scene.controls.addEventListener('change', render)
    scene.nameTag = null
    await scene.loadSkin(texture.skin, { model: texture.slim ? 'slim' : 'default' })
    if (disposed || request !== generation) return
    scene.camera.position.set(0, 5, 60)
    scene.zoom = 0.72
    scene.controls.target.set(0, -1, 0)
    scene.controls.update()
    scene.playerObject.rotation.y = props.greeting ? -0.3 : Math.PI - 0.25
    // Keep the same pose controller for idle and greeting; never reset joints between clips.
    scene.animation = null
    waveAt = props.greeting && !props.reducedMotion ? 0.7 : null
    loaded.value = true
    {
      // Real geometry under the player's feet, with Minecraft-like grass and earth faces.
      ground = new three.Group()
      const soil = new three.Mesh(new three.BoxGeometry(23, 3, 18), [0x554237, 0x49382f, 0x655042, 0x352c27, 0x5b4638, 0x44352e].map(color => new three.MeshLambertMaterial({ color })))
      soil.position.y = -18.2
      ground.add(soil)
      const turf = new three.Mesh(new three.BoxGeometry(23.4, 0.7, 18.4), new three.MeshLambertMaterial({ color: 0x6a8b47 }))
      turf.position.y = -16.35
      ground.add(turf)
      const shadow = new three.Mesh(new three.CircleGeometry(5.5, 32), new three.MeshBasicMaterial({ color: 0x182514, transparent: true, opacity: 0.24, depthWrite: false }))
      shadow.rotation.x = -Math.PI / 2
      shadow.scale.y = 0.65
      shadow.position.y = -15.98
      ground.add(shadow)
      scene.scene.add(ground)
    }
    observer = new ResizeObserver(() => {
      if (viewer !== scene || !box.value) return
      scene.setSize(box.value.clientWidth, box.value.clientHeight)
      render()
    })
    observer.observe(box.value)
    await dress()
    pose()
    syncMotion()
  } catch {
    if (disposed || request !== generation) return
    release()
    loaded.value = false
    problem.value = true
  } finally { if (!disposed && request === generation) loading.value = false }
}

function visibility() { visible = !document.hidden; syncMotion() }
onMounted(() => { document.addEventListener('visibilitychange', visibility); void start() })
onBeforeUnmount(() => { disposed = true; ++generation; release(); document.removeEventListener('visibilitychange', visibility) })
watch(() => props.outfit, dress)
watch(() => [props.playing, props.reducedMotion, motionPaused.value], syncMotion)
</script>

<style scoped>
.onboarding-character { position: relative; width: 100%; height: clamp(200px, 30dvh, 280px); overflow: hidden; }
.onboarding-character.landscape { height: 100%; min-height: 300px; border: 1px solid var(--ui-border); border-radius: 12px; background: var(--ui-bg-muted); }
.character-landscape { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: 53% center; opacity: .25; }
.onboarding-character canvas { position: relative; display: block; width: 100%; height: 100%; cursor: grab; touch-action: none; opacity: 0; transform: translateY(10px); transition: opacity 250ms cubic-bezier(0.23, 1, 0.32, 1), transform 250ms cubic-bezier(0.23, 1, 0.32, 1); }
.onboarding-character canvas:active { cursor: grabbing; }
.onboarding-character canvas:focus-visible { outline: 2px solid var(--ui-primary); outline-offset: -3px; }
.onboarding-character.ready canvas { opacity: 1; transform: translateY(0); }
.character-status { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: var(--ui-text-muted); font-size: 13px; }
.character-status > .iconify { width: 24px; height: 24px; }
.character-fallback { position: absolute; bottom: 0; inset-inline: 8px; text-align: center; color: var(--ui-text-muted); font-size: 11px; }
.landscape .character-fallback { bottom: 44px; padding: 4px; background: var(--ui-bg-muted); }
.character-replay { position: absolute; bottom: 32px; left: 50%; transform: translateX(-50%); display: flex; gap: 6px; white-space: nowrap; }
.character-rotate-hint { position: absolute; bottom: 10px; inset-inline: 8px; text-align: center; font-size: 11px; color: var(--ui-text); }
@media (prefers-reduced-motion: reduce) { .onboarding-character canvas { transform: none; transition: opacity 150ms ease; } }
</style>
