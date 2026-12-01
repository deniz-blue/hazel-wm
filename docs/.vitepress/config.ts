import { readdirSync } from 'node:fs'
import { defineConfig } from 'vitepress'

const referenceDir = new URL('../reference/', import.meta.url)
const referencePages = readdirSync(referenceDir)
	.filter((file) => file.endsWith('.md') && file !== 'index.md')
	.map((file) => file.slice(0, -3))
const typeNames = referencePages.filter((page) => /^[A-Z]/.test(page))

const referenceGroups: [string, string[]][] = [
	['Basics', ['globals', 'Wm', 'List', 'Set', 'Point', 'Size', 'Rect', 'Insets', 'Color', 'Animated', 'Timer', 'Process', 'instruction-budget', 'socket']],
	['Windows', ['WindowList', 'Window', 'WindowBox', 'WindowStates', 'WindowDragRequest']],
	['Layers and locking', ['LayerList', 'Layer', 'SessionLock', 'LockSurface']],
	['Outputs', ['OutputList', 'Output', 'OutputMode']],
	['Drawing', ['Drawable', 'DrawableRect', 'DrawableText', 'DrawableImage', 'DrawableWindow', 'DrawableList', 'TextMetrics', 'Font']],
	['Input', ['Input', 'InputDeviceList', 'InputDevice', 'InputCapabilities', 'SeatList', 'Seat', 'SeatClipboard', 'ClipboardOffer', 'ShortcutsInhibitor', 'Keyboard', 'KeyEvent', 'Modifiers', 'LockKeys', 'Keysym', 'KeysymSet']],
	['Pointer', ['Pointer', 'Cursor', 'PointerMoveEvent', 'PointerButtonEvent', 'PointerScrollEvent', 'PointerGestureEvent', 'PointerConstraint', 'MouseButton', 'MouseButtonSet']],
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

const pagesWithoutLuaInlineCode = ['reference/index.md', 'reference/socket.md']

function escapeHtml(text: string): string {
	return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

function linkTypeNamesInText(escapedText: string, currentPage: string | undefined): string {
	return escapedText.replace(typeNamePattern, (name) => (name === currentPage ? name : `<a href="/reference/${name}">${name}</a>`))
}

function linkTypeNamesInHtml(html: string, currentPage: string | undefined): string {
	return html.replace(/>([^<]+)</g, (_, text: string) =>
		`>${linkTypeNamesInText(text, currentPage).replace(/^(\s+)(<a href="[^"]+">)/, '$2$1')}<`,
	)
}

function referencePageName(relativePath: string | undefined): string | undefined {
	return relativePath?.match(/^reference\/(.*)\.md$/)?.[1]
}

function memberName(signature: string): string {
	return (
		signature.match(/^"(\w+)" \(/)?.[1] ??
		signature.match(/^[\w.]+:on\("(\w+)"/)?.[1] ??
		signature.match(/^[\w.]+[.:](\w+)/)?.[1] ??
		signature.match(/^(\w+)\(/)?.[1] ??
		signature.split(' -> ')[0]
	)
}

function isInsideLink(tokens: { type: string }[], index: number): boolean {
	let depth = 0
	for (let i = index - 1; i >= 0; i--) {
		if (tokens[i].type === 'link_close') depth++
		if (tokens[i].type === 'link_open' && depth-- === 0) return true
	}
	return false
}

export default defineConfig({
	title: 'Hazel',
	description: 'A Wayland compositor configured in Lua',
	cleanUrls: true,
	themeConfig: {
		nav: [
			{ text: 'Guide', link: '/guide/installation' },
			{ text: 'Reference', link: '/reference/' },
		],
		sidebar: {
			'/guide/': [
				{
					text: 'Guide',
					items: [
						{ text: 'Installation', link: '/guide/installation' },
						{ text: 'Coming from Hyprland or niri', link: '/guide/coming-from' },
						{ text: 'Your first config', link: '/guide/first-config' },
					],
				},
				{
					text: 'Recipes',
					items: [
						{ text: 'Windows', link: '/guide/recipes/windows' },
						{ text: 'Layouts', link: '/guide/recipes/layouts' },
						{ text: 'Input', link: '/guide/recipes/input' },
						{ text: 'Animation', link: '/guide/recipes/animation' },
						{ text: 'Drawing', link: '/guide/recipes/drawing' },
						{ text: 'Outputs', link: '/guide/recipes/outputs' },
						{ text: 'Panels and lock screens', link: '/guide/recipes/panels-and-lock' },
						{ text: 'Session', link: '/guide/recipes/session' },
					],
				},
				{
					text: 'Going further',
					items: [
						{ text: 'Growing a config', link: '/guide/growing' },
						{ text: 'Debugging', link: '/guide/debugging' },
					],
				},
			],
			'/reference/': [
				{ text: 'Reference', link: '/reference/' },
				...referenceGroups.map(([text, pages]) => ({
					text,
					collapsed: false,
					items: pages.map((page) => ({ text: pageTitles[page] ?? page, link: `/reference/${page}` })),
				})),
			],
		},
		outline: [2, 3],
		search: { provider: 'local' },
		socialLinks: [{ icon: 'github', link: 'https://github.com/deniz-blue/hazel-wm' }],
	},
	markdown: {
		config(md) {
			md.core.ruler.push('mark_heading_code', (state) => {
				state.tokens.forEach((token, index) => {
					if (token.type !== 'heading_open') return
					const children = state.tokens[index + 1].children ?? []
					if (token.tag === 'h1') {
						for (const child of children) {
							if (child.type === 'code_inline') child.meta = { ...child.meta, inTitle: true }
						}
					} else if (token.tag === 'h3' && children[0]?.type === 'code_inline') {
						children[0].meta = { ...children[0].meta, outlineName: memberName(children[0].content) }
					}
				})
			})

			const highlight = md.options.highlight!
			const highlightLuaLine = (code: string) =>
				highlight(code, 'lua', '').match(/<span class="line">([\s\S]*)<\/span><\/code>/)![1]

			md.renderer.rules.code_inline = (tokens, index, _options, env) => {
				const content = tokens[index].content
				const relativePath: string | undefined = env.relativePath
				if (tokens[index].meta?.inTitle || isInsideLink(tokens, index)) return `<code>${escapeHtml(content)}</code>`
				if (!relativePath?.startsWith('reference/') || pagesWithoutLuaInlineCode.includes(relativePath)) {
					return `<code>${linkTypeNamesInText(escapeHtml(content), referencePageName(relativePath))}</code>`
				}
				const highlighted = linkTypeNamesInHtml(highlightLuaLine(content), referencePageName(relativePath))
				const outlineName: string | undefined = tokens[index].meta?.outlineName
				if (outlineName === undefined) return `<code class="lua-inline">${highlighted}</code>`
				return `<code class="lua-inline ignore-header">${highlighted}</code><span class="outline-name">${escapeHtml(outlineName)}</span>`
			}

			const renderFence = md.renderer.rules.fence!
			md.renderer.rules.fence = (tokens, index, options, env, self) => {
				const html = renderFence(tokens, index, options, env, self)
				if (tokens[index].info.trim().split(/\s/)[0] !== 'lua') return html
				return html.replace(/(<code>)([\s\S]*)(<\/code>)/, (_, open, code, close) =>
					open + linkTypeNamesInHtml(code, referencePageName(env.relativePath)) + close,
				)
			}
		},
	},
})
