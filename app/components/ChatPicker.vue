<template>
  <form class="flex min-h-0 flex-1 flex-col" @submit.prevent="submit">
    <div class="min-h-0 flex-1 overflow-y-auto p-5">
      <UFormField v-if="!chat" :label="$t('chat.groupName')" class="mb-5">
        <UInput v-model="name" autofocus class="w-full" :maxlength="CHAT_NAME_MAX" :placeholder="$t('chat.groupNamePlaceholder')" />
      </UFormField>

      <fieldset>
        <legend class="mb-1 flex w-full items-baseline gap-2 text-[15px] font-semibold text-highlighted">
          <span class="flex-1">{{ $t('chat.pickFriends') }}</span>
          <span class="text-[13px] font-normal tabular-nums text-muted">{{ picked.length }}/{{ room }}</span>
        </legend>
        <p v-if="!choices.length" class="py-2 text-[13px] text-muted">{{ $t(friends.friends.value.length ? 'chat.everyoneIn' : 'spectra.noFriends') }}</p>
        <label
          v-for="f in choices"
          :key="f.id"
          class="-mx-3 flex items-center gap-3 rounded-lg px-3 py-2 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-primary"
          :class="full && !picked.includes(f.id) ? 'opacity-50' : 'cursor-pointer hover:bg-elevated'"
        >
          <input v-model="picked" type="checkbox" :value="f.id" :disabled="full && !picked.includes(f.id)" class="peer sr-only">
          <PersonAvatar :person="f" :size="36" :status="f.status" />
          <span class="min-w-0 flex-1 truncate font-medium text-highlighted">{{ personLabel(f) }}</span>
          <span class="flex size-5 shrink-0 items-center justify-center rounded-md border" :class="picked.includes(f.id) ? 'border-primary bg-primary text-inverted' : 'border-(--ui-border-accented)'">
            <UIcon v-if="picked.includes(f.id)" name="i-lucide-check" class="size-3.5" />
          </span>
        </label>
      </fieldset>
    </div>

    <div class="shrink-0 border-t border-default p-3">
      <p v-if="error" role="alert" class="px-2 pb-2 text-[13px] text-error">{{ error }}</p>
      <div class="flex justify-end gap-2">
        <UButton color="neutral" variant="ghost" :label="$t('common.cancel')" @click="emit('cancel')" />
        <UButton type="submit" color="neutral" variant="soft" :label="$t(chat ? 'chat.addPeople' : 'chat.createGroup')" :loading="busy" :disabled="!picked.length || (!chat && !name.trim())" />
      </div>
    </div>
  </form>
</template>

<script setup lang="ts">
import type { Chat } from '~/composables/useChats'

/** With a chat: adds people to it. Without one: makes a new group. */
const props = defineProps<{ chat?: Chat | null }>()
const emit = defineEmits<{ done: [chat: Chat], cancel: [] }>()

const chats = useChats()
const friends = useFriends()

const name = ref('')
const picked = ref<string[]>([])
const busy = ref(false)
const error = ref('')

const choices = computed(() => [...friends.starred.value, ...friends.others.value]
  .filter(f => !props.chat?.members.some(m => m.id === f.id)))
const room = computed(() => CHAT_MEMBERS_MAX - (props.chat?.members.length ?? 1))
const full = computed(() => picked.value.length >= room.value)

async function submit() {
  busy.value = true
  error.value = ''
  try {
    emit('done', props.chat
      ? await chats.addPeople(props.chat.id, picked.value)
      : await chats.createGroup(name.value.trim(), picked.value))
  } catch (e) {
    error.value = errorText(e)
  } finally {
    busy.value = false
  }
}
</script>
