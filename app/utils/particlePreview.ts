import type { Object3D, Sprite, Texture, Vector3 } from 'three'
import { compileMolang, type MolangContext } from './molang'
import type { WornCosmetic } from './cosmeticModel'

/* The wardrobe previews the bundled sphere emitters; the game's parser owns authoring support. */
export async function loadParticlePreview(id: string) {
  if (!['stardust_aura', 'stardust_trail'].includes(id)) return null
  const response = await fetch(`/cosmetics/${id}/particle.json`)
  if (!response.ok) throw new Error(`Missing particle definition: ${id}`)
  return { id, file: await response.json(), picture: undefined as string | undefined }
}

type Preview = NonNullable<Awaited<ReturnType<typeof loadParticlePreview>>>
const textures = new Map<string, Promise<Texture>>()

export async function wearParticlePreview({ id, file, picture }: Preview, skin: Object3D, tint: ((rgb: [number, number, number]) => [number, number, number]) | null = null): Promise<WornCosmetic> {
  const three = await import('three')
  let loading = textures.get(id)
  if (!loading) {
    loading = new three.TextureLoader().loadAsync(picture ?? `/cosmetics/${id}/particle.png`).then(texture => {
      texture.magFilter = texture.minFilter = three.NearestFilter
      texture.generateMipmaps = false
      return texture
    })
    textures.set(id, loading)
    loading.catch(() => textures.delete(id))
  }
  const texture = await loading
  const c = file.particle_effect.components
  const local = c['minecraft:emitter_local_space']?.position === true
  const sphere = c['minecraft:emitter_shape_sphere']
  const rate = Math.max(1, Math.min(64, c['minecraft:emitter_rate_steady'].spawn_rate))
  const limit = Math.max(1, Math.min(128, c['minecraft:emitter_rate_steady'].max_particles))
  const expr = (value: number | string) => typeof value === 'number' ? () => value : compileMolang(value)
  const lifetime = expr(c['minecraft:particle_lifetime_expression'].max_lifetime)
  const size = c['minecraft:particle_appearance_billboard'].size.map(expr)
  const color = c['minecraft:particle_appearance_tinting'].color.map(expr)
  const spin = c['minecraft:particle_initial_spin']
  const rotation = expr(spin.rotation)
  const rotationRate = expr(spin.rotation_rate)
  const acceleration = c['minecraft:particle_motion_dynamic'].linear_acceleration
  const speed = c['minecraft:particle_initial_speed']
  const root = new three.Group()
  let scene = skin
  while (scene.parent) scene = scene.parent
  ;(local ? skin : scene).add(root)
  const alive = new Map<number, { sprite: Sprite, context: MolangContext, origin: Vector3, direction: Vector3 }>()
  const random = (seed: number) => {
    const n = Math.sin(seed * 127.1 + 311.7) * 43758.5453
    return n - Math.floor(n)
  }
  let started: number | null = null

  return {
    update(seconds) {
      started ??= seconds
      // Prime the still thumbnail and newly selected effect without a blank first frame.
      const time = Math.max(0, seconds - started) + 1.6
      const latest = Math.floor(time * rate)
      skin.updateWorldMatrix(true, false)
      const orientation = skin.getWorldQuaternion(new three.Quaternion())
      const worldScale = skin.getWorldScale(new three.Vector3()).x
      const keep = new Set<number>()
      for (let birth = Math.max(0, latest - limit + 1); birth <= latest; birth++) {
        const age = time - birth / rate
        let particle = alive.get(birth)
        const variables: Record<string, number> = {
          particle_age: age, particle_lifetime: 1,
          ...Object.fromEntries([1, 2, 3, 4].map(n => [`particle_random_${n}`, random(birth * 7 + n)])),
        }
        const context: MolangContext = { animTime: time, lifeTime: time, distanceMoved: 0, moveSpeed: 0, variables }
        variables.particle_lifetime = Math.min(10, Math.max(0.05, lifetime(context)))
        if (age >= variables.particle_lifetime) continue
        keep.add(birth)
        if (!particle) {
          const azimuth = random(birth * 7 + 5) * Math.PI * 2
          const y = random(birth * 7 + 6) * 2 - 1
          const radius = sphere.radius * Math.cbrt(random(birth * 7 + 7))
          const circle = Math.sqrt(1 - y * y) * radius
          const origin = new three.Vector3(
            (sphere.offset[0] + Math.cos(azimuth) * circle) * 16,
            (sphere.offset[1] + y * radius) * 16 - 24,
            (sphere.offset[2] + Math.sin(azimuth) * circle) * 16,
          )
          const direction = new three.Vector3(...sphere.direction as [number, number, number]).normalize()
          if (!local) { origin.applyMatrix4(skin.matrixWorld); direction.applyQuaternion(orientation) }
          const material = new three.SpriteMaterial({ map: texture, transparent: true, depthWrite: false })
          material.toneMapped = false
          const sprite = new three.Sprite(material)
          root.add(sprite)
          particle = { sprite, context, origin, direction }
          alive.set(birth, particle)
        }
        const { sprite } = particle
        sprite.position.copy(particle.origin).addScaledVector(particle.direction, speed * age * 16)
        const a = new three.Vector3(...acceleration as [number, number, number])
        if (!local) a.applyQuaternion(orientation)
        sprite.position.addScaledVector(a, age * age * 8)
        sprite.scale.set(Math.max(0, size[0](context)) * 32, Math.max(0, size[1](context)) * 32, 1)
        if (!local) sprite.scale.multiplyScalar(worldScale)
        const rgb: [number, number, number] = [color[0](context), color[1](context), color[2](context)]
        sprite.material.color.setRGB(...(tint ? tint(rgb.map(value => Math.min(1, Math.max(0, value))) as [number, number, number]) : rgb))
        sprite.material.opacity = Math.max(0, Math.min(1, color[3](context)))
        sprite.material.rotation = (rotation(context) + rotationRate(context) * age) * Math.PI / 180
      }
      for (const [birth, particle] of alive) if (!keep.has(birth)) {
        particle.sprite.removeFromParent()
        particle.sprite.material.dispose()
        alive.delete(birth)
      }
    },
    remove() {
      root.removeFromParent()
      for (const { sprite } of alive.values()) sprite.material.dispose()
      alive.clear()
    },
  }
}
