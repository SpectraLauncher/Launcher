// Dev-only: lets `pnpm dev` render in a plain browser by answering Tauri IPC
// with sample data. Inert inside the real Tauri window and in builds.
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'

export default defineNuxtPlugin(() => {
  if (!import.meta.dev || '__TAURI_INTERNALS__' in window) return

  ;(window as any).__TAURI_OS_PLUGIN_INTERNALS__ = { platform: 'windows', os_type: 'windows', family: 'windows', version: '10', arch: 'x86_64', eol: '\r\n', exe_extension: 'exe' }
  mockWindows('main')
  ;(window as any).__TAURI_INTERNALS__.convertFileSrc = (path: string) => path
  if (new URLSearchParams(location.search).has('onboarding')) localStorage.removeItem('spectra-onboarded')
  else localStorage.setItem('spectra-onboarded', '1')
  // `?shot` hides the Nuxt DevTools pill so screenshots show only the launcher.
  if (new URLSearchParams(location.search).has('shot')) {
    const style = document.createElement('style')
    style.textContent = '#nuxt-devtools-container, nuxt-devtools-inspect-panel { display: none !important; }'
    document.head.appendChild(style)
  }
  const settings = {
    cosmetics_enabled: true, sandbox: { enabled: false, network: true, folders: [] },
    default_memory_mb: 6144, theme: 'dark', default_fullscreen: false, default_java_args: [], default_env_vars: [],
    track_playtime: true, share_activity: false, discord_rpc: true, crash_reports: true, anonymous_stats: false,
    snapshot_before_updates: true, snapshot_keep: 5, share_mod_files: true, hide_address: false, addon_dev_mode: false, open_console_on_launch: false, remember_game_window: true,
    default_game_args: [], start_maximized: false, while_playing: 'keep', close_to_background: false, tray_icon: false, debug_log: false, update_channel: 'stable',
  }
  const initialSettings = { ...structuredClone(settings), default_memory_mb: 4096 }

  const day = 86_400_000
  const ago = (d: number) => new Date(Date.now() - d * day).toISOString()
  const inst = (id: string, name: string, mc: string, loader: string, played: number | null, hours: number, group: string | null = null) => ({
    id, name, mc_version: mc, loader: { type: loader, version: loader === 'neoforge' ? '21.1.172' : '0.16.14' }, java_args: [], icon: id in ICONS, group,
    created_at: ago(90), last_played: played === null ? null : ago(played), playtime_seconds: hours * 3600,
    override_memory: false, override_window: false, fullscreen: false, override_java_args: false, override_java: false,
    override_env: false, env_vars: [], override_hooks: false,
  })
  const ICONS: Record<string, string> = {
    fo: 'https://cdn.modrinth.com/data/1KVo5zza/d8152911f8fd5d7e9a8c499fe89045af81fe816e_96.webp',
    cobblemon: 'https://cdn.modrinth.com/data/5FFgwNNP/e7f9ee2e9d361623847853fe2ddce42f519ee64f.png',
    bmc: 'https://cdn.modrinth.com/data/shFhR8Vx/a19c2bcb51d38f32f138d3607e91cb2b7b8e387f_96.webp',
    prominence: 'https://cdn.modrinth.com/data/EGs3lC8D/a0d0d63375454061b73003d0a47dd92503604a64_96.webp',
  }
  const instances = [
    { ...inst('fo', 'Fabulously Optimized', '1.21.4', 'fabric', 0.05, 41), modpack_project_id: '1KVo5zza', modpack_version_id: '' },
    inst('cobblemon', 'Cobblemon Official Modpack', '1.21.1', 'fabric', 1, 63),
    { ...inst('sprocket', 'SprocketSMP', '1.21.1', 'neoforge', 2, 52), share_origin: { code: 'K7PX2Q', revision: 3, item_ids: ['p0', 'p1', 'p3'] } },
    inst('create', 'Create with friends', '1.21.1', 'neoforge', 4, 27),
    inst('bmc', 'Better MC [FABRIC] - BMC2', '1.20.1', 'fabric', 9, 19),
    inst('prominence', 'Prominence II: Hasturian Era', '1.20.1', 'fabric', 21, 14),
    inst('vanilla', 'Vanilla 1.21.4', '1.21.4', 'vanilla', 30, 8),
  ]
  const server = (slug: string, title: string, summary: string, categories: string[], gameVersions: string[], info: Record<string, unknown>) => ({
    slug, title, summary, path: `/server/${slug}`, icon: null as string | null, categories, gameVersions, follows: 12,
    server: { address: `play.${slug}.example`, region: 'europe', languages: ['en', 'pl'], recommended: gameVersions.at(-1) ?? null, plays: 340, pack: null, status: { online: true, players: 128, max: 500, version: '1.21.4' }, ...info },
  }) as any
  const servers = [
    server('survival', 'Quiet Survival', 'A calm survival server with land claims, a player economy and no resets.', ['smp', 'survival-mode', 'economy'], ['1.21.1', '1.21.4'], {}),
    server('cobble', 'Cobble Isles', 'A modded server with its own islands to explore. The launcher installs the modpack.', ['smp', 'roleplay'], ['1.20.1'], { region: 'us_east', recommended: null, languages: ['en'], plays: 1240, status: { online: true, players: 1840, max: 3000, version: '1.20.1' }, pack: { versionId: 'v1', number: '2.4.0', title: 'Cobble Isles Pack', icon: null } }),
    server('arena', 'Old Arena', 'Classic combat on the version it was made for.', ['pvp', 'minigames'], ['1.8.9'], { region: 'asia', plays: 8, status: { online: false, players: 0, max: 0, version: '' } }),
  ]
  if (!localStorage.getItem('spectra-library-layout')) {
    localStorage.setItem('spectra-library-layout', JSON.stringify([
      { id: 'fav', name: 'Favourites', collapsed: false, ids: ['fo', 'cobblemon', 'sprocket'] },
      { id: '__ungrouped', name: null, collapsed: false, ids: ['create', 'bmc', 'prominence', 'vanilla'] },
    ]))
  }
  const MOD_SLUGS = ['sodium', 'iris', 'lithium', 'create', 'jei', 'jade', 'xaeros-minimap', 'appleskin', 'mouse-tweaks', 'fabric-api', 'cloth-config', 'modmenu', 'farmers-delight', 'supplementaries', 'waystones', 'sophisticated-backpacks', 'ferrite-core', 'entityculling', 'immediatelyfast', 'continuity', 'distanthorizons', 'chunky', 'simple-voice-chat', 'emi']
  const VERSIONS = ['0.6.13', '1.8.8', '0.14.7', '6.0.6', '19.21.0', '15.10.2', '25.2.10', '3.0.6', '2.26', '0.116.3', '15.0.140', '11.0.3', '1.2.9', '3.1.31', '21.1.13', '3.23.6', '7.0.2', '1.7.4', '1.3.4', '3.0.0', '2.3.2', '1.4.27', '2.5.30', '1.1.22']
  const api = (path: string) => fetch(`https://api.modrinth.com/v2${path}`).then(r => r.json())
  let modsPromise: Promise<any[]> | null = null
  const loadMods = () => (modsPromise ??= api(`/projects?ids=${encodeURIComponent(JSON.stringify(MOD_SLUGS))}`)
    .then((projects: any[]) => MOD_SLUGS.map((slug, i) => {
      const p = projects.find(x => x.slug === slug)
      const name = (p?.title ?? slug).replace(/ 🔍$/, '')
      return {
        filename: `${slug}-${VERSIONS[i]}.jar`, enabled: ![5, 13].includes(i), name,
        version: VERSIONS[i], version_id: `v${i}`, icon_url: p?.icon_url ?? null, icon_path: null,
        project_id: p?.id ?? `p${i}`, provider: i === 22 ? 'local' : 'modrinth',
        modified: Date.now() - i * day * 1.7, cloud: false,
        author: ['CaffeineMC', 'coderbot', 'CaffeineMC', 'simibubi', 'mezz'][i] ?? (i % 3 ? 'shedaniel' : null), env: ([null, 'client', 'both', 'client', 'client'] as const)[i % 5], env_from: ([null, 'catalog', 'file', 'needs', 'guess'] as const)[i % 5],
      }
    })))
  const searchHits = (params: any) => {
    const facets = [[`project_type:${params?.project_type === 'world' ? 'modpack' : params?.project_type ?? 'mod'}`], ...(params?.game_versions?.length ? [params.game_versions.map((v: string) => `versions:${v}`)] : []), ...(params?.loaders?.length ? [params.loaders.map((l: string) => `categories:${l}`)] : [])]
    const q = new URLSearchParams({ query: params?.query ?? '', limit: String(params?.limit ?? 20), offset: String(params?.offset ?? 0), index: params?.index ?? 'relevance', facets: JSON.stringify(facets) })
    return api(`/search?${q}`)
  }
  const skinData = (url: string) => fetch(url).then(r => r.blob()).then(b => new Promise<string>((res) => {
    const fr = new FileReader()
    fr.onload = () => res(fr.result as string)
    fr.readAsDataURL(b)
  }))
  const STEVE = 'https://textures.minecraft.net/texture/31f477eb1a7beee631c2ca64d06f8f68fa93a3386d04452ab27f43acdf1b60cb'
  const ALEX = 'https://textures.minecraft.net/texture/46acd06e8483b176e8ea39fc12fe105eb3a2a4970f5100057e9d84d4b60bdfa7'
  const worlds = (id: string) => ({
    fo: [['New World', 0.05, 'survival'], ['Creative flat', 12, 'creative']],
    cobblemon: [['Pokemon journey', 1, 'survival'], ['Gym battles', 6, 'adventure']],
    sprocket: [['SprocketSMP season 3', 2, 'survival']],
    create: [['Factory island', 4, 'survival'], ['Train network test', 8, 'creative'], ['Brass age', 19, 'survival']],
    bmc: [['Hardcore run', 9, 'hardcore']],
  } as Record<string, [string, number, string][]>)[id]?.map(([name, played, mode]) => ({
    folder: name.toLowerCase().replace(/\W+/g, '-'), name, icon_path: null, last_played: Date.now() - played * day,
    version: instances.find(i => i.id === id)?.mc_version ?? null, game_mode: mode,
  })) ?? []

  let presence = 'visible'
  let playingFor: string[] | null = null
  let wardrobe: string[] = []
  let mockOutfits: any[] = [{ id: 'o1', name: 'From my laptop', wear: ['wisp', 'fox_tail'], settings: {} }]
  let wardrobeRevision = 3
  let wardrobeSettings: Record<string, unknown> = {}
  let conflicted = false
  // The bundled six and one published decoration, as the website's catalog lists them.
  const DRAGON = 'f'.repeat(128)
  // ?shop simulates a delayed payment locally. ?shop=pending never grants it.
  const shop = new URLSearchParams(location.search).get('shop')
  let purchasedAt = 0
  const mockOwned = () => purchasedAt && Date.now() >= purchasedAt ? ['DrgW1ngs'] : []
  const wardrobeItems = [
    ...[['crystal_crown', 'Crystal crown', 'head'], ['moth_wings', 'Moth wings', 'back'], ['fox_tail', 'Fox tail', 'tail'], ['wisp', 'Wisp', 'companion'],
      ['stardust_aura', 'Stardust aura', 'particles'], ['stardust_trail', 'Stardust trail', 'particles']].map(([id, title, slot]) => ({ id, title, slot, builtinId: id })),
    { id: 'DrgW1ngs', title: 'Ender dragon wings', slot: 'back', priceMinor: shop === null ? 0 : 399, assetUrl: `/api/catalog/decorations/files/${DRAGON}/bundle.spectra-cosmetic` },
  ]
  // ?signedout, ?unavailable (the catalog is still staff-only), ?offline (the last saved copy).
  const mockWardrobe = () => {
    const query = new URLSearchParams(location.search)
    const signedIn = !query.has('signedout')
    return {
      signedIn, available: signedIn && !query.has('unavailable'), offline: query.has('offline'),
      items: signedIn ? wardrobeItems : [], wear: signedIn ? wardrobe : [], revision: wardrobeRevision, looks: { DrgW1ngs: { height: 1 } }, owned: signedIn ? mockOwned() : [], settings: wardrobeSettings,
      instances: query.has('nofabric') ? [] : [{ id: 'cobblemon', name: 'Cobblemon Official Modpack' }],
    }
  }
  const base64 = async (url: string) => btoa(String.fromCharCode(...new Uint8Array(await (await fetch(url)).arrayBuffer())))
  const capePicture = (colour: string) => {
    const canvas = document.createElement('canvas')
    canvas.width = 64
    canvas.height = 32
    const g = canvas.getContext('2d')!
    g.fillStyle = colour
    g.fillRect(0, 0, 22, 17)
    g.fillStyle = '#ffffff'
    g.fillRect(4, 5, 4, 4)
    return canvas.toDataURL()
  }
  const capeList = [['c1', 'Migrator', '#b3261e'], ['c2', 'Vanilla', '#2e7d32']].map(([id, alias, colour]) => ({ id: id!, alias: alias!, url: capePicture(colour!), active: id === 'c1' }))
  const cleaned: Record<string, boolean> = {}
  const face = (id: string, username: string) => ({ id, name: username, username, image: null })
  const ME = face('me', 'makotopd')
  const OLA = face('u1', 'ola_mc')
  const TOMEK = face('u2', 'tomek')
  const MARTA = face('u5', 'marta')
  let nextMessage = 100
  const said = (chat: string, author: any, body: string | null, minutes: number, kind = 'text') =>
    ({ id: nextMessage++, chat, author, kind, body, created: Date.now() - minutes * 60_000, share: null as any, reply: null as any, reactions: [] as any[] })
  const worldLink = (invite: object) => `spectra://world/${btoa(String.fromCharCode(...new TextEncoder().encode(JSON.stringify(invite)))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')}`
  const history: Record<string, any[]> = {
    d1: [
      said('d1', OLA, 'Playing tonight? I pushed a new version of SprocketSMP, Create 6 is in it.', 1500),
      said('d1', ME, 'I\'ll be on after 8', 1490),
      said('d1', ME, 'I\'ll get the pack earlier, so nobody has to wait', 1489),
      said('d1', OLA, 'Great. The base is at:\n-1240 / 71 / 388\nMap: https://map.example.com/#sprocket.', 30),
      said('d1', OLA, null, 24),
      said('d1', OLA, 'My world is open, come in', 12),
      said('d1', OLA, worldLink({ name: 'SprocketSMP', mc: '1.21.1', loader: 'neoforge', code: 'K7PX2Q' }), 6),
      said('d1', OLA, worldLink({ name: 'Snapshot', mc: '26.4.1', loader: 'vanilla', code: null }), 5),
    ],
    g1: [
      said('g1', OLA, 'SprocketSMP crew', 4000, 'created'),
      said('g1', TOMEK, 'Who was at the reactor last?', 70),
      said('g1', MARTA, 'Definitely not me', 66),
      said('g1', ME, 'I don\'t even know where it is', 64),
      said('g1', OLA, 'marta', 60, 'added'),
      said('g1', TOMEK, 'Well, we have a crater. I\'ll take a restore point before anyone tries to fix it. Who has a copy of the world from before yesterday?', 5),
    ],
    d5: [said('d5', MARTA, 'Thanks for the help with the mods!', 9000)],
  }
  if (new URLSearchParams(location.search).has('long')) history.g1!.unshift(...Array.from({ length: 120 }, (_, i) => said('g1', i % 3 ? TOMEK : OLA, `Message number ${i}`, 5000 - i)))
  history.g1!.forEach((m) => { m.id = nextMessage++ })
  const packCard = (code: string, name: string, revision: number | null, mods = 52) => ({ code, name, mcVersion: '1.21.1', loader: 'neoforge', mods, revision })
  const card = (chat: string, author: any, share: any, minutes: number) => ({ ...said(chat, author, share.name, minutes, 'instance'), share })
  history.g1!.push(
    { ...said('g1', MARTA, 'Wasn\'t me!', 4), reply: { id: history.g1!.at(-1)!.id, author: TOMEK, body: history.g1!.at(-1)!.body } },
    { ...said('g1', OLA, '🔥😂', 4), reactions: [{ emoji: '👍', users: ['me', 'u2'] }, { emoji: '😮', users: ['u5'] }] },
    card('g1', OLA, packCard('K7PX2Q', 'SprocketSMP', 4), 3),
    card('g1', TOMEK, packCard('N3W0NE', 'Create: Astral', 2, 118), 2),
    card('g1', TOMEK, packCard('GONE00', 'Stara paczka z serwera', null, 8), 2),
    { ...said('g1', OLA, 'And this one is gone', 1), reply: { id: 3, author: null, body: null } },
  )
  const chatInfo: any[] = [
    { id: 'd1', kind: 'dm', name: null, ownerId: null, members: [ME, OLA], unread: 2, writable: true },
    { id: 'g1', kind: 'group', name: 'SprocketSMP crew', ownerId: new URLSearchParams(location.search).has('owner') ? 'me' : 'u1', members: [OLA, ME, TOMEK, MARTA], unread: 1, writable: true },
    { id: 'd5', kind: 'dm', name: null, ownerId: null, members: [ME, MARTA], unread: 0, writable: false },
  ]
  const chatView = (c: any) => ({ ...c, last: history[c.id]?.at(-1) ?? null, updated: history[c.id]?.at(-1)?.created ?? Date.now() })
  const chatApi = (method: string, path: string, body: any) => {
    const [, , , id, what, item] = path.split('?')[0]!.split('/')
    const chat = chatInfo.find(c => c.id === id)
    if (!id && method === 'GET') {
      if (new URLSearchParams(location.search).has('nochat')) throw { code: 'unknown', message: 'Page not found: /api/chats' }
      return { chats: chatInfo.map(chatView) }
    }
    if (!id) {
      const made = body.userId
        ? { id: `d${body.userId}`, kind: 'dm', name: null, ownerId: null, members: [ME, face(body.userId, 'tomek')], unread: 0, writable: true }
        : { id: `g${Date.now()}`, kind: 'group', name: body.name, ownerId: 'me', members: [ME, ...body.userIds.map((u: string) => face(u, u))], unread: 0, writable: true }
      chatInfo.push(made)
      history[made.id] = body.userId ? [] : [said(made.id, ME, body.name, 0, 'created')]
      return { chat: chatView(made) }
    }
    if (what === 'messages' && method === 'GET') {
      const before = Number(new URLSearchParams(path.split('?')[1]).get('before')) || Infinity
      const all = history[id]!.filter(m => m.id < before)
      return { messages: all.slice(-50), more: all.length > 50 }
    }
    if (what === 'messages' && method === 'POST') {
      if (body.body === 'fail') throw { code: 'network', message: 'network error' }
      if (body.share === 'AAAAAA' && new URLSearchParams(location.search).has('nosend')) throw { code: 'unknown', message: 'this code does not exist or has expired' }
      const message = body.share ? card(id, ME, packCard(body.share, body.share === 'K7PX2Q' ? 'SprocketSMP' : 'Cobblemon Official Modpack', 2), 0) : said(id, ME, body.body, 0)
      const answered = history[id]!.find(m => m.id === body.replyTo)
      if (answered) message.reply = { id: answered.id, author: answered.author, body: answered.body }
      history[id]!.push(message)
      return new Promise(done => setTimeout(() => done({ message }), 400))
    }
    if (path.endsWith('/reactions')) {
      const m = history[id]!.find(x => String(x.id) === item)
      const r = m.reactions.find((x: any) => x.emoji === body.emoji) ?? (m.reactions.push({ emoji: body.emoji, users: [] }), m.reactions.at(-1))
      r.users = body.on ? [...r.users, 'me'] : r.users.filter((u: string) => u !== 'me')
      m.reactions = m.reactions.filter((x: any) => x.users.length)
      return { message: structuredClone(m) }
    }
    if (what === 'messages') Object.assign(history[id]!.find(m => String(m.id) === item), { body: null, share: null, reply: null, reactions: [] })
    if (what === 'read') chat.unread = 0
    if (what === 'members' && method === 'DELETE') chat.members = chat.members.filter((m: any) => m.id !== item)
    if (what === 'members' && method === 'POST') chat.members.push(...body.userIds.map((u: string) => face(u, u)))
    if (method === 'PATCH') chat.name = body.name
    return chat ? { chat: chatView(chat), ok: true } : null
  }
  let modLists: any = { locked: [], groups: [] }
  const job = (id: string, more: object) => ({ id, kind: 'content', name: '', instance_id: 'sprocket', state: 'done', bytes: 0, total_bytes: 0, files: 0, total_files: 0, can_pause: true, error: null, ...more })
  const jobs = [
    job('j1', { kind: 'modpack', name: 'Cobblemon Official', instance_id: null, state: 'running', files: 62, total_files: 180, bytes: 210e6, total_bytes: 640e6 }),
    job('j2', { name: 'Sodium', state: 'waiting' }),
    job('j3', { name: 'Create', state: 'paused', bytes: 6e6, total_bytes: 15e6 }),
    job('j4', { name: 'Iris Shaders', state: 'failed', error: 'the download of iris.jar kept stopping' }),
    job('j5', { kind: 'update', bytes: 4e6, total_bytes: 4e6 }),
  ]
  mockIPC((cmd, args: any) => {
    switch (cmd) {
      case 'list_instances': return instances
      case 'update_instance': {
        const index = instances.findIndex(instance => instance.id === args?.instance?.id)
        if (index >= 0) instances[index] = JSON.parse(JSON.stringify(args.instance))
        return null
      }
      case 'list_accounts': return { accounts: [{ kind: 'microsoft', uuid: 'u1', username: 'makotopd' }, { kind: 'offline', uuid: '37304a44-f099-416a-a758-c14c062c8122', username: 'TestPlayer' }], active_uuid: 'u1' }
      case 'list_content':
        if (args?.kind === 'schematic') return [{ filename: 'castle.litematic', enabled: true, name: null, version: null, version_id: null, icon_url: null, icon_path: null, project_id: null, provider: 'local', author: null, env: null, env_from: null, modified: Date.now() - day, cloud: false }]
        return args?.kind === 'mod' ? loadMods() : []
      case 'look_up_projects': return false
      case 'cf_enabled': return true
      case 'list_modpack_versions': return api('/project/1KVo5zza/version').then((list: any[]) => {
        const instance = instances[0] as any
        instance.modpack_version_id ||= list.find(v => v.game_versions.includes(instance.mc_version))?.id
        return list.slice(0, 60)
      })
      case 'update_modpack': return new Promise(done => setTimeout(() => done(null), 800))
      case 'list_mods': return loadMods()
      case 'list_dir': return args?.rel ? [{ name: 'example.toml', is_dir: false, size: 2048 }] : [
        ...['config', 'kubejs', 'mods', 'resourcepacks', 'saves', 'shaderpacks'].map(name => ({ name, is_dir: true, size: 0 })), { name: 'options.txt', is_dir: false, size: 6100 },
      ]
      case 'server_mods': return loadMods().then(mods => mods.filter(m => m.enabled).map(m => ({ filename: m.filename, keep: m.env !== 'client' || m.env_from === 'guess' || m === mods[1], needed_by: m === mods[1] ? mods[2].filename : null })))
      case 'set_mod_side': return loadMods().then((mods) => {
        Object.assign(mods.find(m => m.filename === args?.filename) ?? {}, args?.side ? { env: args.side, env_from: 'you' } : { env: null, env_from: null })
      })
      case 'open_server_pack_window': window.open(`/server-pack?id=${args?.instanceId}`); return null
      case 'export_server_pack': console.info('export_server_pack', args); return new Promise(done => setTimeout(() => done(null), 800))
      case 'get_instance_icon_path': return ICONS[args?.id] ?? null
      case 'list_worlds': return worlds(args?.id)
      case 'get_player_skin': return skinData(args?.uuid === 'u1' ? '/onboarding/makotopd.png' : STEVE).then(skin => ({ skin, slim: args?.uuid === 'u1' }))
      case 'list_default_skins': return [{ name: 'Steve', model: 'classic', path: null, url: STEVE }, { name: 'Alex', model: 'slim', path: null, url: ALEX }]
      case 'fetch_skin_data_url': return skinData(args?.url)
      case 'list_skins': return [
        { id: 's1', name: 'Explorer', model: 'classic', active: true, created_at: ago(20) },
        { id: 's2', name: 'Builder', model: 'slim', active: false, created_at: ago(5) },
      ]
      case 'get_skin_data_url': return skinData(args?.id === 's2' ? ALEX : STEVE)
      case 'get_instance': return instances.find(i => i.id === args?.id || i.id === args?.instanceId) ?? instances[0]
      case 'is_instance_running': return false
      case 'plugin:event|listen': return Math.floor(Math.random() * 1e6)
      case 'plugin:store|load': return 1
      case 'plugin:store|get': return [null, false]
      case 'plugin:path|resolve_directory': return `C:\\Users\\makoto\\${args.directory === 6 ? 'Documents' : 'Downloads'}`
      case 'plugin:app|version': return '1.3.4'
      case 'get_settings': return structuredClone(settings)
      case 'get_cosmetics': return mockWardrobe()
      case 'open_cosmetic_checkout':
        if (shop === 'fail' && !args.browser) throw { code: 'unknown', message: 'mock' }
        if (shop !== 'pending' && !purchasedAt) purchasedAt = Date.now() + 4000
        return null
      case 'close_cosmetic_checkout': return null
      // No site in the mock: the wardrobe falls back to drawing thumbnails locally.
      case 'cosmetic_render': throw { code: 'not_found', message: 'mock' }
      case 'cosmetic_bundle': return (async () => ({ slot: 'back', files: {
        'geometry.json': await (await fetch('/cosmetics/ender_dragon_wings/geometry.json')).json(),
        'animations.json': await (await fetch('/cosmetics/ender_dragon_wings/animations.json')).json(),
        'texture.png': await base64('/cosmetics/ender_dragon_wings/texture.png'),
      } }))()
      // ?conflict: the first save is refused as if the outfit changed on the website.
      case 'set_cosmetics': {
        const query = new URLSearchParams(location.search)
        if (query.has('nowear')) throw { code: 'network', message: 'network error' }
        if (query.has('conflict') && !conflicted) { conflicted = true; wardrobeRevision++; throw { code: 'conflict', message: 'Your outfit changed in another window.' } }
        if (args?.revision !== wardrobeRevision) throw { code: 'conflict', message: 'Your outfit changed in another window.' }
        wardrobe = args?.wear; wardrobeRevision++
        if (args?.settings) wardrobeSettings = { ...Object.fromEntries(Object.entries(wardrobeSettings).filter(([id]) => !wardrobe.includes(id))), ...args.settings }
        return mockWardrobe()
      }
      case 'save_skin_png': return { id: 's2', name: args?.name, model: args?.model, active: false, created_at: ago(0) }
      case 'apply_skin': return null
      case 'import_player_skin': return { id: 's1', name: 'Explorer', model: 'classic', active: true, created_at: ago(20) }
      case 'get_player_capes': return capeList
      case 'set_active_cape': if (new URLSearchParams(location.search).has('nowear')) throw { code: 'network', message: 'network error' }; capeList.forEach((c) => { c.active = c.id === args?.capeId }); return null
      case 'check_update': return null
      case 'list_jobs': return new URLSearchParams(location.search).has('shot') && !new URLSearchParams(location.search).has('jobs') ? [] : jobs
      case 'control_job': case 'clear_jobs': return null
      case 'files_list': return args?.rel
        ? [{ name: 'sodium-options.json', path: 'x', is_dir: false, size: 1840, modified: Date.now() - 3e6 }]
        : [
            ...['config', 'mods', 'saves'].map(name => ({ name, path: name, is_dir: true, size: 0, modified: Date.now() - 8e6 })),
            { name: 'icon.png', path: '/logo.png', is_dir: false, size: 24_000, modified: Date.now() - 9e6 },
            { name: 'options.txt', path: 'options.txt', is_dir: false, size: 5120, modified: Date.now() - 1e6 },
          ]
      case 'files_read': return 'version:4189\nfov:0.0\nguiScale:3\nlang:pl_pl\n'
      case 'list_configs': return ['options.txt', 'config/create-client.toml', 'config/iris.properties', 'config/jade/jade.json', 'config/sodium-options.json', 'config/xaerominimap.txt']
        .map(rel => ({ rel, path: rel, format: rel.split('.').pop(), size: 2400 }))
      case 'read_config': {
        const entry = (path: string, kind: string, value: unknown, more: object = {}) => ({ path: path.split('.'), kind, value, comment: null, default: value, min: null, max: null, options: [], ...more })
        return { entries: [
          entry('client', 'section', null, { comment: 'Client-only settings' }),
          entry('client.enableTooltips', 'bool', true, { comment: 'Show item descriptions on Shift' }),
          entry('client.fanParticleDensity', 'float', 0.5, { comment: 'Higher density means more spawned particles', min: 0, max: 1 }),
          entry('client.rainbowDebug', 'bool', false, { comment: 'Show colourful outlines while the debug menu is open' }),
          entry('client.overlay', 'section', null, { comment: 'Settings for the goggle overlay' }),
          entry('client.overlay.overlayOffsetX', 'int', 20, { comment: 'Offset the overlay from the centre by this many pixels', min: 0, max: 200 }),
          entry('client.overlay.customColors', 'bool', true, { default: false, comment: 'Use your own colours for the overlay' }),
        ] }
      }
      case 'list_snapshots': return [
        { file: 'a', label: 'before modpack update', created: Date.now() - 0.3 * day, size: 84e6, auto: true, items: 24 },
        { file: 'b', label: '', created: Date.now() - 3 * day, size: 81e6, auto: false, items: 23 },
        { file: 'c', label: 'before modpack update', created: Date.now() - 11 * day, size: 79e6, auto: true, items: 21 },
      ]
      case 'read_log_file': return '---- Minecraft Crash Report ----\n\nTime: 2026-12-22 19:41:07\nDescription: Initializing game\n\njava.lang.RuntimeException: Mods could not be loaded\n\tat net.fabricmc.loader.impl.FabricLoaderImpl.load(FabricLoaderImpl.java:196)\n\tat net.fabricmc.loader.impl.launch.knot.Knot.init(Knot.java:146)\nCaused by: ModResolutionException: Some of your mods are incompatible'
      case 'list_screenshots': return [{ name: '2026-12-20.png', path: '/logo.png', modified: Date.now() - 1e6 }]
      case 'save_edited_screenshot': return args?.name
      case 'in_onedrive': return new URLSearchParams(location.search).has('onedrive')
      case 'explain_crash': return [
        { kind: 'damaged', details: [], mods: [{ name: 'Sodium', filename: 'sodium.jar', project_id: 'AANobbMI', version_id: 'v1' }, { name: 'own-mod.jar', filename: 'own-mod.jar', project_id: null, version_id: null }] },
        { kind: 'dependencies', details: ['Install fabric-api, any version.', "Remove mod 'Old Map' (oldmap) 1.0."], mods: [] },
      ]
      case 'get_mod_lists': return structuredClone(modLists)
      case 'save_mod_lists': modLists = JSON.parse(JSON.stringify(args?.lists)); return null
      case 'get_removable_dependencies': return []
      case 'mods_that_need': return [{ name: 'Create: Steam \'n\' Rails', filename: 'steam.jar' }, { name: 'Create Deco', filename: 'deco.jar' }]
      case 'check_mod_updates': return loadMods().then(mods => mods.slice(0, 4).map((m, i) => ({ project_id: m.project_id, version_id: `new${i}`, version_number: `${m.version}-new` })))
      case 'update_mods': return args?.picks.length
      case 'get_default_settings': return structuredClone(initialSettings)
      case 'save_settings': Object.assign(settings, args?.settings); return null
      case 'get_launcher_paths': return { data_root: 'C:\\Users\\makoto\\AppData\\Roaming\\SpectraLauncher', runtimes: 'C:\\Users\\makoto\\AppData\\Roaming\\SpectraLauncher\\runtimes', missing: new URLSearchParams(location.search).has('missing') ? 'D:\\Games\\SpectraLauncher' : null }
      case 'check_data_folder': return { path: 'D:\\Games\\SpectraLauncher', problem: null, used: false, bytes: 48.2e9, free: 310e9, same_disk: false }
      case 'plugin:dialog|save': return `D:\\Games\\${args?.options?.defaultPath ?? 'file'}`
      case 'plugin:dialog|open': return 'D:\\Games'
      case 'sync_get_state': return { global: { game_options: false, multiplayer_servers: false, command_history: false, creative_hotbars: false, resource_packs: false }, excluded: {}, seeded_from: {} }
      case 'get_system_info': return { os: 'Windows 11 Pro 26300', cpu: 'AMD Ryzen 9 5950X 16-Core Processor', memory_mb: 65436 }
      case 'get_system_memory_mb': return 65436
      case 'detect_java_installations': return [
        { path: 'C:\\Users\\makoto\\AppData\\Roaming\\SpectraLauncher\\runtimes\\java-runtime-delta\\bin\\java.exe', version: '21.0.7', major: 21, vendor: 'Microsoft', is_valid: true },
        { path: 'C:\\Program Files\\Zulu\\zulu-25\\bin\\java.exe', version: '25.0.3', major: 25, vendor: 'Zulu', is_valid: true },
        { path: 'C:\\Program Files\\Zulu\\zulu-17\\bin\\java.exe', version: '17.0.18', major: 17, vendor: 'Zulu', is_valid: true },
      ]
      case 'storage_usage': return new Promise(done => setTimeout(() => done({
        total: 9_400_000_000,
        shared: 640e6,
        entries: [['assets', 485e6], ['libraries', 342e6], ['versions', 96e6], ['runtimes', 263e6], ['cache', cleaned.cache ? 0 : 28e6], ['shared', 1.2e6], ['skins', 64e3], ['addons', 2.1e6], ['logs', cleaned.logs ? 0 : 158e3]].map(([key, bytes]) => ({ key, bytes })),
        instances: instances.map((i, n) => ({ id: i.id, name: i.name, bytes: 2.4e9 / (n + 1) })),
      }), 500))
      case 'clean_storage': cleaned[args?.key] = true; return args?.key === 'cache' ? 28e6 : 158e3
      case 'spectra_session': if (new URLSearchParams(location.search).has('signedout')) return null; return { id: 'me', name: 'Makoto', username: 'makotopd', email: 'makoto@example.com', image: null, emailVerified: true, mcUsername: 'makotopd', mcUuid: shop === 'unlinked' ? null : 'u1' }
      case 'spectra_api':
        if (args?.path === '/api/catalog/decorations/wardrobe') return { owned: mockOwned() }
        if (args?.path.startsWith('/api/catalog/decorations/outfits')) {
          const id = args.path.split('/')[5]
          if (id) mockOutfits = [...mockOutfits.filter(o => o.id !== id), ...(args.method === 'PUT' ? [{ id, ...args.body }] : [])]
          return JSON.parse(JSON.stringify({ outfits: mockOutfits }))
        }
        if (args?.path === '/api/catalog/decorations/checkout') {
          if (args.body.promo && args.body.promo !== 'SPECTRA') throw { code: 'not_found', message: 'This code is not valid' }
          return { transactionId: 'txn_01h2b0qpjc0xt8k5aw6nsdec4p' }
        }
        if (args?.path === '/api/friends' && new URLSearchParams(location.search).has('nofriendsload')) throw { code: 'network', message: 'network error' }
        if (args?.path === '/api/friends') return {
          presence,
          playingFor,
          incoming: [{ id: 7, created: Date.now(), user: { id: 'u7', name: 'Kuba', username: 'kubaa', image: null, status: 'online' } }],
          outgoing: [{ id: 8, created: Date.now(), user: { id: 'u8', name: 'Nina', username: 'nina_mc', image: null, mcUsername: 'Ninja', status: 'offline' } }],
          friends: new URLSearchParams(location.search).has('nofriends') ? [] : [
            { id: 'u1', name: 'Ola', username: 'ola_mc', image: null, mcUsername: 'OlaBuilds', friendshipId: 1, status: 'in_game' },
            { id: 'u2', name: 'Tomek', username: 'tomek', image: null, mcUsername: 'Tomeczek', friendshipId: 2, status: 'online' },
            { id: 'u3', name: 'Zuza', username: 'zuza', image: null, friendshipId: 3, status: 'dnd' },
            { id: 'u4', name: 'Bartek', username: 'bartek', image: null, friendshipId: 4, status: 'offline' },
            ...(new URLSearchParams(location.search).has('many') ? Array.from({ length: 14 }, (_, i) => ({ id: `m${i}`, name: `Friend ${i}`, username: `friend_${i}`, image: null, friendshipId: 50 + i, status: i % 3 ? 'offline' : 'online' })) : []),
          ],
        }
        if (args?.path?.startsWith('/api/chats')) return chatApi(args.method, args.path, args.body)
        if (args?.path === '/api/presence') {
          presence = args.body.mode ?? presence
          if ('playingFor' in args.body) playingFor = args.body.playingFor
          return { playingFor }
        }
        if (args?.path === '/api/translate') {
          return fetch('/api/translate', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(args.body) })
            .then(r => r.ok ? r.json() : Promise.reject(new Error(`translate ${r.status}`)))
        }
        if (args?.path?.startsWith('/api/notifications') && args.method === 'GET') return new URLSearchParams(location.search).has('noinbox') ? { unread: 0, notifications: [] } : { unread: 2, notifications: [
          { id: 3, kind: 'instance_update', shareCode: 'K7PX2Q', data: { name: 'SprocketSMP', revision: 4 }, read: false, created: Date.now() - 12 * 60_000, actor: { id: 'u1', name: 'Ola', username: 'ola_mc', image: null } },
          { id: 2, kind: 'friend_request', shareCode: null, data: null, read: false, created: Date.now() - 3 * 3_600_000, actor: { id: 'u7', name: 'Kuba', username: 'kubaa', image: null } },
          { id: 1, kind: 'instance_invite', shareCode: 'N3W0NE', data: { name: 'Create: Astral' }, read: true, created: Date.now() - 2 * day, actor: { id: 'u1', name: 'Ola', username: 'ola_mc', image: null } },
        ] }
        if (args?.path?.startsWith('/api/users')) return { users: args.path.endsWith('zzz') ? [] : [
          { id: 'u1', name: 'Ola', username: 'ola_mc', image: null, mcUsername: 'OlaBuilds', relation: 'friend' },
          { id: 'u9', name: 'Olek', username: 'olek', image: null, mcUsername: 'Olek_PL', relation: null },
        ] }
        if (args?.path?.endsWith('/invite')) return { sent: 1 }
        if (args?.path?.endsWith('?meta')) return { owner_id: 'u1', revision: 4 }
        if (args?.path === '/api/shares' && new URLSearchParams(location.search).has('nopacks')) throw { code: 'network', message: 'network error' }
        if (args?.path === '/api/shares') return { shares: [{
          code: 'AAAAAA', instance_id: 'cobblemon', name: 'Cobblemon Official Modpack', revision: 2, downloads: 1, expires: Date.now() + 5 * day,
          canExtend: false, role: 'owner', owner: { id: 'me', name: 'Makoto', username: 'makotopd', image: null },
          recipients: [{ user: { id: 'u1', name: 'Ola', username: 'ola_mc', image: null }, importedRevision: 1, outdated: true, canPush: false }],
        }, {
          code: 'BBBBBB', instance_id: 'bmc', name: 'Better MC', revision: 1, downloads: 0, expires: Date.now() + 5 * day,
          canExtend: false, role: 'owner', owner: { id: 'me', name: 'Makoto', username: 'makotopd', image: null }, recipients: [],
        }, {
          code: 'K7PX2Q', instance_id: null, name: 'SprocketSMP', revision: 4, downloads: 5, expires: Date.now() + 5 * day,
          canExtend: false, role: 'collaborator', owner: { id: 'u1', name: 'Ola', username: 'ola_mc', image: null },
          recipients: [
            { user: { id: 'me', name: 'Makoto', username: 'makotopd', image: null }, importedRevision: 3, outdated: true, canPush: true },
            { user: { id: 'u2', name: 'Tomek', username: 'tomek', image: null }, importedRevision: 4, outdated: false, canPush: false },
          ],
        }] }
        return []
      case 'modrinth_search':
      case 'curseforge_search': return searchHits(args?.params)
      case 'modrinth_versions':
      case 'curseforge_versions': {
        const q = new URLSearchParams()
        if (args?.loaders?.length) q.set('loaders', JSON.stringify(args.loaders))
        if (args?.gameVersions?.length) q.set('game_versions', JSON.stringify(args.gameVersions))
        return api(`/project/${args?.projectId ?? args?.project_id}/version?${q}`).catch(() => [])
      }
      case 'modrinth_categories':
      case 'curseforge_categories': return api('/tag/category').then((c: any[]) => c.filter(x => x.project_type === (args?.projectType ?? 'mod'))).catch(() => [])
      case 'modrinth_project': return api(`/project/${args?.projectId ?? args?.id}`).catch(() => null)
      case 'share_preview': return { modrinth: 18, curseforge: 6, unresolved: args?.id === 'create' ? [{ path: 'mods/own.jar', size: 2_400_000 }, { path: 'mods/other.jar', size: 900_000 }] : [], unresolved_bytes: 3_300_000 }
      case 'share_instance':
        if (!args?.code) return new Promise((done) => {
          const step = (stage: string, current: number) => (window as any).__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'share://progress', payload: { stage, current, total: 10 } })
          ;['scanning', 'packing', 'uploading', 'finishing'].forEach((stage, i) => setTimeout(() => step(stage, 6), 300 * (i + 1)))
          setTimeout(() => done({ code: 'FRE5H1', url: '', expires: Date.now(), revision: 1, pushed: false }), 1600)
        })
        throw { code: 'share_stale', message: 'revision 4 was pushed since you last updated — get it first' }
      case 'take_chat_target': return new URLSearchParams(location.search).has('group') ? { kind: 'group', id: 'g1' } : null
      case 'open_chat_window': return null
      case 'take_create_code': return new URLSearchParams(location.search).get('code')
      case 'get_minecraft_versions': return fetch('https://launchermeta.mojang.com/mc/game/version_manifest_v2.json').then(r => r.json())
        .then(m => m.versions.filter((v: any) => args?.includeSnapshots || v.type === 'release').map((v: any) => ({ id: v.id, kind: v.type, release_time: v.releaseTime })))
      case 'get_loader_support': {
        const games = (list: [string, boolean][]) => Object.fromEntries(list)
        const all = (list: string) => games(list.split(' ').map(v => [v.replace('*', ''), !v.endsWith('*')]))
        return {
          fabric: all('26.3 26.2 26.1.2 26.1.1 26.1 1.21.11 1.21.10 1.21.8 1.21.4 1.21.1 1.20.1 1.19.2 1.18.2 1.16.5 1.14.4'),
          quilt: all('26.3 26.2 1.21.11 1.21.1 1.20.1 1.19.2 1.18.2'),
          neoforge: all('26.3 26.2 26.1.2 26.1.1* 26.1* 1.21.11 1.21.10 1.21.9* 1.21.8 1.21.4 1.21.1 1.20.6'),
          forge: all('26.3 26.2 26.1.2 1.21.11 1.21.1 1.20.1 1.19.2 1.18.2 1.16.5 1.12.2 1.8.9 1.7.10'),
        }
      }
      case 'get_loader_versions':
        if (args?.mcVersion === '1.18.2') throw { code: 'network', message: 'error sending request for url' }
        return [['9-beta', false], ['8', true], ['7', true], ['6', true]].map(([n, stable]) => ({ version: `${args?.mcVersion}.${n}`, stable }))
      case 'detect_external_instances': return new URLSearchParams(location.search).has('empty') ? [] : [
        ['modrinth', 'Elysian Horizon', '1.21.1', 'neoforge'], ['modrinth', 'Fabric 26.2', '26.2', 'fabric'], ['modrinth', 'NeoForge 26.2', '26.2', 'neoforge'],
        ['prism', 'GT New Horizons with a name long enough to be cut off somewhere', '1.7.10', 'forge'], ['prism', 'Vanilla', '26.3', null],
        ['curseforge', 'All the Mods 10', '1.21.1', 'neoforge'], ['curseforge', 'RLCraft', '1.12.2', 'forge'], ['curseforge', 'Broken pack', null, null],
      ].map(([launcher, name, mc_version, loader]) => ({ launcher, name, path: `C:/${name}`, game_dir: `C:/${name}`, mc_version, loader, loader_version: null }))
      case 'import_share': return new Promise((_, no) => setTimeout(() => no({ code: 'not_found', message: 'this code does not exist or has expired' }), 1500))
      case 'import_external_instance': if (args?.name === 'RLCraft') throw { code: 'io', message: 'the folder could not be read' }; return new Promise(() => {})
      case 'create_instance': if (args?.name === 'fail') throw { code: 'disk_full', message: 'no space left on device' }; return { ...instances[0], id: 'created', name: args?.name }
      case 'share_revision': return 4
      case 'share_changes': return { revision: 4, changes: [
        { project_id: 'p3', name: 'Create', kind: 'mod', ours: '6.0.4', theirs: '6.0.6', by: 'them' },
        { project_id: 'p9', name: 'Distant Horizons', kind: 'mod', ours: null, theirs: '2.3.0', by: 'them' },
        { project_id: 'p1', name: 'Iris Shaders', kind: 'mod', ours: '1.8.1', theirs: null, by: 'them' },
        { project_id: 'p12', name: 'Supplementaries', kind: 'mod', ours: '3.1.2', theirs: null, by: 'you' },
        { project_id: 'p0', name: 'Sodium', kind: 'mod', ours: '0.6.3', theirs: '0.6.5', by: 'both' },
      ] }
      case 'addons_available': return true
      case 'addons_list': return []
      case 'ping_server': return { latency_ms: 48, version: '1.21.4', protocol: 769, online: 128, max: 500, motd: '', favicon: null }
      // A running game with its world open to LAN: ?world
      case 'open_worlds': return new URLSearchParams(location.search).has('world') ? [{ instance_id: 'sprocket', sharing: new URLSearchParams(location.search).get('world') === 'sharing' }] : []
      case 'invite_to_world': return worldLink({ name: 'SprocketSMP', mc: '1.21.1', loader: 'neoforge', code: args.code })
      case 'join_world': throw { code: args.withoutSandbox ? 'world_closed' : 'world_sandbox', message: 'preview' }
      case 'servers_facets': return { gameVersions: ['1.20.1', '1.21.1', '1.21.4', '1.8.9'].map(value => ({ value })), categories: ['smp', 'pvp', 'minigames', 'survival-mode', 'economy', 'roleplay'].map(value => ({ value })) }
      case 'servers_search': {
        const f = args?.filters ?? {}
        const found = servers.filter(s => (!f.q || s.title.toLowerCase().includes(f.q.toLowerCase()))
          && (!f.serverStatus || (f.serverStatus === 'online') === !!s.server.status?.online)
          && (!f.serverKinds || (f.serverKinds === 'modpack') === !!s.server.pack)
          && (!f.regions || f.regions.split(',').includes(s.server.region))
          && (!f.languages || f.languages.split(',').some((l: string) => s.server.languages.includes(l)))
          && (!f.gameVersions || f.gameVersions.split(',').some((v: string) => s.gameVersions.includes(v)))
          && (!f.anyCategories || f.anyCategories.split(',').some((c: string) => s.categories.includes(c))))
        return { hits: found, total: found.length }
      }
      case 'servers_project': return servers.find(s => s.slug === args?.slug) ?? Promise.reject({ code: 'not_found', message: 'this server is not on Spectra any more' })
      case 'server_instance': return new Promise(done => setTimeout(() => {
        const made = { ...inst('server-new', servers.find(s => s.slug === args?.slug)!.title, '1.20.1', 'fabric', null, 0), server: args?.slug, modpack_version_id: 'v1' }
        instances.push(made)
        done(made)
      }, 2500))
      // /browser?kind=world
      case 'content_window_config': return { kind: new URLSearchParams(location.search).get('kind') ?? 'mod', mode: 'install', instanceId: 'sprocket', gameVersion: '1.21.1', loader: 'neoforge' }
      case 'get_system_memory': return { total_mb: 32768, available_mb: 18000 }
    }
    if (cmd.startsWith('cloud_sync_')) return { accountId: '', enabled: false, revision: 0, updated: null, status: 'off', changed: false }
    if (/^(list|get_all|scan|find)_|s$/.test(cmd)) return []
    if (/^(is|has|can)_/.test(cmd)) return false
    return null
  }, { shouldMockEvents: true })
})
