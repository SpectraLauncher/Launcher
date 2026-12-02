/* eslint-disable @typescript-eslint/no-explicit-any */
let viewerPromise: Promise<any> | null = null
let queue: Promise<unknown> = Promise.resolve()

/** Where the camera has to be for each place to fill the picture. */
const VIEW: Record<CosmeticSlot, { turn: number, y: number, z: number }> = {
  head: { turn: -0.45, y: 14, z: 26 },
  back: { turn: Math.PI + 0.35, y: 3, z: 46 },
  tail: { turn: Math.PI + 0.7, y: -3, z: 38 },
  companion: { turn: -0.35, y: 9, z: 38 },
  particles: { turn: -0.35, y: -7, z: 58 },
}

async function getViewer() {
  viewerPromise ??= import('skinview3d').then(({ SkinViewer }) =>
    new SkinViewer({ canvas: document.createElement('canvas'), width: 240, height: 240, renderPaused: true }))
  return viewerPromise
}

/** A still picture of one cosmetic on a skin. */
export function useCosmeticThumb() {
  function render(id: CosmeticId, skin: string, model: 'classic' | 'slim'): Promise<string> {
    const task = queue.then(async () => {
      const v = await getViewer()
      await v.loadSkin(skin, { model: model === 'slim' ? 'slim' : 'default' })
      const item = await wearCosmetic(id, v.playerObject.skin)
      try {
        item.update(1.6)
        const view = VIEW[COSMETICS.find(c => c.id === id)!.slot]
        v.playerObject.rotation.y = view.turn
        v.camera.fov = 45
        v.camera.position.set(0, view.y, view.z)
        v.camera.lookAt(0, view.y, 0)
        v.camera.updateProjectionMatrix()
        v.render()
        return v.canvas.toDataURL('image/png') as string
      } finally {
        item.remove()
      }
    })
    queue = task.catch(() => {})
    return task
  }
  return { render }
}
