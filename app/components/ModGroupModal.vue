<template>
  <UModal v-model:open="open" :title="$t(group ? 'mods.groups.edit' : 'mods.groups.new')" :ui="{ content: 'max-w-md' }">
    <template #body>
      <form id="mod-group" class="space-y-4" @submit.prevent="save">
        <UFormField :label="$t('mods.groups.name')">
          <UInput v-model="name" autofocus maxlength="40" class="w-full" />
        </UFormField>
        <UFormField :label="$t('mods.groups.pick')">
          <USelectMenu v-model="picked" multiple :items="mods" value-key="key" label-key="name" class="w-full" />
        </UFormField>
      </form>
    </template>
    <template #footer>
      <div class="flex w-full items-center gap-2">
        <ModalHint>{{ $t('mods.groups.hint') }}</ModalHint>
        <UButton v-if="group" class="ml-auto shrink-0" color="error" variant="ghost" :label="$t('mods.groups.remove')" @click="emit('remove'); open = false" />
        <UButton type="submit" form="mod-group" class="shrink-0" :class="{ 'ml-auto': !group }" :disabled="!name.trim() || taken" :label="$t('common.save')" />
      </div>
    </template>
  </UModal>
</template>

<script setup lang="ts">
import type { ModGroup } from '~/types/launcher'

const open = defineModel<boolean>('open', { required: true })
const props = defineProps<{ group: ModGroup | null, names: string[], mods: { key: string, name: string }[] }>()
const emit = defineEmits<{ save: [group: ModGroup], remove: [] }>()

const name = ref('')
const picked = ref<string[]>([])
const taken = computed(() => name.value.trim() !== props.group?.name && props.names.includes(name.value.trim()))

watch(open, (is) => {
  if (!is) return
  name.value = props.group?.name ?? ''
  // A removed mod leaves the group the next time it is saved.
  picked.value = props.group?.mods.filter(key => props.mods.some(m => m.key === key)) ?? []
}, { immediate: true })

function save() {
  if (!name.value.trim() || taken.value) return
  emit('save', { name: name.value.trim(), mods: picked.value })
  open.value = false
}
</script>
