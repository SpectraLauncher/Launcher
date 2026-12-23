import assert from 'node:assert/strict'
import { test } from 'node:test'
import { keptNames, nameSwap } from '../app/utils/keptNames.ts'

test('a project is known by its title, its short name and what it links to', () => {
  const names = keptNames('YetAnotherConfigLib (YACL)', [
    { href: 'https://modrinth.com/mod/modmenu', text: 'Mod Menu' },
    { href: 'https://www.curseforge.com/minecraft/mc-mods/jei', text: 'here' },
    { href: 'https://example.com/mod/other', text: 'Other' },
  ])
  for (const name of ['YetAnotherConfigLib', 'YACL', 'Mod Menu', 'Minecraft']) assert.ok(names.includes(name), name)
  for (const name of ['here', 'Other', '']) assert.ok(!names.includes(name), name)
  assert.ok(keptNames("Create: Steam 'n' Rails").includes('Create'))
})

test('names go to the translator as codes and come back as they were', () => {
  const { hide, show } = nameSwap(keptNames('Create'))
  const hidden = hide('Create works with Fabric API, Fabric and Create’s addons. Creates recreate Createive.')
  assert.ok(!/\bCreate\b|Fabric/.test(hidden), hidden)
  assert.ok(hidden.endsWith('Creates recreate Createive.'))
  assert.equal(show(hidden), 'Create works with Fabric API, Fabric and Create’s addons. Creates recreate Createive.')
})

test('a title cannot bring its own HTML or break the search', () => {
  const { hide, show } = nameSwap(keptNames('A+B <img> $& (x'))
  assert.equal(show(hide('try A+B <img> $& (x now')), 'try A+B &#60;img&#62; $&#38; (x now')
  assert.equal(show('ZK99 ZK12'), 'ZK99 ZK12')
  assert.equal(nameSwap(['Sodium']).show('兹克70 ЗК70'), 'Sodium Sodium')
  assert.equal(nameSwap([]).hide('Sodium'), 'Sodium')
})
