<script setup lang="ts">
import { referenceIcons } from './reference-icons'

defineProps<{ page: string; size?: number }>()
</script>

<template>
	<component :is="referenceIcons[page]" v-if="referenceIcons[page]" :size="size ?? 15" class="reference-icon" />
</template>
