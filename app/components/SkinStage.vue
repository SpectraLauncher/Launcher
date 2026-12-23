<template>
  <div class="relative min-h-0 flex-1 overflow-hidden rounded-xl border border-default bg-muted">
    <div ref="box" class="absolute inset-0">
      <canvas ref="canvas" class="size-full cursor-grab active:cursor-grabbing" role="img" :aria-label="$t('skins.previewOf', { name })" />
    </div>

    <div class="absolute inset-x-3 bottom-3 flex items-center justify-between gap-2">
      <div role="radiogroup" :aria-label="$t('skins.pose')" class="flex rounded-lg bg-default p-0.5 ring ring-default ring-inset">
        <button
          v-for="p in POSES"
          :key="p.key"
          type="button"
          role="radio"
          :aria-checked="pose === p.key"
          :aria-label="$t(`skins.poses.${p.key}`)"
          :title="$t(`skins.poses.${p.key}`)"
          class="flex size-7 items-center justify-center rounded-md transition-colors"
          :class="pose === p.key ? 'bg-accented text-highlighted' : 'text-muted hover:text-highlighted'"
          @click="pose = p.key"
        >
          <UIcon :name="p.icon" class="size-4" />
        </button>
      </div>
      <div class="flex rounded-lg bg-default p-0.5 ring ring-default ring-inset">
        <button v-if="cape" type="button" :class="TOOL" :aria-pressed="elytra" :aria-label="$t('skins.elytra')" :title="$t('skins.elytra')" @click="elytra = !elytra">
          <UIcon name="i-lucide-bird" class="size-4" :class="{ 'text-primary': elytra }" />
        </button>
        <button type="button" :class="TOOL" :aria-pressed="spinning" :aria-label="$t('skins.rotate')" :title="$t('skins.rotate')" @click="spinning = !spinning">
          <UIcon name="i-lucide-rotate-3d" class="size-4" :class="{ 'text-primary': spinning }" />
        </button>
        <button type="button" :class="TOOL" :aria-label="$t(back ? 'skins.viewFront' : 'skins.viewBack')" :title="$t(back ? 'skins.viewFront' : 'skins.viewBack')" @click="back = !back">
          <UIcon name="i-lucide-flip-horizontal-2" class="size-4" />
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import type { WornCosmetic } from '~/utils/cosmeticModel'

const props = defineProps<{
  skin: { skin: string, model: 'classic' | 'slim' } | null
  name: string
  cape: string | null
  worn: string[]
}>()

const TOOL = 'flex size-7 items-center justify-center rounded-md text-muted transition-colors hover:text-highlighted'
const POSES = [
  { key: 'stand', icon: 'i-lucide-person-standing' },
  { key: 'walk', icon: 'i-lucide-footprints' },
  { key: 'run', icon: 'i-lucide-zap' },
  { key: 'fly', icon: 'i-lucide-plane' },
  { key: 'wave', icon: 'i-lucide-hand' },
] as const

const box = ref<HTMLElement | null>(null)
const canvas = ref<HTMLCanvasElement | null>(null)
const pose = ref<typeof POSES[number]['key']>('stand')
const back = ref(false)
const elytra = ref(false)
// Turning on its own is movement nobody asked for.
const spinning = ref(!window.matchMedia('(prefers-reduced-motion: reduce)').matches)

/* eslint-disable @typescript-eslint/no-explicit-any */
let viewer: any = null
let lib: any = null
let three: any = null
const on = new Map<string, { item: WornCosmetic, look: string }>()
const { looks, refresh: refreshLooks } = useCosmeticLooks()
const { isSignedIn } = useSpectraAccount()

function showPose() {
  if (!viewer) return
  viewer.animation = {
    stand: () => new lib.IdleAnimation(),
    walk: () => new lib.WalkingAnimation(),
    run: () => new lib.RunningAnimation(),
    fly: () => new lib.FlyingAnimation(),
    wave: () => new lib.WaveAnimation(),
  }[pose.value]()
  viewer.animation.speed = pose.value === 'run' ? 0.6 : 0.8
}

