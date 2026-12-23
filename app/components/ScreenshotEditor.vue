<template>
  <UModal :open="true" :title="shot.name" :dismissible="false" :ui="{ content: 'max-w-5xl w-[92vw]' }" @update:open="emit('close')">
    <template #body>
      <div class="mb-3 flex flex-wrap items-center gap-1.5">
        <UButton
          v-for="item in TOOLS" :key="item.key" :icon="item.icon" size="sm"
          :color="tool === item.key ? 'primary' : 'neutral'" variant="soft" :aria-pressed="tool === item.key"
          :label="$t(`shotEditor.${item.key}`)" @click="tool = item.key"
        />
        <template v-if="tool === 'draw'">
          <input v-model="color" type="color" class="size-8 cursor-pointer rounded-md bg-transparent" :aria-label="$t('shotEditor.color')" :title="$t('shotEditor.color')">
          <USlider v-model="width" :min="1" :max="12" class="w-28" :aria-label="$t('shotEditor.width')" />
        </template>
        <div class="ml-auto flex gap-1.5">
          <UButton icon="i-lucide-rotate-cw" size="sm" color="neutral" variant="soft" square :aria-label="$t('shotEditor.rotate')" :title="$t('shotEditor.rotate')" @click="turn(true)" />
          <UButton icon="i-lucide-flip-horizontal-2" size="sm" color="neutral" variant="soft" square :aria-label="$t('shotEditor.mirror')" :title="$t('shotEditor.mirror')" @click="turn(false)" />
          <UButton icon="i-lucide-undo-2" size="sm" color="neutral" variant="soft" square :disabled="!steps.length" :aria-label="$t('shotEditor.undo')" :title="$t('shotEditor.undo')" @click="undo" />
        </div>
      </div>
      <div class="flex justify-center bg-black/40">
        <div class="relative touch-none select-none">
          <canvas
            ref="canvas" class="block max-h-[62vh] max-w-full cursor-crosshair" role="img" :aria-label="shot.name"
            @pointerdown="start" @pointermove="move" @pointerup="end" @pointercancel="drag = null"
          />
          <div v-if="drag && tool !== 'draw'" class="pointer-events-none absolute border-2 border-primary bg-primary/15" :style="selection" />
        </div>
      </div>
    </template>
    <template #footer>
      <div class="flex w-full justify-end gap-2">
        <UButton color="neutral" variant="ghost" :label="$t('common.cancel')" @click="emit('close')" />
        <UButton color="neutral" variant="soft" :disabled="!steps.length" :loading="saving" :label="$t('shotEditor.replace')" @click="save(false)" />
        <UButton :disabled="!steps.length" :loading="saving" :label="$t('shotEditor.saveCopy')" @click="save(true)" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import type { ScreenshotInfo } from '~/types/launcher'

const props = defineProps<{ instanceId: string, shot: ScreenshotInfo }>()
const emit = defineEmits<{ close: [], saved: [] }>()

const TOOLS = [
  { key: 'crop', icon: 'i-lucide-crop' },
  { key: 'draw', icon: 'i-lucide-pen-line' },
  { key: 'hide', icon: 'i-lucide-grid-2x2-x' },
] as const
const KEPT_STEPS = 12

const toast = useToast()
const { t } = useI18n()
const canvas = useTemplateRef<HTMLCanvasElement>('canvas')
const tool = ref<typeof TOOLS[number]['key']>('crop')
const color = ref('#ff3b30')
const width = ref(4)
const saving = ref(false)
const steps = shallowRef<HTMLCanvasElement[]>([])
const drag = ref<{ x: number, y: number, toX: number, toY: number } | null>(null)

const context = () => canvas.value!.getContext('2d')!

function copyOf(source: HTMLCanvasElement) {
  const copy = document.createElement('canvas')
  copy.width = source.width
  copy.height = source.height
  copy.getContext('2d')!.drawImage(source, 0, 0)
  return copy
}

const remember = () => { steps.value = [...steps.value.slice(1 - KEPT_STEPS), copyOf(canvas.value!)] }

function show(picture: HTMLCanvasElement | ImageBitmap) {
  canvas.value!.width = picture.width
  canvas.value!.height = picture.height
  context().drawImage(picture, 0, 0)
}

