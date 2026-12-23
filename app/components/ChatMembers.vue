<template>
  <ChatPicker v-if="adding" :chat="chat" @done="adding = false" @cancel="adding = false" />
  <div v-else class="min-h-0 flex-1 overflow-y-auto p-5">
    <form v-if="owner" class="mb-5 flex items-end gap-2" @submit.prevent="rename">
      <UFormField :label="$t('chat.groupName')" class="min-w-0 flex-1">
        <UInput v-model="name" class="w-full" :maxlength="CHAT_NAME_MAX" />
      </UFormField>
      <UButton type="submit" color="neutral" variant="soft" :label="$t('common.save')" :loading="busy === 'name'" :disabled="!name.trim() || name.trim() === chat.name" />
    </form>

    <p v-if="error" role="alert" class="mb-3 text-[13px] text-error">{{ error }}</p>

    <UButton v-if="chat.members.length < CHAT_MEMBERS_MAX" color="neutral" variant="soft" icon="i-lucide-user-plus" :label="$t('chat.addPeople')" @click="() => { adding = true }" />

    <ul class="mt-3">
      <li v-for="m in chat.members" :key="m.id" class="flex items-center gap-3 border-t border-default py-2.5 first:border-t-0">
        <PersonAvatar :person="m" :size="36" :status="friends.friends.value.find(f => f.id === m.id)?.status" />
        <span class="min-w-0 flex-1">
          <span class="block truncate font-medium text-highlighted">{{ personLabel(m) }}</span>
          <span v-if="m.id === chat.ownerId || m.id === chats.me.value" class="block text-[13px] text-muted">
            {{ [m.id === chats.me.value && $t('chat.you'), m.id === chat.ownerId && $t('chat.owner')].filter(Boolean).join(', ') }}
          </span>
        </span>
        <UButton
          v-if="owner && m.id !== chats.me.value"
          size="sm"
          color="neutral"
          variant="ghost"
          class="shrink-0 hover:text-error"
          :class="{ 'text-error': confirming === m.id }"
          :icon="confirming === m.id ? undefined : 'i-lucide-x'"
          :label="confirming === m.id ? $t('chat.removeConfirm') : undefined"
          :aria-label="`${$t('chat.removePerson')}: ${personLabel(m)}`"
          :title="$t('chat.removePerson')"
          :loading="busy === m.id"
          @click="removeOf(m.id)"
          @blur="confirming = ''"
        />
      </li>
    </ul>

    <UButton
      color="neutral"
      variant="ghost"
      icon="i-lucide-log-out"
      class="mt-5 -ml-2.5 hover:text-error"
      :class="{ 'text-error': confirming === chats.me.value }"
      :label="confirming === chats.me.value ? $t('chat.leaveConfirm') : $t('chat.leave')"
      :loading="busy === chats.me.value"
      @click="removeOf(chats.me.value)"
      @blur="confirming = ''"
    />
  </div>
</template>

<script setup lang="ts">
import type { Chat } from '~/composables/useChats'

const props = defineProps<{ chat: Chat }>()

const chats = useChats()
const friends = useFriends()

const owner = computed(() => props.chat.ownerId === chats.me.value)
const name = ref(props.chat.name ?? '')
watch(() => props.chat.name, (now) => { name.value = now ?? '' })

const adding = ref(false)
const busy = ref('')
const error = ref('')
const confirming = ref('')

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

const rename = () => run('name', () => chats.rename(props.chat.id, name.value.trim()))

function removeOf(id: string) {
  if (confirming.value !== id) {
    confirming.value = id
    return
  }
  confirming.value = ''
  run(id, () => chats.removePerson(props.chat.id, id))
}
</script>
