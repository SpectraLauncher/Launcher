<template>
  <div class="min-h-0 flex-1 overflow-y-auto px-5 pt-1.5 pb-5">
    <p v-if="error" role="alert" class="mb-3 text-[13px] text-error">{{ error }}</p>

    <div v-if="!requests.length && !notes.length" class="flex flex-col items-center pt-16 text-center">
      <UIcon name="i-lucide-bell" class="size-10 text-dimmed" />
      <p class="mt-4 text-sm font-medium text-highlighted">{{ $t('spectra.inboxEmpty') }}</p>
      <p class="mt-1 max-w-[36ch] text-[13px] text-muted">{{ $t('spectra.inboxEmptyHint') }}</p>
    </div>

    <ul v-else>
      <li v-for="r in requests" :key="`r${r.id}`" class="flex gap-3 border-t border-default py-3.5 first:border-t-0">
        <PersonAvatar :person="r.user" :size="36" />
        <div class="min-w-0 flex-1">
          <p class="text-sm text-default">{{ $t('spectra.note.friend_request', { who: personLabel(r.user) }) }}</p>
          <div class="mt-2 flex gap-2">
            <UButton size="sm" color="neutral" variant="soft" :label="$t('spectra.accept')" :disabled="busy === `req-${r.id}`" @click="answer(r.id, 'accept')" />
            <UButton size="sm" color="neutral" variant="ghost" :label="$t('spectra.reject')" :disabled="busy === `req-${r.id}`" @click="answer(r.id, 'reject')" />
          </div>
        </div>
      </li>

      <li v-for="n in notes" :key="n.id" class="flex gap-3 border-t border-default py-3.5 first:border-t-0">
        <PersonAvatar :person="n.actor" :size="36" />
        <div class="min-w-0 flex-1">
          <p class="text-sm text-default">{{ $t(`spectra.note.${n.kind}`, { who: personLabel(n.actor), name: n.data?.name ?? '' }) }}</p>
          <p class="text-[13px] tabular-nums text-muted">{{ ago(n.created) }}</p>
          <UButton
            v-if="action(n)"
            size="sm"
            color="neutral"
            variant="soft"
            class="mt-2"
            :label="$t(`spectra.${action(n)}`)"
            :loading="busy === `upd-${n.id}`"
            @click="action(n) === 'update' ? update(n) : install(n)"
          />
        </div>
        <UButton
          icon="i-lucide-x"
          color="neutral"
          variant="ghost"
          size="xs"
          square
          class="self-start"
          :aria-label="$t('spectra.dismiss')"
          :title="$t('spectra.dismiss')"
          @click="notifications.remove(n.id)"
        />
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import type { SpectraNotification } from '~/composables/useSpectraNotifications'

const { te, locale } = useI18n()
const panel = useAccountPanel()
const account = useSpectraAccount()
const friends = useFriends()
const notifications = useSpectraNotifications()
const instances = useInstancesStore()
const updatePack = usePackUpdate()
const createWindow = useCreateWindow()

const requests = computed(() => friends.incoming.value)
const notes = computed(() => notifications.items.value.filter(n =>
  te(`spectra.note.${n.kind}`)
  // Waiting requests are listed above, where they can be answered.
  && !(n.kind === 'friend_request' && requests.value.some(r => r.user.id === n.actor?.id))))

onMounted(async () => {
  await Promise.all([friends.load(), notifications.poll()])
  notifications.markRead()
})

const busy = ref('')
const error = ref('')
async function run(key: string, fn: () => Promise<unknown>) {
  busy.value = key
  error.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = ''
  }
}

const answer = (id: number, action: 'accept' | 'reject') => run(`req-${id}`, async () => {
  await account.api('PATCH', `/api/friends/${id}`, { action })
  await Promise.all([friends.load(), notifications.poll()])
})

const instanceFor = (code: string | null) =>
  code ? instances.instances.find(i => i.share_origin?.code === code) : undefined

function action(n: SpectraNotification) {
  if (n.kind === 'instance_update') return instanceFor(n.shareCode) ? 'update' : 'install'
  return (n.kind === 'instance_invite' || n.kind === 'instance_collab') && !instanceFor(n.shareCode) ? 'install' : null
}

function install(n: SpectraNotification) {
  if (!n.shareCode) return
  notifications.markRead([n.id])
  panel.close()
  createWindow.openWithCode(n.shareCode)
}

const update = (n: SpectraNotification) => run(`upd-${n.id}`, async () => {
  const target = instanceFor(n.shareCode)
  if (!target) return install(n)
  if (await updatePack(target, n.shareCode!)) notifications.dismiss(n.id)
})

function ago(ms: number) {
  const format = new Intl.RelativeTimeFormat(locale.value, { numeric: 'auto', style: 'short' })
  const minutes = Math.round((ms - Date.now()) / 60_000)
  if (minutes > -60) return format.format(Math.min(0, minutes), 'minute')
  if (minutes > -1440) return format.format(Math.round(minutes / 60), 'hour')
  return format.format(Math.round(minutes / 1440), 'day')
}
</script>
