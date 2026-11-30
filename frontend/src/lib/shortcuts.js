const DIGIT = /^[1-9]$/;
const LAYER = '[data-keyboard-layer]';
const EDITABLE = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';

export function navKeyIndex(event, count) {
  if (!event || event.defaultPrevented) return null;
  if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return null;
  if (event.isComposing) return null;
  if (!DIGIT.test(event.key)) return null;
  const index = event.key.charCodeAt(0) - 49;
  return index < count ? index : null;
}

export function isSidebarToggleKey(event) {
  if (!event || event.defaultPrevented) return false;
  if (event.altKey || event.shiftKey) return false;
  if (!event.ctrlKey && !event.metaKey) return false;
  return event.key?.toLowerCase() === 'b';
}

export function isEditableFocus(el) {
  if (!el) return false;
  return Boolean(el.closest?.(EDITABLE));
}

export function isLayerOpen() {
  if (document.querySelector(LAYER)) return true;
  return Boolean(document.getElementById('app')?.hasAttribute('inert'));
}

export function isShortcutBlocked(event) {
  if (!event || event.defaultPrevented) return true;
  if (isEditableFocus(document.activeElement)) return true;
  return isLayerOpen();
}