/** Wings and companions need more room, and a crown is where the name would be. */
function frameIt() {
  if (!viewer) return
  viewer.zoom = props.worn.length ? 0.6 : 0.75
  const crowned = props.worn.some(id => cosmeticSlot(id) === 'head')
  viewer.nameTag = crowned ? null : props.name
  // Shown smaller than painted: without smoothing the letters lose some of their pixels.
  if (viewer.nameTag) viewer.nameTag.textMaterial.map.minFilter = three.LinearFilter
}

async function showSkin() {
  if (!viewer || !props.skin) return
  const { skin, model } = props.skin
  await viewer.loadSkin(skin, { model: model === 'slim' ? 'slim' : 'default' }).catch(() => {})
}

async function showCape() {
  if (!viewer) return
  // A cape decoration is worn over the Minecraft cape, in the design the website wardrobe chose.
  const cloak = props.worn.find(id => cosmeticSlot(id) === 'cloak')
  const design = cloak ? await capeTexture(cloak, looks.value[cloak]?.cape).catch(() => null) : null
  if (!viewer) return
  // Wings sit where the cape hangs.
  const hidden = props.worn.some(id => cosmeticSlot(id) === 'back')
  const cape = design ?? props.cape
  if (!cape || hidden) return viewer.resetCape()
  await viewer.loadCape(cape, { backEquipment: elytra.value ? 'elytra' : 'cape' }).catch(() => {})
}

async function dress() {
  if (!viewer) return
  // Taken off, or its look changed on the website since it was put on.
  for (const [id, worn] of on) {
    if (props.worn.includes(id) && worn.look === cosmeticLookKey(looks.value[id])) continue
    worn.item.remove()
    on.delete(id)
  }
  for (const id of props.worn) {
    if (on.has(id)) continue
    const look = looks.value[id]
    const item = await wearCosmetic(id, viewer.playerObject.skin, look).catch(() => null)
    // Taken off again, restyled, or the page closed, while its files were loading.
    if (!item) continue
    if (!viewer || !props.worn.includes(id) || on.has(id) || cosmeticLookKey(looks.value[id]) !== cosmeticLookKey(look)) item.remove()
    else on.set(id, { item, look: cosmeticLookKey(look) })
  }
}

let observer: ResizeObserver | null = null
let frame = 0
onMounted(async () => {
  // The name is painted once, so its font has to be there first.
  ;[lib, three] = await Promise.all([import('skinview3d'), import('three'), document.fonts.load('48px Minecraft').catch(() => [])])
  if (!canvas.value || !box.value) return
  viewer = new lib.SkinViewer({ canvas: canvas.value, width: box.value.clientWidth, height: box.value.clientHeight })
  frameIt()
  viewer.autoRotate = spinning.value
  viewer.autoRotateSpeed = 0.45
  viewer.controls.enablePan = false
  viewer.controls.enableZoom = false
  observer = new ResizeObserver(([entry]) => {
    const { width, height } = entry!.contentRect
    if (width && height) viewer?.setSize(width, height)
  })
  observer.observe(box.value)

  const started = performance.now()
  const move = () => {
    for (const worn of on.values()) worn.item.update((performance.now() - started) / 1000)
    frame = requestAnimationFrame(move)
  }
  frame = requestAnimationFrame(move)

  showPose()
  showSkin()
  showCape()
  dress()
  refreshLooks()
})
onBeforeUnmount(() => {
  cancelAnimationFrame(frame)
  observer?.disconnect()
  for (const worn of on.values()) worn.item.remove()
  on.clear()
  viewer?.dispose?.()
  viewer = null
})

watch(() => props.skin, showSkin)
watch(() => [props.name, props.worn], frameIt)
watch(() => [props.cape, elytra.value, props.worn, looks.value], showCape)
watch(() => props.worn, dress)
watch(looks, dress, { deep: true })
watch(isSignedIn, refreshLooks)
watch(pose, showPose)
watch(spinning, (now) => { if (viewer) viewer.autoRotate = now })
watch(back, (now) => {
  if (!viewer) return
  spinning.value = false
  viewer.resetCameraPose()
  viewer.adjustCameraDistance()
  viewer.controls.update()
  viewer.playerObject.rotation.y = now ? Math.PI : 0
})

defineExpose({ turn: (toBack: boolean) => { back.value = toBack } })
</script>
