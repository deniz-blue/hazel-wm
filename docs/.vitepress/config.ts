import { readdirSync } from 'node:fs'
import { defineConfig } from 'vitepress'

const referenceDir = new URL('../reference/', import.meta.url)
const referencePages = readdirSync(referenceDir)
	.filter((file) => file.endsWith('.md') && file !== 'index.md')
	.map((file) => file.slice(0, -3))
const typeNames = referencePages.filter((page) => /^[A-Z]/.test(page))

const referenceGroups: [string, string[]][] = [
	['Basics', ['globals', 'Wm', 'List', 'Point', 'Size', 'Rect', 'Animated', 'Timer', 'Process', 'instruction-budget', 'socket']],
	['Windows', ['WindowList', 'Window', 'WindowBox', 'WindowStates', 'WindowDragRequest']],
	['Layers and locking', ['LayerList', 'Layer', 'SessionLock', 'LockSurface']],
	['Outputs', ['OutputList', 'Output', 'OutputMode']],
	['Drawing', ['Drawable', 'DrawableList', 'Text', 'TextMetrics', 'Font']],
	['Input', ['Input', 'SeatList', 'Seat', 'SeatClipboard', 'ClipboardOffer', 'ShortcutsInhibitor', 'Keyboard', 'KeyEvent', 'Modifiers', 'Keysym']],
	['Pointer', ['Pointer', 'Cursor', 'PointerMoveEvent', 'PointerButtonEvent', 'PointerScrollEvent', 'PointerGestureEvent', 'PointerConstraint', 'MouseButton']],
]

const grouped = referenceGroups.flatMap(([, pages]) => pages)
const unlisted = referencePages.filter((page) => !grouped.includes(page))
const missing = grouped.filter((page) => !referencePages.includes(page))
if (unlisted.length || missing.length) {
	throw new Error(`reference sidebar is out of date: not listed ${unlisted.join(', ') || '-'}; no page for ${missing.join(', ') || '-'}`)
}

const pageTitles: Record<string, string> = {
	globals: 'Globals',
	Animated: 'Animated values',
	'instruction-budget': 'Instruction budget',
	socket: 'Socket',
}

const typeNamePattern = new RegExp(`\\b(${typeNames.join('|')})\\b`, 'g')

function escapeHtml(text: string): string {
	return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

export default defineConfig({
	title: 'Hazel',
	description: 'A Wayland compositor configured in Lua',
	cleanUrls: true,
	themeConfig: {
		nav: [
			{ text: 'Guide', link: '/guide/running' },
			{ text: 'Reference', link: '/reference/' },
		],
		sidebar: [
			{
				text: 'Guide',
				items: [
					{ text: 'Running Hazel', link: '/guide/running' },
					{ text: 'The config directory', link: '/guide/config' },
				],
			},
			{ text: 'Reference', link: '/reference/' },
			...referenceGroups.map(([text, pages]) => ({
				text,
				collapsed: false,
				items: pages.map((page) => ({ text: pageTitles[page] ?? page, link: `/reference/${page}` })),
			})),
		],
		outline: 'deep',
		search: { provider: 'local' },
		socialLinks: [{ icon: 'github', link: 'https://github.com/deniz-blue/hazel-wm' }],
	},
	markdown: {
		config(md) {
			md.renderer.rules.code_inline = (tokens, index, _options, env) => {
				const currentPage = env.relativePath?.replace(/^reference\/(.*)\.md$/, '$1')
				const html = escapeHtml(tokens[index].content).replace(typeNamePattern, (name) =>
					name === currentPage ? name : `<a href="/reference/${name}">${name}</a>`,
				)
				return `<code>${html}</code>`
			}
		},
	},
})
