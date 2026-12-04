import type { Object3D } from 'three'
import { decorationHiddenParts } from './decorationVisibility'

const owners = new WeakMap<Object3D, { owners: Set<symbol>, original: boolean }>()
export function holdPlayerVisibility(skin: Record<'head', Object3D>, geometry: unknown) {
  const owner = Symbol()
  const parts = decorationHiddenParts(geometry).flatMap(name => {
    const part = skin[name] as Object3D & { innerLayer?: Object3D, outerLayer?: Object3D }
    return part.innerLayer && part.outerLayer ? [part.innerLayer, part.outerLayer] : [part]
  })
  const update = () => { for (const part of parts) part.visible = false }
  for (const part of parts) {
    const state = owners.get(part) ?? { owners: new Set<symbol>(), original: part.visible }
    state.owners.add(owner); owners.set(part, state)
  }
  update()
  return { update, remove: () => { for (const part of parts) { const state = owners.get(part); if (!state || !state.owners.delete(owner)) continue; if (!state.owners.size) { part.visible = state.original; owners.delete(part) } } } }
}
