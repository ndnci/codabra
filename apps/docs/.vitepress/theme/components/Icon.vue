<script setup lang="ts">
import { computed } from 'vue';
import { IconArrowDown, IconArrowRight, IconCheck } from '@tabler/icons-vue';

const ICONS = { 'arrow-right': IconArrowRight, 'arrow-down': IconArrowDown, check: IconCheck };
const props = withDefaults(defineProps<{ name: keyof typeof ICONS; size?: number }>(), {
  size: 16,
});
const component = computed(() => ICONS[props.name]);
</script>

<template>
  <component :is="component" class="cb-icon" :size="size" stroke-width="2" aria-hidden="true" />
</template>
