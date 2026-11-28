<script setup lang="ts">
import { computed } from 'vue'

import { ru } from '../i18n/ru'
import { formatWeekRange } from '../planner/dates'
import type { WeekPreferences } from '../types/api'

const props = defineProps<{
  modelValue: number
  weeks: WeekPreferences[]
  disabled?: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: number]
}>()

const selected = computed(
  () =>
    props.weeks.find((week) => week.week_index === props.modelValue) ??
    props.weeks[0],
)

function select(index: number): void {
  if (props.disabled || index === props.modelValue) return
  emit('update:modelValue', index)
}
</script>

<template>
  <div v-if="weeks.length > 1" class="week-nav">
    <div class="week-nav__row" role="group" :aria-label="ru.planner.weekLabel(modelValue)">
      <v-btn
        v-for="week in weeks"
        :key="week.week_index"
        class="week-nav__button"
        size="small"
        :variant="modelValue === week.week_index ? 'flat' : 'text'"
        :color="modelValue === week.week_index ? 'primary' : undefined"
        :disabled="disabled"
        :aria-pressed="modelValue === week.week_index"
        @click="select(week.week_index)"
      >
        {{ ru.planner.weekLabel(week.week_index) }}
      </v-btn>
    </div>
    <p v-if="selected" class="week-nav__range text-body-small text-medium-emphasis mb-0">
      {{ formatWeekRange(selected.start_date, selected.end_date) }}
    </p>
  </div>
</template>

<style scoped>
.week-nav {
  margin-bottom: 12px;
}

.week-nav__row {
  display: flex;
  gap: 4px;
  overflow-x: auto;
  padding-bottom: 2px;
}

.week-nav__button {
  flex: 0 0 auto;
  min-width: 0;
  padding-inline: 8px;
  font-size: 0.72rem;
  letter-spacing: 0;
  text-transform: none;
}

.week-nav__range {
  margin-top: 4px;
}
</style>
