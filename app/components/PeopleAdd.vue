<template>
  <div class="min-h-0 flex-1 overflow-y-auto px-6 pb-6">
    <form class="flex gap-2" @submit.prevent="addFriend">
      <UInput
        v-model="query"
        autofocus
        icon="i-lucide-search"
        class="min-w-0 flex-1"
        :loading="searching"
        :placeholder="$t('spectra.addPlaceholder')"
        :aria-label="$t('spectra.addPlaceholder')"
      />
      <UButton type="submit" color="neutral" variant="soft" :label="$t('spectra.addShort')" :loading="busy === 'add'" :disabled="!query.trim()" />
    </form>

    <p v-if="error" role="alert" class="mt-3 text-[13px] text-error">{{ error }}</p>
    <p v-else-if="notice" role="status" class="mt-3 text-[13px] text-toned">{{ notice }}</p>

    <ul v-if="results.length" class="mt-4">
      <li v-for="c in results" :key="c.id" class="flex items-center gap-3 border-t border-default py-2.5 first:border-t-0">
        <PersonAvatar :person="c" :size="36" />
        <span class="min-w-0 flex-1">
          <span class="block truncate font-medium text-highlighted">{{ personLabel(c) }}</span>
          <span v-if="c.mcUsername" class="block truncate text-[13px] text-muted">{{ c.mcUsername }}</span>
        </span>
        <span v-if="c.relation" class="shrink-0 text-[13px] text-muted">{{ $t(c.relation === 'friend' ? 'spectra.alreadyFriends' : 'spectra.pendingShort') }}</span>
        <UButton v-else size="sm" color="neutral" variant="soft" :label="$t('spectra.addShort')" :aria-label="`${$t('spectra.addShort')}: ${personLabel(c)}`" :loading="busy === `add-${c.id}`" @click="invite(c)" />
      </li>
    </ul>
    <p v-else-if="searched && !searching" class="mt-4 text-[13px] text-muted">{{ $t('spectra.noMatches') }}</p>
    <p v-else-if="friends.loaded.value && !friends.error.value && !friends.friends.value.length && !notice && query.trim().length < 2" class="mt-4 text-[13px] text-muted">{{ $t('spectra.noFriends') }}</p>

    <section v-if="friends.outgoing.value.length" class="mt-7">
      <h3 class="text-[13px] font-medium text-toned">{{ $t('spectra.outgoing', { n: friends.outgoing.value.length }) }}</h3>
      <ul class="mt-1">
        <li v-for="r in friends.outgoing.value" :key="r.id" class="flex items-center gap-3 border-t border-default py-2.5 first:border-t-0">
          <PersonAvatar :person="r.user" :size="36" />
          <span class="min-w-0 flex-1">
            <span class="block truncate font-medium text-highlighted">{{ personLabel(r.user) }}</span>
            <span v-if="r.user.mcUsername" class="block truncate text-[13px] text-muted">{{ r.user.mcUsername }}</span>
          </span>
          <UButton
            icon="i-lucide-x"
            color="neutral"
            variant="ghost"
            size="sm"
            square
            :aria-label="`${$t('spectra.cancelRequest')}: ${personLabel(r.user)}`"
            :title="$t('spectra.cancelRequest')"
            :disabled="busy === `rm-${r.id}`"
            @click="cancel(r.id)"
          />
        </li>
      </ul>
    </section>
  </div>
</template>

<script setup lang="ts">
import type { SpectraFriend } from '~/composables/useSpectraAccount'

type Candidate = SpectraFriend & { relation: 'friend' | 'pending' | null }

const { t } = useI18n()
const account = useSpectraAccount()
const friends = useFriends()

const query = ref('')
const results = ref<Candidate[]>([])
const searching = ref(false)
const searched = ref(false)
const busy = ref('')
const error = ref('')
const notice = ref('')

async function run(key: string, fn: () => Promise<unknown>) {
  busy.value = key
  error.value = ''
  notice.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = ''
  }
}

let timer: ReturnType<typeof setTimeout> | null = null
let ticket = 0
watch(query, (value) => {
  if (timer) clearTimeout(timer)
  const mine = ++ticket
  const q = value.trim()
  searched.value = false
  if (q) error.value = notice.value = ''
  if (q.length < 2) {
    results.value = []
    searching.value = false
    return
  }
  searching.value = true
  timer = setTimeout(async () => {
    let found: Candidate[] = []
    try {
      found = (await account.api<{ users: Candidate[] }>('GET', `/api/users?q=${encodeURIComponent(q)}`)).users
    } catch {
      // The form still works with a full name or e-mail address.
    }
    if (mine !== ticket) return
    results.value = found
    searching.value = false
    searched.value = true
  }, 250)
})
onBeforeUnmount(() => { if (timer) clearTimeout(timer) })

async function sent() {
  query.value = ''
  results.value = []
  await friends.load()
  notice.value = t('spectra.requestSent')
}

const invite = (c: Candidate) => run(`add-${c.id}`, async () => {
  await account.api('POST', '/api/friends', { userId: c.id })
  await sent()
})

const addFriend = () => run('add', async () => {
  const q = query.value.trim()
  if (!q) return
  const only = results.value.length === 1 ? results.value[0]! : null
  if (only?.relation) return
  await account.api('POST', '/api/friends', only ? { userId: only.id } : { query: q })
  await sent()
})

const cancel = (id: number) => run(`rm-${id}`, async () => {
  await account.api('DELETE', `/api/friends/${id}`)
  await friends.load()
})
</script>
