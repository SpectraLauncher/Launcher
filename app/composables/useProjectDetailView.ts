import { invoke } from '@tauri-apps/api/core'
import { marked } from 'marked'
import type { ModrinthGalleryItem } from '~/types/modrinth'

export function useProjectDetailView() {
  const bodyHtml = ref('')
  const loadingBody = ref(false)
  const detailTab = ref<'description' | 'gallery'>('description')
  const gallery = ref<ModrinthGalleryItem[]>([])
  const galleryIndex = ref<number | null>(null)

  const galleryImage = computed(() =>
    galleryIndex.value !== null ? gallery.value[galleryIndex.value] ?? null : null,
  )

  const galleryOpen = computed({
    get: () => galleryIndex.value !== null,
    set: (v: boolean) => { if (!v) galleryIndex.value = null },
  })

  function stepGallery(delta: number) {
    if (galleryIndex.value === null || !gallery.value.length) return
    const n = gallery.value.length
    galleryIndex.value = (galleryIndex.value + delta + n) % n
  }

  const { locale } = useI18n()
  const translatedHtml = ref('')
  const translating = ref(false)
  let translation = 0

  /** Shows the description in the launcher's language, or the original again. */
  async function toggleTranslation(title = '', fallback = '') {
    if (translatedHtml.value) {
      translatedHtml.value = ''
      return
    }
    const mine = ++translation
    translating.value = true
    try {
      const DOMPurify = (await import('dompurify')).default
      const page = new DOMParser().parseFromString(bodyHtml.value, 'text/html')
      if (!bodyHtml.value) page.body.textContent = fallback
      const { hide, show } = nameSwap(keptNames(title, [...page.links].map(link => ({ href: link.getAttribute('href') ?? '', text: link.textContent ?? '' }))))
      const texts = page.createTreeWalker(page.body, NodeFilter.SHOW_TEXT)
      while (texts.nextNode()) (texts.currentNode as Text).data = hide((texts.currentNode as Text).data)
      // Blocks go in parts, since the server takes a limited length at once.
      const parts = ['']
      for (const node of page.body.childNodes) {
        const html = node instanceof Element ? node.outerHTML : new Option(node.textContent ?? '').innerHTML
        if (parts.at(-1)!.length + html.length > 10_000 && parts.at(-1)) parts.push('')
        parts[parts.length - 1] += html
      }
      let out = ''
      for (const html of parts) {
        if (mine !== translation) return
        out += html.trim()
          ? (await invoke<{ html: string }>('spectra_api', { method: 'POST', path: '/api/translate', body: { html, to: locale.value.slice(0, 2) } })).html
          : html
      }
      if (mine === translation) translatedHtml.value = DOMPurify.sanitize(show(out), { ADD_ATTR: ['target'] })
    } finally {
      if (mine === translation) translating.value = false
    }
  }

  // Another project: a translation still on its way must not land here.
  watch(bodyHtml, () => { translation++; translatedHtml.value = ''; translating.value = false })

  async function renderBody(md: string, isCurrent = () => true) {
    if (!md) {
      bodyHtml.value = ''
      return
    }
    const raw = marked.parse(md, { async: false }) as string
    const DOMPurify = (await import('dompurify')).default
    if (isCurrent()) bodyHtml.value = DOMPurify.sanitize(raw, { ADD_ATTR: ['target'] })
  }

  function onGalleryKey(e: KeyboardEvent) {
    if (galleryIndex.value === null) return
    if (e.key === 'ArrowRight') { e.preventDefault(); stepGallery(1) }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); stepGallery(-1) }
    else if (e.key === 'Escape') galleryIndex.value = null
  }

  onMounted(() => window.addEventListener('keydown', onGalleryKey))
  onBeforeUnmount(() => window.removeEventListener('keydown', onGalleryKey))

  return {
    bodyHtml,
    loadingBody,
    detailTab,
    gallery,
    galleryIndex,
    galleryImage,
    galleryOpen,
    stepGallery,
    renderBody,
    translatedHtml,
    translating,
    toggleTranslation,
  }
}
