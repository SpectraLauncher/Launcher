import { compileMolang, type MolangContext, type MolangExpr } from './molang'

/**
 * Bedrock models as the Spectra Cosmetics mod reads them, in the game's model
 * space: pixels, y down, the neck at the origin. Kept in step with the mod's
 * Model.java, Keyframes.java and Animator.java.
 */
export type BodyPart = 'root' | 'head' | 'body' | 'rightArm' | 'leftArm' | 'rightLeg' | 'leftLeg'
type Vec3 = [number, number, number]

/** Where each part turns on a player standing still. */
export const PART_PIVOT: Record<BodyPart, Vec3> = {
  root: [0, 0, 0], head: [0, 0, 0], body: [0, 0, 0],
  rightArm: [-5, 2, 0], leftArm: [5, 2, 0], rightLeg: [-1.9, 12, 0], leftLeg: [1.9, 12, 0],
}

const PART_NAMES: Record<string, BodyPart> = {
  root: 'root', head: 'head', body: 'body',
  rightarm: 'rightArm', armright: 'rightArm', leftarm: 'leftArm', armleft: 'leftArm',
  rightleg: 'rightLeg', legright: 'rightLeg', leftleg: 'leftLeg', legleft: 'leftLeg',
}

export interface BedrockBone {
  name: string
  /** The part it follows, or null when it follows its parent. */
  part: BodyPart | null
  parent: string | null
  pivot: Vec3
  rotation: Vec3
  /** The color channel that tints it (from the nearest `color_<n>` bone), or null. */
  channel: number | null
  /** Four corners per face. */
  positions: number[]
  uvs: number[]
  normals: number[]
}

/** `color_0`, `color_1_wing` … name a tint channel; everything inside it takes that color. */
export const channelOf = (name: string) => { const match = /^color_(\d)(?:_|$)/.exec(name); return match ? Number(match[1]) : null }

/* eslint-disable @typescript-eslint/no-explicit-any */
const rad = (d: number) => d * Math.PI / 180
const vec = (o: any, key: string): Vec3 => (o[key] ? [o[key][0], o[key][1], o[key][2]] : [0, 0, 0])

/** Rz · Ry · Rx, the order the game turns its model parts in. */
function turn([x, y, z]: Vec3, [rx, ry, rz]: Vec3): Vec3 {
  const [cx, sx, cy, sy, cz, sz] = [Math.cos(rx), Math.sin(rx), Math.cos(ry), Math.sin(ry), Math.cos(rz), Math.sin(rz)]
  const y1 = y * cx - z * sx
  const z1 = y * sx + z * cx
  const x2 = x * cy + z1 * sy
  const z2 = -x * sy + z1 * cy
  return [x2 * cz - y1 * sz, x2 * sz + y1 * cz, z2]
}

function addCube(bone: BedrockBone, o: any, boneMirror: boolean, tw: number, th: number, grow = 0) {
  const origin = vec(o, 'origin')
  const size = vec(o, 'size')
  const inflate = (o.inflate ?? 0) + grow
  const mirror = o.mirror ?? boneMirror

  let x0 = origin[0] - inflate
  let x1 = origin[0] + size[0] + inflate
  const y0 = 24 - origin[1] - size[1] - inflate
  const y1 = 24 - origin[1] + inflate
  const z0 = origin[2] - inflate
  const z1 = origin[2] + size[2] + inflate
  if (mirror) [x0, x1] = [x1, x0]

  const rotation = o.rotation ? vec(o, 'rotation').map(rad) as Vec3 : null
  const around = vec(o, 'pivot')
  const pivot: Vec3 = [around[0], 24 - around[1], around[2]]
  const place = (p: Vec3): Vec3 => {
    if (!rotation) return p
    const [x, y, z] = turn([p[0] - pivot[0], p[1] - pivot[1], p[2] - pivot[2]], rotation)
    return [x + pivot[0], y + pivot[1], z + pivot[2]]
  }

  const [a, b, c, d]: Vec3[] = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]]
  const [e, f, g, h]: Vec3[] = [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]]

  type Face = [number, number, number, number, number]
  const uv: Record<string, Face | null> = {}
  if (o.uv && !Array.isArray(o.uv)) {
    for (const name of ['up', 'down', 'east', 'north', 'west', 'south']) {
      const face = o.uv[name]
      uv[name] = face
        ? [face.uv[0], face.uv[1], face.uv[0] + face.uv_size[0], face.uv[1] + face.uv_size[1], ((face.uv_rotation ?? 0) / 90) & 3]
        : null
    }
  } else {
    const [u, v] = o.uv ?? [0, 0]
    const [w, l, t] = size.map(Math.floor) as Vec3
    uv.up = [u + t, v, u + t + w, v + t, 0]
    uv.down = [u + t + w, v + t, u + t + w + w, v, 0]
    uv.east = [u, v + t, u + t, v + t + l, 0]
    uv.north = [u + t, v + t, u + t + w, v + t + l, 0]
    uv.west = [u + t + w, v + t, u + t + w + t, v + t + l, 0]
    uv.south = [u + t + w + t, v + t, u + t + w + t + w, v + t + l, 0]
  }

  const quad = (uvFace: Face | null | undefined, corners: Vec3[], normal: Vec3) => {
    // A hull must stay closed, so it keeps the faces the texture leaves out.
    if (!uvFace && !grow) return
    const face = uvFace ?? [0, 0, 0, 0, 0]
    const [u0, v0, u1, v1] = [face[0] / tw, face[1] / th, face[2] / tw, face[3] / th]
    const at: [number, number][] = [[u1, v0], [u0, v0], [u0, v1], [u1, v1]]
    let n: Vec3 = mirror ? [-normal[0], normal[1], normal[2]] : normal
    if (rotation) n = turn(n, rotation)
    // Mirroring swaps x0 and x1, which turns every face inside out; walk the corners backwards to keep them facing out.
    for (const i of mirror ? [3, 2, 1, 0] : [0, 1, 2, 3]) {
      bone.positions.push(...place(corners[i]!))
      bone.uvs.push(...at[(i + face[4]) % 4]!)
      bone.normals.push(...n)
    }
  }
  quad(uv.up, [f!, e!, a!, b!], [0, -1, 0])
  quad(uv.down, [c!, d!, h!, g!], [0, 1, 0])
  quad(uv.east, [a!, e!, h!, d!], [-1, 0, 0])
  quad(uv.north, [b!, a!, d!, c!], [0, 0, -1])
  quad(uv.west, [f!, b!, c!, g!], [1, 0, 0])
  quad(uv.south, [e!, f!, g!, h!], [0, 0, 1])
}

