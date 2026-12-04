<script setup lang="ts">
import { withBase } from 'vitepress'
import { referenceGroups, referencePageTitle, ungroupedPages } from '../reference-pages'
import ReferenceIcon from './ReferenceIcon.vue'

const sections: [string, string[]][] = [['', ungroupedPages], ...referenceGroups]
</script>

<template>
	<template v-for="[group, pages] in sections" :key="group">
		<h2 v-if="group">{{ group }}</h2>
		<p class="reference-links">
			<a v-for="page in pages" :key="page" :href="withBase(`/reference/${page}`)">
				<code><ReferenceIcon :page="page" />{{ referencePageTitle(page) }}</code>
			</a>
		</p>
	</template>
</template>

<style scoped>
.reference-links {
	display: flex;
	flex-wrap: wrap;
	gap: 8px;
}

.reference-links code {
	display: inline-flex;
	align-items: center;
	gap: 6px;
}
</style>
