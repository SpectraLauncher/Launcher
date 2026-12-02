import type { CosmeticLook } from '~/utils/cosmeticLook'

/**
 * The looks chosen in the signed-in account's website wardrobe, so the preview
 * shows what the game will draw. Signed out, offline or outside the beta, the
 * cosmetics keep their authored look.
 */
export const useCosmeticLooks = () => {
  const looks = useState<Record<string, CosmeticLook>>('cosmetic-looks', () => ({}))
  const { isSignedIn, api } = useSpectraAccount()

  async function refresh() {
    if (!isSignedIn.value) {
      looks.value = {}
      return
    }
    try { looks.value = (await api<{ looks?: Record<string, CosmeticLook> }>('GET', '/api/cosmetics/looks')).looks ?? {} }
    catch { looks.value = {} }
  }

  return { looks, refresh }
}
