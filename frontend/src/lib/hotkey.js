const MODIFIER_ORDER = ['Ctrl', 'Alt', 'Shift', 'Win'];

const MODIFIER_KEYS = {
  Control: 'Ctrl',
  Alt: 'Alt',
  Shift: 'Shift',
  Meta: 'Win',
};

const SPECIAL_KEYS = {
  Escape: 'Esc',
  ' ': 'Space',
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
  Delete: 'Del',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
};

function isModifier(key) {
  return key in MODIFIER_KEYS;
}

export function isModifierKey(key) {
  return isModifier(key);
}

export function normalizeKey(key) {
  if (SPECIAL_KEYS[key]) return SPECIAL_KEYS[key];
  if (key.startsWith('F') && /^F\d{1,2}$/.test(key)) return key;
  if (key.length === 1) return key.toUpperCase();
  return key;
}

export function formatHotkey(event) {
  if (isModifier(event.key)) return null;
  const modifiers = new Set();
  if (event.ctrlKey) modifiers.add('Ctrl');
  if (event.altKey) modifiers.add('Alt');
  if (event.shiftKey) modifiers.add('Shift');
  if (event.metaKey) modifiers.add('Win');
  const parts = MODIFIER_ORDER.filter((m) => modifiers.has(m));
  const key = normalizeKey(event.key);
  if (parts.length === 0 && !/^F\d{1,2}$/.test(key)) return null;
  parts.push(key);
  return parts.join('+');
}

export function displayHotkey(binding) {
  if (!binding) return null;
  return binding
    .split('+')
    .map((part) => part.trim())
    .filter(Boolean)
    .join(' + ');
}