function undo() {
  const last = steps.value.at(-1)
  if (!last) return
  steps.value = steps.value.slice(0, -1)
  show(last)
}

function turn(quarter: boolean) {
  remember()
  const from = steps.value.at(-1)!
  const el = canvas.value!
  el.width = quarter ? from.height : from.width
  el.height = quarter ? from.width : from.height
  const ctx = context()
  ctx.translate(el.width, 0)
  if (quarter) ctx.rotate(Math.PI / 2)
  else ctx.scale(-1, 1)
  ctx.drawImage(from, 0, 0)
  ctx.resetTransform()
}

function at(e: PointerEvent) {
  const el = canvas.value!
  const box = el.getBoundingClientRect()
  const inside = (value: number, size: number) => Math.round(Math.min(1, Math.max(0, value)) * size)
  return { x: inside((e.clientX - box.left) / box.width, el.width), y: inside((e.clientY - box.top) / box.height, el.height) }
}

function start(e: PointerEvent) {
  if (e.button) return
  canvas.value!.setPointerCapture(e.pointerId)
  const { x, y } = at(e)
  drag.value = { x, y, toX: x, toY: y }
  if (tool.value === 'draw') {
    remember()
    line(x, y, x, y)
  }
}

function move(e: PointerEvent) {
  if (!drag.value) return
  const { x, y } = at(e)
  if (tool.value === 'draw') {
    line(drag.value.x, drag.value.y, x, y)
    drag.value = { x, y, toX: x, toY: y }
  } else drag.value = { ...drag.value, toX: x, toY: y }
}

function line(x: number, y: number, toX: number, toY: number) {
  const ctx = context()
  ctx.strokeStyle = color.value
  ctx.lineWidth = width.value * canvas.value!.width / 800
  ctx.lineCap = 'round'
  ctx.beginPath()
  ctx.moveTo(x, y)
  ctx.lineTo(toX, toY)
  ctx.stroke()
}

const area = computed(() => {
  const d = drag.value
  return d && { x: Math.min(d.x, d.toX), y: Math.min(d.y, d.toY), w: Math.abs(d.toX - d.x), h: Math.abs(d.toY - d.y) }
})
const selection = computed(() => {
  const el = canvas.value
  if (!el || !area.value) return {}
  const percent = (value: number, size: number) => `${value / size * 100}%`
  return { left: percent(area.value.x, el.width), top: percent(area.value.y, el.height), width: percent(area.value.w, el.width), height: percent(area.value.h, el.height) }
})

function end() {
  const picked = area.value
  drag.value = null
  if (tool.value === 'draw' || !picked || picked.w < 8 || picked.h < 8) return
  remember()
  const from = steps.value.at(-1)!
  const { x, y, w, h } = picked
  if (tool.value === 'crop') {
    canvas.value!.width = w
    canvas.value!.height = h
    context().drawImage(from, x, y, w, h, 0, 0, w, h)
    return
  }
  // One colour for the whole area: text under a blur or big pixels can be recovered.
  const dot = document.createElement('canvas')
  dot.width = dot.height = 1
  const small = dot.getContext('2d')!
  small.drawImage(from, x, y, w, h, 0, 0, 1, 1)
  const [red, green, blue] = small.getImageData(0, 0, 1, 1).data
  const ctx = context()
  ctx.fillStyle = `rgb(${red} ${green} ${blue})`
  ctx.fillRect(x, y, w, h)
}

async function save(copy: boolean) {
  saving.value = true
  try {
    const png = canvas.value!.toDataURL('image/png').split(',')[1]
    const name = await invoke<string>('save_edited_screenshot', { id: props.instanceId, name: props.shot.name, png, copy })
    toast.add({ title: t('shotEditor.saved', { name }), color: 'success' })
    emit('saved')
    emit('close')
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
  } finally {
    saving.value = false
  }
}

onMounted(async () => {
  try {
    // Fetched, because a picture from another origin would lock the canvas.
    const picture = await createImageBitmap(await (await fetch(assetUrl(props.shot.path), { cache: 'reload' })).blob())
    await nextTick()
    show(picture)
  } catch (e) {
    toast.add({ title: errorText(e), color: 'error' })
    emit('close')
  }
})
</script>
