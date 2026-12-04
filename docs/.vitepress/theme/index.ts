import type { Theme } from 'vitepress'
import DefaultTheme from 'vitepress/theme'
import ReferenceIcon from './ReferenceIcon.vue'
import ReferenceIndex from './ReferenceIndex.vue'
import './code-links.css'

export default {
	extends: DefaultTheme,
	enhanceApp({ app }) {
		app.component('ReferenceIcon', ReferenceIcon)
		app.component('ReferenceIndex', ReferenceIndex)
	},
} satisfies Theme
