// Run with: node test/particle-preview.mjs
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, isAbsolute, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createRequire } from 'node:module'
import ts from 'typescript'
import { createHash } from 'node:crypto'

const require = createRequire(import.meta.url)
const threeUrl = pathToFileURL(require.resolve('three')).href
const three = await import(threeUrl)
const temporary = mkdtempSync(join(tmpdir(), 'spectra-particle-preview-'))
const savedFetch = globalThis.fetch
const savedTextureLoad = three.TextureLoader.prototype.loadAsync
const savedBedrock = Object.fromEntries(['parseGeometry', 'parseAnimation', 'poseBone', 'PART_PIVOT'].map(key => [key, globalThis[key]]))
try {
  const translucentFixture = readFileSync(new URL('./fixtures/translucent-slime.spectra-cosmetic', import.meta.url), 'utf8')
  const translucentHash = createHash('sha512').update(translucentFixture).digest('hex')
  writeFileSync(join(temporary, 'tauri.mjs'), `export async function invoke(command, args) { if (command !== 'cosmetic_bundle' || args.hash !== ${JSON.stringify(translucentHash)}) throw new Error('Unexpected bundle request'); return ${translucentFixture}; }`)
  for (const name of ['molang', 'bedrock', 'particlePreview', 'cosmeticLook', 'decorationVisibility', 'playerVisibility', 'cosmeticModel']) {
    const source = readFileSync(new URL(`../app/utils/${name}.ts`, import.meta.url), 'utf8')
    const javascript = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText
      .replaceAll("'three'", JSON.stringify(threeUrl))
      .replaceAll("'@tauri-apps/api/core'", "'./tauri.mjs'")
      .replaceAll(/'\.\/(molang|particlePreview|cosmeticLook|bedrock|playerVisibility|decorationVisibility)'/g, (_, dependency) => `'./${dependency}.mjs'`)
    writeFileSync(join(temporary, `${name}.mjs`), javascript)
  }
  globalThis.fetch = async path => {
    assert.match(path, /^\/cosmetics\/(wisp|stardust_aura|stardust_trail)\/(geometry|animations|particle|channels).json$/)
    try { return new Response(readFileSync(new URL(`../public${path}`, import.meta.url), 'utf8')) }
    catch (error) { if (error.code === 'ENOENT') return new Response('', { status: 404 }); throw error }
  }
  const bedrock = await import(pathToFileURL(join(temporary, 'bedrock.mjs')).href)
  for (const key of Object.keys(savedBedrock)) globalThis[key] = bedrock[key]
  three.TextureLoader.prototype.loadAsync = async function (path) {
    assert.ok(readFileSync(new URL(`../public${path}`, import.meta.url)).length > 0)
    return new three.Texture()
  }
  const { COSMETICS, COSMETIC_SLOTS, wearCosmetic, registerCosmetics } = await import(pathToFileURL(join(temporary, 'cosmeticModel.mjs')).href)
  assert.ok(COSMETIC_SLOTS.includes('particles'))
  for (const slot of ['hat', 'ears', 'face', 'headpet', 'shoes']) assert.ok(COSMETIC_SLOTS.includes(slot))
  const { holdPlayerVisibility } = await import(pathToFileURL(join(temporary, 'playerVisibility.mjs')).href)
  const head = new three.Group(), innerLayer = new three.Mesh(), outerLayer = new three.Mesh(), attachment = new three.Group()
  Object.assign(head, { innerLayer, outerLayer }); head.add(innerLayer, outerLayer, attachment)
  const hide = holdPlayerVisibility({ head }, { 'minecraft:geometry': [{ description: { spectra_hidden_parts: ['head'] } }] })
  assert.equal(innerLayer.visible, false); assert.equal(outerLayer.visible, false); assert.equal(attachment.visible, true)
  hide.remove(); assert.equal(innerLayer.visible, true)
  assert.deepEqual(COSMETICS.filter(c => c.slot === 'particles').map(c => c.id), ['stardust_aura', 'stardust_trail'])
  for (const locale of ['pl', 'en', 'de', 'es', 'fr', 'ru', 'zh']) {
    const labels = JSON.parse(readFileSync(new URL(`../i18n/locales/${locale}.json`, import.meta.url))).skins.cosmetics
    assert.ok(labels.slots.particles)
    for (const { id } of COSMETICS) assert.ok(labels.items[id], `${locale}: ${id}`)
  }
  for (const id of ['stardust_aura', 'stardust_trail']) {
    const scene = new three.Scene()
    const skin = new three.Group()
    scene.add(skin)
    const item = await wearCosmetic(id, skin)
    item.update(0)
    scene.updateMatrixWorld(true)
    const sprites = []
    scene.traverse(object => { if (object.isSprite) sprites.push(object) })
    assert.ok(sprites.length > 10, `${id}: visible particles`)
    assert.ok(sprites.some(s => s.scale.x > 0 && s.material.opacity > 0))
    const before = sprites[0].getWorldPosition(new three.Vector3())
    skin.position.x = 16
    skin.rotation.y = Math.PI / 2
    item.update(0)
    scene.updateMatrixWorld(true)
    const after = sprites[0].getWorldPosition(new three.Vector3())
    if (id === 'stardust_trail') assert.ok(before.distanceTo(after) < 1e-6, 'trail remains in world space')
    else assert.ok(before.distanceTo(after) > 1, 'aura follows the wearer')
    item.remove()
    let remaining = 0
    scene.traverse(object => { if (object.isSprite) remaining++ })
    assert.equal(remaining, 0, 'taking particles off clears the preview')
  }
  const scene = new three.Scene()
  const skin = new three.Group()
  scene.add(skin)
  skin.head = skin.body = skin.rightArm = skin.leftArm = skin.rightLeg = skin.leftLeg = skin
  const companion = await wearCosmetic('wisp', skin)
  companion.update(0)
  let effect = await wearCosmetic('stardust_trail', skin)
  for (const id of ['stardust_aura', 'stardust_trail', 'stardust_aura']) {
    effect.remove()
    effect = await wearCosmetic(id, skin)
    companion.update(1)
    effect.update(1)
    const emitters = new Set()
    scene.traverse(object => { if (object.isSprite) emitters.add(object.parent) })
    assert.equal(emitters.size, 1, `${id}: only the selected particle effect with Wisp equipped`)
  }
  effect.remove()
  let remaining = 0
  scene.traverse(object => { if (object.isSprite) remaining++ })
  assert.equal(remaining, 0, 'None removes all particles while keeping the companion')
  assert.ok(skin.children.length > 0, 'the Wisp model remains equipped')
  companion.remove()

  // Looks from the website wardrobe: the other shoulder, hidden bones and a closed outline.
  const centre = async (look) => {
    const room = new three.Scene(), player = new three.Group()
    room.add(player)
    player.head = player.body = player.rightArm = player.leftArm = player.rightLeg = player.leftLeg = player
    const worn = await wearCosmetic('wisp', player, look)
    worn.update(0)
    room.updateMatrixWorld(true)
    const result = { x: new three.Box3().setFromObject(player).getCenter(new three.Vector3()).x, meshes: [] }
    room.traverse(object => { if (object.isMesh && object.visible) result.meshes.push(object) })
    worn.remove()
    return result
  }
  const authored = await centre(undefined), mirrored = await centre({ mirror: true })
  assert.ok(authored.x > 4 && Math.abs(mirrored.x + authored.x) < 1e-3, 'mirror moves Wisp to the other shoulder')
  const inked = await centre({ outline: '#ffffff' })
  const hulls = inked.meshes.filter(mesh => mesh.material.side === three.BackSide)
  assert.ok(hulls.length > 0 && hulls[0].material.color.getHexString() === 'ffffff', 'outline in the chosen color')
  const corners = new Map(), position = hulls[0].geometry.getAttribute('position')
  for (let i = 0; i < position.count; i++) { const key = [position.getX(i), position.getY(i), position.getZ(i)].map(v => v.toFixed(3)).join(); corners.set(key, (corners.get(key) ?? 0) + 1) }
  assert.ok([...corners.values()].every(count => count % 3 === 0), 'outline cubes are closed at every corner')
  const room = new three.Scene(), player = new three.Group()
  room.add(player)
  player.head = player.body = player.rightArm = player.leftArm = player.rightLeg = player.leftLeg = player
  const trimmed = await wearCosmetic('wisp', player, { hide: ['wisp_tail'] })
  trimmed.update(0)
  const tail = []
  player.traverse(object => { if (object.isGroup && !object.visible) tail.push(object) })
  assert.equal(tail.length, 1, 'a style hides its bones')
  trimmed.remove()
  registerCosmetics([{ id: 'translucent-slime', title: 'Baby slime', slot: 'headpet', assetUrl: `/api/catalog/decorations/files/${translucentHash}/bundle.spectra-cosmetic` }])
  const savedLoad = three.TextureLoader.prototype.loadAsync
  three.TextureLoader.prototype.loadAsync = async function (url) { assert.match(url, /^data:image\/png;base64,/); return new three.Texture() }
  try {
    const translucent = await wearCosmetic('translucent-slime', player)
    const materials = []
    player.traverse(object => { if (object.isMesh && object.material.blending !== three.AdditiveBlending) materials.push(object.material) })
    assert.ok(materials.length >= 5)
    for (const material of materials) { assert.equal(material.transparent, true); assert.equal(material.depthWrite, false); assert.equal(material.alphaTest, .001) }
    translucent.remove()
    assert.ok(authored.meshes.filter(mesh => mesh.material.blending !== three.AdditiveBlending).every(mesh => !mesh.material.transparent), 'ordinary cosmetics keep the cutout pass')
  } finally { three.TextureLoader.prototype.loadAsync = savedLoad }
  console.log('particle wardrobe: aura follows, trail stays; Wisp + repeated switches = one emitter; None = zero sprites with Wisp retained; looks: mirror, outline, hidden bones')
} finally {
  globalThis.fetch = savedFetch
  three.TextureLoader.prototype.loadAsync = savedTextureLoad
  for (const [key, value] of Object.entries(savedBedrock)) {
    if (value === undefined) delete globalThis[key]
    else globalThis[key] = value
  }
  assert.ok(isAbsolute(temporary) && resolve(temporary).startsWith(join(resolve(tmpdir()), 'spectra-particle-preview-')))
  rmSync(temporary, { recursive: true, force: true })
}
