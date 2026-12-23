<template>
  <label v-if="settings" class="flex items-start gap-3">
    <USwitch v-model="settings.hide_address" class="mt-0.5" :disabled="disabled" @update:model-value="save" />
    <span class="min-w-0">
      <span class="block text-sm font-medium text-highlighted">{{ $t('friendWorld.hide') }}</span>
      <span class="block text-[13px] text-muted">{{ $t(settings.hide_address ? 'friendWorld.hidden' : 'friendWorld.shown') }}</span>
    </span>
  </label>
  <p v-if="error" role="alert" class="mt-2 text-[13px] text-error">{{ error }}</p>
</template>

<script setup lang="ts">
defineProps<{ disabled?: boolean }>()
const { settings, error, load, save } = useSettings()
onMounted(load)
defineExpose({ save })
</script>
