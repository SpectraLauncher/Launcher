<template>
  <UModal
    :open="!!item"
    :title="$t('skins.cosmetics.checkout.title')"
    :dismissible="!busy"
    :close="!busy"
    :ui="{ content: 'max-w-md' }"
    @update:open="open => { if (!open) item = null }"
  >
    <template v-if="item" #body>
      <div class="flex items-center gap-4">
        <img v-if="picture" :src="picture" alt="" class="size-24 shrink-0 rounded-lg bg-muted object-contain" draggable="false">
        <div class="min-w-0 flex-1">
          <p class="text-[15px] font-semibold wrap-anywhere text-highlighted">{{ item.title }}</p>
          <p class="mt-1 text-[13px] wrap-anywhere text-toned">{{ $t('skins.cosmetics.checkout.account', { name: spectra.displayName.value || spectra.user.value?.email }) }}</p>
          <p v-if="!received && !pending" class="mt-2 text-sm font-medium text-highlighted tabular-nums">{{ price }}</p>
        </div>
      </div>

      <div class="mt-5 space-y-3 text-[13px] text-toned">
        <p v-if="received" role="status" class="flex items-center gap-2">
          <UIcon name="i-lucide-circle-check" class="size-4 shrink-0 text-success" />
          {{ $t('skins.cosmetics.checkout.received') }}
        </p>
        <p v-else-if="offline" role="status">{{ $t('skins.cosmetics.offline') }}</p>
        <p v-else-if="needsLink">{{ $t('skins.cosmetics.checkout.premium') }}</p>
        <template v-else-if="pending">
          <p v-if="!problem" role="status">{{ $t('skins.cosmetics.checkout.waiting') }}</p>
          <UButton size="sm" color="neutral" variant="link" class="px-0 text-toned" icon="i-lucide-external-link"
            :label="$t('skins.cosmetics.checkout.browser')" :disabled="busy || loading" @click="pay(true)" />
        </template>
        <template v-else>
          <UButton v-if="!showPromo" size="sm" color="neutral" variant="link" class="px-0 text-toned" icon="i-lucide-ticket"
            :label="$t('skins.cosmetics.checkout.haveCode')" :disabled="busy" @click="revealPromo" />
          <label v-else class="block">
            <span class="mb-1.5 block font-medium text-default">{{ $t('skins.cosmetics.checkout.promo') }}</span>
            <UInput ref="promoInput" v-model="promo" class="w-full" icon="i-lucide-ticket" autocomplete="off" autocapitalize="characters" maxlength="32" :spellcheck="false"
              :disabled="busy" @update:model-value="problem = ''" @keydown.enter.prevent="pay(false)" />
          </label>
          <p>{{ $t(showPromo ? 'skins.cosmetics.checkout.promoHint' : 'skins.cosmetics.checkout.explain') }}</p>
        </template>
        <p v-if="problem && !received" role="alert" class="text-error">{{ problem }}</p>
      </div>
    </template>

    <template v-if="item" #footer>
      <div class="flex w-full flex-wrap justify-end gap-2">
        <UButton v-if="!pending" variant="ghost" color="neutral" :disabled="busy" :label="$t(received ? 'common.close' : 'common.cancel')" @click="() => { item = null }" />
        <UButton v-if="received" icon="i-lucide-shirt" :label="$t('skins.outfits.wear')" @click="emit('wear', item); item = null" />
        <UButton v-else-if="offline" :loading="loading" :label="$t('common.retry')" @click="emit('refresh')" />
        <UButton v-else-if="needsLink" :loading="busy" :label="$t('skins.cosmetics.checkout.link')" @click="link" />
        <template v-else-if="pending">
          <UButton variant="soft" color="neutral" icon="i-lucide-refresh-cw" :loading="loading" :disabled="busy" :label="$t('skins.cosmetics.checkout.check')" @click="emit('refresh')" />
          <UButton :loading="busy" :disabled="loading" :label="$t('skins.cosmetics.checkout.resume')" @click="pay(false)" />
        </template>
        <UButton v-else :loading="busy" :disabled="loading || !spectra.isSignedIn.value" :label="$t('skins.cosmetics.checkout.pay')" @click="pay(false)" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'

const item = defineModel<WardrobeItem | null>({ required: true })
const props = defineProps<{
  picture?: string | null
  price: string
  owned: string[]
  offline: boolean
  loading: boolean
}>()
const emit = defineEmits<{ refresh: [], wear: [item: WardrobeItem] }>()
const { t } = useI18n()
const spectra = useSpectraAccount()
const account = useAccountStore()
const busy = ref(false)
const promo = ref('')
const showPromo = ref(false)
const promoInput = useTemplateRef('promoInput')
const problem = ref('')
const needsLink = computed(() => !!spectra.user.value && !spectra.user.value.mcUuid)
const received = computed(() => !props.offline && !!item.value && props.owned.includes(item.value.id))

