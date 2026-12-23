/** What never belongs in a pack for others. */
export const NOT_IN_PACKS = ['saves', 'screenshots', 'crash-reports', 'backups']

/** Which files of a `FileTree` are ticked. The nearest marked folder above a file decides. */
export function useFileTicks() {
  const excluded = ref<Set<string>>(new Set())
  const included = ref<Set<string>>(new Set())

  function isIncluded(path: string): boolean {
    const parts = path.split('/')
    for (let i = parts.length; i >= 1; i--) {
      const p = parts.slice(0, i).join('/')
      if (included.value.has(p)) return true
      if (excluded.value.has(p)) return false
    }
    return true
  }

  function toggle(path: string) {
    const wasIncluded = isIncluded(path)
    const without = (all: Set<string>) => new Set([...all].filter(e => e !== path && !e.startsWith(`${path}/`)))
    excluded.value = without(excluded.value)
    included.value = without(included.value)
    ;(wasIncluded ? excluded : included).value.add(path)
  }

  return { excluded, included, toggle }
}
