<template>
  <UModal :open="!!instance" :title="$t('friendWorld.inviteTitle')" :description="$t('friendWorld.inviteDesc')" :ui="{ content: 'max-w-lg' }" @update:open="(on: boolean) => { if (!on) world.inviting.value = null }">
    <template #body>
      <div class="space-y-5 text-sm">
        <p v-if="!account.isSignedIn.value" class="text-muted">{{ $t('friendWorld.signIn') }}</p>
        <template v-else>
          <p v-if="friends.loaded.value && !list.length" class="text-muted">{{ friends.error.value || $t('spectra.noFriends') }}</p>
          <ul v-else class="-mx-3 max-h-72 overflow-y-auto">
            <li v-for="f in list" :key="f.id" class="flex items-center gap-3 rounded-lg px-3 py-2">
              <PersonAvatar :person="f" :size="36" :status="f.status" />
              <span class="min-w-0 flex-1 truncate font-medium text-highlighted">{{ personLabel(f) }}</span>
              <UButton
                size="sm"
                color="neutral"
                variant="soft"
                :icon="sent.includes(f.id) ? 'i-lucide-check' : 'i-lucide-send-horizontal'"
                :label="$t(sent.includes(f.id) ? 'friendWorld.sent' : 'friendWorld.invite')"
                :loading="busy === f.id"
                :disabled="!!busy || sent.includes(f.id)"
                @click="send(f.id)"
              />
            </li>
          </ul>
          <WorldAddress :disabled="sharing" />
          <p class="text-[13px] text-muted">{{ $t('friendWorld.needs') }}</p>
        </template>
        <p v-if="error" role="alert" class="text-[13px] wrap-anywhere text-error">{{ error }}</p>
      </div>
    </template>
    <template #footer>
      <div class="flex w-full justify-end gap-2">
        <UButton v-if="sharing" color="error" variant="soft" class="mr-auto" icon="i-lucide-unplug" :label="$t('friendWorld.stop')" @click="stop" />
        <UButton color="neutral" variant="ghost" :label="$t('common.close')" @click="() => { world.inviting.value = null }" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
const world = useFriendWorld()
const account = useSpectraAccount()
const friends = useFriends()
const instances = useInstancesStore()

const instance = computed(() => instances.instances.find(i => i.id === world.inviting.value) ?? null)
const sharing = computed(() => !!world.open.value[world.inviting.value ?? '']?.sharing)
const list = computed(() => [...friends.starred.value, ...friends.others.value])

const busy = ref('')
const sent = ref<string[]>([])
const error = ref('')

watch(world.inviting, (id) => {
  error.value = ''
  if (id && !friends.loaded.value) friends.load()
}, { immediate: true })
// Those invitations stopped working together with the tunnel.
watch(sharing, (on) => { if (!on) sent.value = [] })

async function send(friendId: string) {
  busy.value = friendId
  error.value = ''
  try {
    await world.invite(instance.value!, friendId)
    sent.value = [...sent.value, friendId]
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = ''
  }
}

const stop = () => world.stop(world.inviting.value!).catch((e) => { error.value = errorText(e) })
</script>
