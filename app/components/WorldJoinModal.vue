<template>
  <UModal :open="!!link" :title="$t('friendWorld.joinTitle')" :description="$t('friendWorld.joinDesc')" :dismissible="!busy" :ui="{ content: 'max-w-lg' }" @update:open="(on: boolean) => { if (!on && !busy) world.invited.value = null }">
    <template #body>
      <p v-if="!invite" class="text-sm text-muted">{{ $t('errors.world_invite_used') }}</p>
      <div v-else class="space-y-5 text-sm">
        <div>
          <p class="truncate text-[15px] font-semibold text-highlighted">{{ invite.name }}</p>
          <p class="tabular-nums text-muted">{{ loaderLabel(invite.loader as LoaderType) }} {{ invite.mc }}</p>
        </div>
        <UFormField v-if="usable.length" :label="$t('servers.playOn')" :help="$t('friendWorld.needs')">
          <USelectMenu v-model="target" :items="usable" value-key="value" :search-input="usable.length > 8" :disabled="busy" class="w-full" />
        </UFormField>
        <p v-else class="text-muted">{{ $t(invite.code ? 'friendWorld.installFirst' : 'friendWorld.noInstance', { loader: loaderLabel(invite.loader as LoaderType), version: invite.mc }) }}</p>
        <WorldAddress ref="address" :disabled="busy" />
        <div v-if="error" role="alert" class="space-y-2 text-[13px] wrap-anywhere text-error">
          <p>{{ error }}</p>
          <UButton v-if="sandboxed" size="sm" color="warning" variant="soft" :label="$t('sandbox.startWithout')" @click="join(true)" />
        </div>
        <p v-else-if="busy" role="status" class="text-muted">{{ $t('friendWorld.connecting') }}</p>
      </div>
    </template>
    <template #footer>
      <div class="flex w-full justify-end gap-2">
        <UButton color="neutral" variant="ghost" :label="$t('common.close')" :disabled="busy" @click="() => { world.invited.value = null }" />
        <UButton v-if="invite?.code && !hasPack" color="neutral" :variant="usable.length ? 'soft' : 'solid'" icon="i-lucide-download" :label="$t('friendWorld.install')" :disabled="busy" @click="createWindow.openWithCode(invite.code)" />
        <UButton v-if="usable.length" icon="i-lucide-play" :label="$t('servers.play')" :loading="busy" @click="join(false)" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import type { LoaderType } from '~/types/launcher'

const world = useFriendWorld()
const instances = useInstancesStore()
const createWindow = useCreateWindow()

const link = world.invited
const invite = computed(() => link.value ? readWorldInvite(link.value) : null)
const fitting = computed(() => invite.value ? fitsWorld(instances.instances, invite.value) : [])
const usable = computed(() => fitting.value.map(i => ({ value: i.id, label: `${i.name} (${i.mc_version})` })))
const hasPack = computed(() => fitting.value.some(i => i.share_origin?.code === invite.value?.code))

const target = ref('')
const busy = ref(false)
const error = ref('')
const sandboxed = ref(false)
const address = ref<{ save: () => Promise<void> } | null>(null)

watch(link, (on) => {
  error.value = ''
  sandboxed.value = false
  if (on) instances.ensureLoaded().catch((e) => { error.value = errorText(e) })
}, { immediate: true })
// Also when the pack has just been installed in the other window.
watch(usable, (now) => { if (!now.some(i => i.value === target.value)) target.value = now[0]?.value ?? '' }, { immediate: true })

async function join(withoutSandbox: boolean) {
  busy.value = true
  error.value = ''
  sandboxed.value = false
  try {
    await address.value?.save()
    await world.join(target.value, link.value!, withoutSandbox)
  } catch (e) {
    error.value = errorText(e)
    sandboxed.value = errorCode(e) === 'world_sandbox'
  } finally {
    busy.value = false
  }
}
</script>