/** `grow` inflates every cube by that many pixels on each side, as a closed hull for an outline. */
export function parseGeometry(file: any, grow = 0): BedrockBone[] {
  const geometry = file['minecraft:geometry'][0]
  const { texture_width: tw, texture_height: th } = geometry.description
  const parents = new Map<string, string>((geometry.bones as any[]).filter(o => o.parent).map(o => [o.name, o.parent]))
  const channel = (name: string) => {
    const seen = new Set<string>()
    for (let at: string | undefined = name; at && !seen.has(at); at = parents.get(at)) {
      seen.add(at)
      const found = channelOf(at)
      if (found !== null) return found
    }
    return null
  }
  return (geometry.bones as any[])
    // Something to model around, not part of the cosmetic.
    .filter(o => !o.name.startsWith('ref_'))
    .map((o) => {
      const pivot = vec(o, 'pivot')
      const bone: BedrockBone = {
        name: o.name,
        part: PART_NAMES[o.name.toLowerCase().replaceAll('_', '')] ?? null,
        parent: o.parent ?? null,
        pivot: [pivot[0], 24 - pivot[1], pivot[2]],
        rotation: vec(o, 'rotation').map(rad) as Vec3,
        channel: channel(o.name),
        positions: [], uvs: [], normals: [],
      }
      for (const cube of o.cubes ?? []) addCube(bone, cube, !!o.mirror, tw, th, grow)
      return bone
    })
}

/** Marks a texel used by an untinted face. */
export const UNTINTED = -2
/**
 * Which channel each texel belongs to: -1 unused, UNTINTED, or a channel number.
 * A texel claimed by two different owners is reported in `shared`, because baking
 * a tint into it would also color the other part.
 */
export function channelMap(bones: BedrockBone[], width: number, height: number) {
  const map = new Int8Array(width * height).fill(-1)
  let shared = 0
  for (const bone of bones) {
    const owner = bone.channel ?? UNTINTED
    for (let q = 0; q < bone.uvs.length; q += 8) {
      const us = [0, 2, 4, 6].map(k => bone.uvs[q + k]! * width), vs = [1, 3, 5, 7].map(k => bone.uvs[q + k]! * height)
      const x0 = Math.max(0, Math.floor(Math.min(...us) + 1e-6)), x1 = Math.min(width, Math.ceil(Math.max(...us) - 1e-6))
      const y0 = Math.max(0, Math.floor(Math.min(...vs) + 1e-6)), y1 = Math.min(height, Math.ceil(Math.max(...vs) - 1e-6))
      for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
        const i = y * width + x, before = map[i]!
        if (before !== -1 && before !== owner && (before >= 0 || owner >= 0)) shared++
        if (before === -1 || owner >= 0) map[i] = owner
      }
    }
  }
  return { map, shared }
}