// Keep the transaction in memory when the dialog is dismissed. Reopening it or
// switching to a browser must not consume another promo slot or start a new order.
interface Order { itemId: string, transactionId: string, accountId: string }
const orders = useState<Order[]>('decoration-orders', () => [])
const accountId = computed(() => spectra.user.value?.id)
const pending = computed(() => orders.value.find(order => order.itemId === item.value?.id && order.accountId === accountId.value))
let disposed = false

async function revealPromo() {
  showPromo.value = true
  await nextTick()
  promoInput.value?.inputRef?.focus()
}

async function link() {
  busy.value = true
  problem.value = ''
  try {
    if (account.activeAccount?.kind !== 'microsoft') await account.login()
    if (!disposed && !await spectra.linkMinecraft()) problem.value = t('skins.cosmetics.checkout.linkFailed')
  } catch (e) {
    problem.value = errorText(e)
  } finally {
    busy.value = false
  }
}

async function pay(browser: boolean) {
  const selected = item.value
  const buyer = accountId.value
  if (!selected || !buyer || needsLink.value || busy.value || props.loading || props.offline || received.value) return
  busy.value = true
  problem.value = ''
  const code = promo.value.trim()
  try {
    let transactionId = pending.value?.transactionId
    if (!transactionId) {
      const result = await spectra.api<{ transactionId: string }>('POST', '/api/catalog/decorations/checkout', {
        kind: 'item', id: selected.id, ...(code ? { promo: code } : {}),
      })
      if (disposed || selected !== item.value || accountId.value !== buyer) return
      transactionId = result.transactionId
      if (!transactionId) throw new Error('Missing transaction id')
      orders.value = [...orders.value, { itemId: selected.id, accountId: buyer, transactionId }]
    }
    await invoke('open_cosmetic_checkout', { transactionId, browser })
  } catch (e) {
    if (disposed || selected !== item.value) return
    const status = (e as AppError)?.code
    if (pending.value && status !== 'invalid') problem.value = t('skins.cosmetics.checkout.openFailed')
    else if (status === 'auth') await spectra.refresh()
    else if (status === 'premium') {
      await spectra.refresh()
      if (!needsLink.value) problem.value = t('skins.cosmetics.checkout.premium')
    } else {
      if (status === 'invalid') orders.value = orders.value.filter(order => order !== pending.value)
      if (status === 'conflict' || (status === 'not_found' && !code)) emit('refresh')
      problem.value = t(code && (status === 'conflict' || status === 'not_found')
        ? 'skins.cosmetics.checkout.invalid' : 'skins.cosmetics.checkout.failed')
    }
  } finally {
    busy.value = false
  }
}

function closeWindow() {
  void invoke('close_cosmetic_checkout').catch(() => {})
}

watch(item, (current, previous) => {
  if (previous && orders.value.some(order => order.itemId === previous.id)) closeWindow()
  problem.value = ''
  promo.value = ''
  showPromo.value = false
  if (current && pending.value) emit('refresh')
})
watch(accountId, () => {
  if (orders.value.length) closeWindow()
  orders.value = []
  item.value = null
})
watch(() => props.owned, owned => {
  if (pending.value && received.value) closeWindow()
  const remaining = orders.value.filter(order => order.accountId === accountId.value && !owned.includes(order.itemId))
  if (remaining.length !== orders.value.length) orders.value = remaining
}, { immediate: true })

// A window closing is not proof of payment. Poll only the authenticated wardrobe,
// then sync the local cache and game once the webhook has granted ownership.
watch(orders, (current, _, cleanup) => {
  if (!current.length) return
  let checking = false
  const check = async () => {
    if (checking || props.loading || busy.value || disposed || current !== orders.value) return
    checking = true
    try {
      const wardrobe = await spectra.api<{ owned: string[] }>('GET', '/api/catalog/decorations/wardrobe')
      if (!disposed && !props.loading && current === orders.value && current.some(order => wardrobe.owned.includes(order.itemId))) emit('refresh')
    } catch {
      // The next check or the manual refresh can recover a temporary disconnect.
    } finally {
      checking = false
    }
  }
  const timers = [3, 8, 15, 25, 40, 60, 90, 120, 180].map(s => setTimeout(check, s * 1000))
  window.addEventListener('focus', check)
  cleanup(() => {
    timers.forEach(clearTimeout)
    window.removeEventListener('focus', check)
  })
}, { immediate: true })
onBeforeUnmount(() => {
  disposed = true
  if (pending.value) closeWindow()
})
</script>
