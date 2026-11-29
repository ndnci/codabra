<script setup lang="ts">
import { IconArrowDown } from '@tabler/icons-vue';

/** A vertical pipeline: each stage, and the transformation that leads to the next one. */
defineProps<{ stages: Array<{ label: string; via?: string }> }>();
</script>

<template>
  <div class="cb-pipeline">
    <template v-for="(stage, index) in stages" :key="stage.label">
      <div class="cb-pipeline-stage">{{ stage.label }}</div>
      <div v-if="index < stages.length - 1" class="cb-pipeline-via">
        <IconArrowDown :size="16" stroke-width="2" aria-hidden="true" />
        <span v-if="stage.via">{{ stage.via }}</span>
      </div>
    </template>
  </div>
</template>
