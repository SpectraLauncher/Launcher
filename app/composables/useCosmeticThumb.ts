/* eslint-disable @typescript-eslint/no-explicit-any */
let viewerPromise: Promise<any> | null = null
let queue: Promise<unknown> = Promise.resolve()

/** Where the camera has to be for each place to fill the picture. */
const VIEW: Record<CosmeticSlot, { turn: number, y: number, z: number }> = {
  head: { turn: -0.45, y: 14, z: 26 },
  hat: { turn: -0.45, y: 14, z: 26 },
  ears: { turn: -0.45, y: 14, z: 26 },
  face: { turn: -0.45, y: 13, z: 25 },
  headpet: { turn: -0.45, y: 17, z: 31 },
  shoes: { turn: -0.45, y: -8, z: 31 },
  back: { turn: Math.PI + 0.35, y: 3, z: 46 },
  tail: { turn: Math.PI + 0.7, y: -3, z: 38 },
  companion: { turn: -0.35, y: 9, z: 38 },
  particles: { turn: -0.35, y: -7, z: 58 },
  aura: { turn: -0.35, y: -7, z: 58 },
  cloak: { turn: Math.PI + 0.35, y: 0, z: 46 },
  cape: { turn: Math.PI + 0.35, y: 0, z: 46 },
  arms: { turn: -0.6, y: 4, z: 34 },
  pet: { turn: -0.35, y: 9, z: 38 },
}

async function getViewer() {
  viewerPromise ??= import('skinview3d').then(({ SkinViewer }) =>
    new SkinViewer({ canvas: document.createElement('canvas'), width: 240, height: 240, renderPaused: true }))
  return viewerPromise
}

/** A still picture of one cosmetic on a skin. */
export function useCosmeticThumb() {
  function render(id: string, skin: string, model: 'classic' | 'slim'): Promise<string> {
    const task = queue.then(async () => {
      const v = await getViewer()
      await v.loadSkin(skin, { model: model === 'slim' ? 'slim' : 'default' })
      const item = await wearCosmetic(id, v.playerObject.skin)
      const cape = await capeTexture(id).catch(() => null)
      if (cape) await v.loadCape(cape)
      try {
        item.update(1.6)
        const view = VIEW[cosmeticSlot(id) ?? 'head']
        v.playerObject.rotation.y = view.turn
        v.camera.fov = 45
        v.camera.position.set(0, view.y, view.z)
        v.camera.lookAt(0, view.y, 0)
        v.camera.updateProjectionMatrix()
        v.render()
        return v.canvas.toDataURL('image/png') as string
      } finally {
        item.remove()
        if (cape) v.resetCape()
      }
    })
    queue = task.catch(() => {})
    return task
  }
  return { render }
}
