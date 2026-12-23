/** Names a translator takes for ordinary words: "Fabric" is a cloth to it, and "Sodium" an element. */
const ALWAYS = ['Minecraft', 'Fabric API', 'Fabric', 'NeoForge', 'Forge', 'Quilt', 'Modrinth', 'CurseForge', 'OptiFine', 'Sodium', 'Iris']
const PROJECT_LINK = /(?:modrinth\.com|curseforge\.com\/minecraft)\/[\w-]+\/([\w-]+)/
const letters = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '')

/** The project's own names, the usual ones, and projects the description links to by name. */
export function keptNames(title: string, links: { href: string, text: string }[] = []): string[] {
  const plain = title.replace(/[[(].*?[\])]/g, ' ').replace(/\s+/g, ' ').trim()
  const linked = links.filter(({ href, text }) => {
    const slug = letters(PROJECT_LINK.exec(href)?.[1] ?? '')
    const name = letters(text)
    return name.length > 2 && slug && (slug.includes(name) || name.includes(slug))
  })
  return [...new Set([
    title, plain, plain.split(/: | [-–—|] /)[0]!,
    ...[...title.matchAll(/[[(]([A-Z]\w+)[\])]/g)].map(match => match[1]!),
    ...ALWAYS, ...linked.map(link => link.text),
  ].map(name => name.trim()))].filter(name => name.length > 1).slice(0, 30)
}

/**
 * Swaps names for codes the translator leaves alone, and back. Marking them with translate="no"
 * instead cuts the sentence into pieces, and those come back as nonsense.
 * ponytail: a mod named like a word keeps it everywhere, so "Create new things" stays English.
 */
export function nameSwap(names: string[]) {
  const longest = [...names].sort((a, b) => b.length - a.length)
  const any = new RegExp(`(?<![\\p{L}\\p{N}_])(?:${longest.map(name => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})(?![\\p{L}\\p{N}_])`, 'gu')
  return {
    hide: (text: string) => names.length ? text.replace(any, name => `ZK${70 + names.indexOf(name)}`) : text,
    /** Into HTML, so what is special there gets escaped. Chinese and Russian now and then spell the code in their own letters. */
    show: (html: string) => html.replace(/(?:ZK|ЗК|兹克)(\d\d)/g, (code, n) => names[n - 70]?.replace(/[&<>"]/g, sign => `&#${sign.charCodeAt(0)};`) ?? code),
  }
}