/** Multiplies the texels of each channel by its color (RGBA bytes, in place); white takes the color exactly. */
export function bakeTints(data: Uint8ClampedArray | Uint8Array, map: Int8Array, tints: (string | undefined)[]) {
  const rgb = tints.map(hex => hex ? [1, 3, 5].map(i => Number.parseInt(hex.slice(i, i + 2), 16)) : null)
  for (let i = 0; i < map.length; i++) {
    const color = map[i]! >= 0 ? rgb[map[i]!] : null
    if (!color) continue
    for (let c = 0; c < 3; c++) data[i * 4 + c] = Math.round(data[i * 4 + c]! * color[c]! / 255)
  }
}

interface Frame { time: number, pre: MolangExpr[], post: MolangExpr[], smooth: boolean }
export interface BedrockAnimation {
  length: number
  loop: boolean
  bones: Map<string, { position?: Frame[], rotation?: Frame[], scale?: Frame[] }>
}

const expr = (v: unknown): MolangExpr => (typeof v === 'number' ? () => v : compileMolang(String(v)))
function vector(v: any): MolangExpr[] {
  const value = v && typeof v === 'object' && !Array.isArray(v) ? v.vector : v
  if (Array.isArray(value)) return [expr(value[0]), expr(value[1]), expr(value[2])]
  const all = expr(value)
  return [all, all, all]
}
function frame(time: number, v: any): Frame {
  if (!v || typeof v !== 'object' || Array.isArray(v)) {
    const both = vector(v)
    return { time, pre: both, post: both, smooth: false }
  }
  const post = v.post ?? v.pre ?? v
  return { time, pre: vector(v.pre ?? post), post: vector(post), smooth: v.lerp_mode === 'catmullrom' }
}
function channel(v: any): Frame[] | undefined {
  if (v === undefined) return undefined
  if (typeof v !== 'object' || Array.isArray(v) || 'post' in v || 'pre' in v) return [frame(0, v)]
  return Object.entries(v).map(([time, value]) => frame(Number(time), value)).sort((a, b) => a.time - b.time)
}

/** The animation called `name`, or named after it the way Blockbench does. */
export function parseAnimation(file: any, name: string): BedrockAnimation | null {
  const all = file?.animations ?? {}
  const key = name in all ? name : Object.keys(all).filter(k => k.endsWith(`.${name}`)).sort()[0]
  if (!key) return null
  const bones: BedrockAnimation['bones'] = new Map()
  let last = 0
  for (const [bone, channels] of Object.entries<any>(all[key].bones ?? {})) {
    const parsed = { position: channel(channels.position), rotation: channel(channels.rotation), scale: channel(channels.scale) }
    for (const frames of Object.values(parsed)) last = Math.max(last, frames?.at(-1)?.time ?? 0)
    bones.set(bone, parsed)
  }
  return { length: all[key].animation_length ?? last, loop: String(all[key].loop) === 'true', bones }
}

export function sampleFrames(frames: Frame[], time: number, c: MolangContext): Vec3 {
  let i = frames.findLastIndex(f => f.time <= time)
  if (i < 0) i = 0
  const from = frames[i]!
  const to = from.time > time ? from : frames[i + 1] ?? from
  const span = to.time - from.time
  const t = span <= 0 ? 0 : (time - from.time) / span
  const smooth = span > 0 && (from.smooth || to.smooth)
  return [0, 1, 2].map((k) => {
    const b = from.post[k]!(c)
    if (span <= 0) return b
    const d = to.pre[k]!(c)
    if (!smooth) return b + (d - b) * t
    const a = frames[i - 1]?.post[k]!(c) ?? b
    const e = frames[i + 2]?.pre[k]!(c) ?? d
    return 0.5 * (2 * b + (d - a) * t + (2 * a - 5 * b + 4 * d - e) * t * t + (3 * b - a - 3 * d + e) * t * t * t)
  }) as Vec3
}

/** Where a bone is `elapsed` seconds into an animation; null where nothing moves it. */
export function poseBone(animation: BedrockAnimation, bone: string, elapsed: number) {
  const channels = animation.bones.get(bone)
  if (!channels) return null
  const { length } = animation
  const time = length <= 0 ? 0 : animation.loop ? elapsed % length : Math.min(elapsed, length)
  const c: MolangContext = { animTime: elapsed, lifeTime: elapsed, distanceMoved: 0, moveSpeed: 0 }
  return {
    position: channels.position ? sampleFrames(channels.position, time, c) : [0, 0, 0] as Vec3,
    rotation: channels.rotation ? sampleFrames(channels.rotation, time, c).map(rad) as Vec3 : [0, 0, 0] as Vec3,
    scale: channels.scale ? sampleFrames(channels.scale, time, c) : [1, 1, 1] as Vec3,
  }
}
