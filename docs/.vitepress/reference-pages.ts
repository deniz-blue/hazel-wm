export const ungroupedPages = ['globals', 'instruction-budget', 'socket']

export const referenceGroups: [string, string[]][] = [
	['Compositor', ['Wm', 'DataOwner', 'Timer', 'Process']],
	['Values', ['ReadonlyList', 'List', 'Set', 'Point', 'Size', 'Rect', 'Insets', 'Color', 'Animated']],
	['Windows', ['WindowList', 'Window', 'WindowBox', 'WindowStates', 'WindowDragRequest']],
	['Layers and locking', ['LayerList', 'Layer', 'SessionLock', 'LockSurface']],
	['Outputs', ['OutputList', 'Output', 'OutputMode']],
	['Drawing', ['Drawable', 'DrawableRect', 'DrawableText', 'DrawableImage', 'DrawableWindow', 'DrawableContainer', 'DrawableList', 'TextMetrics', 'Font']],
	['Input', ['Input', 'InputDeviceList', 'InputDevice', 'InputCapabilities', 'VirtualDeviceRequest', 'SeatList', 'Seat', 'SeatClipboard', 'ClipboardOffer']],
	['Keyboard', ['Keyboard', 'KeyEvent', 'Modifiers', 'LockKeys', 'Keysym', 'KeysymSet', 'ShortcutsInhibitor']],
	['Pointer', ['Pointer', 'Cursor', 'PointerMoveEvent', 'PointerButtonEvent', 'PointerScrollEvent', 'PointerGestureEvent', 'PointerConstraint', 'MouseButton', 'MouseButtonSet']],
	['Touch', ['TouchEvent']],
]

const pageTitles: Record<string, string> = {
	globals: 'Globals',
	'instruction-budget': 'Instruction budget',
	socket: 'Socket',
}

export const referencePageTitle = (page: string) => pageTitles[page] ?? page
