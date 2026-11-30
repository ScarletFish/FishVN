import { describe, it, expect } from 'vitest';
import { formatHotkey, displayHotkey, isModifierKey, normalizeKey } from './hotkey.js';

function event(key, mods = {}) {
  return {
    key,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...mods,
  };
}

describe('formatHotkey', () => {
  it('按固定顺序拼修饰键与主键', () => {
    expect(formatHotkey(event('m', { ctrlKey: true, altKey: true }))).toBe('Ctrl+Alt+M');
    expect(formatHotkey(event('F12', { ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+F12');
  });

  it('主键大写、特殊键改名', () => {
    expect(formatHotkey(event(' ', { altKey: true }))).toBe('Alt+Space');
    expect(formatHotkey(event('ArrowUp', { ctrlKey: true }))).toBe('Ctrl+Up');
    expect(formatHotkey(event('Escape', { ctrlKey: true }))).toBe('Ctrl+Esc');
  });

  it('只按修饰键不算完成', () => {
    expect(formatHotkey(event('Control', { ctrlKey: true }))).toBe(null);
    expect(formatHotkey(event('Shift', { shiftKey: true }))).toBe(null);
  });

  it('没有修饰键时普通键不算完成，功能键可用', () => {
    expect(formatHotkey(event('m'))).toBe(null);
    expect(formatHotkey(event('F11'))).toBe('F11');
    expect(formatHotkey(event('F12'))).toBe('F12');
  });
});

describe('displayHotkey', () => {
  it('空值返回 null', () => {
    expect(displayHotkey(null)).toBe(null);
    expect(displayHotkey('')).toBe(null);
  });

  it('加号两侧留白便于键帽渲染', () => {
    expect(displayHotkey('Ctrl+Alt+M')).toBe('Ctrl + Alt + M');
  });
});

describe('辅助函数', () => {
  it('识别修饰键', () => {
    expect(isModifierKey('Control')).toBe(true);
    expect(isModifierKey('Meta')).toBe(true);
    expect(isModifierKey('m')).toBe(false);
  });

  it('规范化主键', () => {
    expect(normalizeKey('a')).toBe('A');
    expect(normalizeKey('F5')).toBe('F5');
    expect(normalizeKey('Delete')).toBe('Del');
  });
});
