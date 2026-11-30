// @vitest-environment jsdom
import { afterEach, expect, test } from 'vitest';

import {
  navKeyIndex,
  isSidebarToggleKey,
  isEditableFocus,
  isLayerOpen,
  isShortcutBlocked,
} from './shortcuts.js';

function digit(key, extra = {}) {
  return {
    key,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    isComposing: false,
    defaultPrevented: false,
    ...extra,
  };
}

test('数字键从 1 起算给出页序下标', () => {
  expect(navKeyIndex(digit('1'), 6)).toBe(0);
  expect(navKeyIndex(digit('3'), 6)).toBe(2);
  expect(navKeyIndex(digit('6'), 6)).toBe(5);
});

test('超出页数的数字不动作', () => {
  expect(navKeyIndex(digit('7'), 6)).toBeNull();
  expect(navKeyIndex(digit('9'), 6)).toBeNull();
  expect(navKeyIndex(digit('0'), 6)).toBeNull();
  expect(navKeyIndex(digit('4'), 3)).toBeNull();
});

test('带修饰键的数字不动作', () => {
  expect(navKeyIndex(digit('1', { ctrlKey: true }), 6)).toBeNull();
  expect(navKeyIndex(digit('1', { metaKey: true }), 6)).toBeNull();
  expect(navKeyIndex(digit('1', { altKey: true }), 6)).toBeNull();
  expect(navKeyIndex(digit('1', { shiftKey: true }), 6)).toBeNull();
});

test('输入法组合中与已被处理的事件不动作', () => {
  expect(navKeyIndex(digit('1', { isComposing: true }), 6)).toBeNull();
  expect(navKeyIndex(digit('1', { defaultPrevented: true }), 6)).toBeNull();
  expect(navKeyIndex(null, 6)).toBeNull();
});

test('非数字键不动作', () => {
  expect(navKeyIndex(digit('a'), 6)).toBeNull();
  expect(navKeyIndex(digit('ArrowLeft'), 6)).toBeNull();
  expect(navKeyIndex(digit('Enter'), 6)).toBeNull();
});

test('Ctrl+B 与 Cmd+B 切换侧栏，大小写都认', () => {
  expect(isSidebarToggleKey(digit('b', { ctrlKey: true }))).toBe(true);
  expect(isSidebarToggleKey(digit('B', { ctrlKey: true }))).toBe(true);
  expect(isSidebarToggleKey(digit('b', { metaKey: true }))).toBe(true);
});

test('裸 B、带其他修饰键、组合中的 B 都不切换侧栏', () => {
  expect(isSidebarToggleKey(digit('b'))).toBe(false);
  expect(isSidebarToggleKey(digit('b', { ctrlKey: true, altKey: true }))).toBe(false);
  expect(isSidebarToggleKey(digit('b', { ctrlKey: true, shiftKey: true }))).toBe(false);
  expect(isSidebarToggleKey(digit('b', { ctrlKey: true, defaultPrevented: true }))).toBe(false);
  expect(isSidebarToggleKey(null)).toBe(false);
});

function page(html) {
  document.body.innerHTML = html;
  return document.body;
}

afterEach(() => {
  document.body.innerHTML = '';
});

test('可编辑焦点识别输入框、文本域与 contenteditable', () => {
  expect(isEditableFocus(page('<input>').querySelector('input'))).toBe(true);
  expect(isEditableFocus(page('<textarea></textarea>').querySelector('textarea'))).toBe(true);
  expect(isEditableFocus(page('<div contenteditable="true"></div>').firstElementChild)).toBe(true);
  expect(isEditableFocus(page('<div></div>').firstElementChild)).toBe(false);
  expect(isEditableFocus(null)).toBe(false);
});

test('输入框聚焦时快捷键被拦下', () => {
  page('<input>').querySelector('input').focus();

  expect(isShortcutBlocked(digit('1'))).toBe(true);
});

test('浮层存在时快捷键被拦下', () => {
  page('<div data-keyboard-layer=""></div>');

  expect(isShortcutBlocked(digit('1'))).toBe(true);
});

test('背景 inert 时快捷键被拦下', () => {
  page('<div id="app" inert></div>');

  expect(isShortcutBlocked(digit('1'))).toBe(true);
});

test('浮层存在或背景 inert 才算有层', () => {
  page('<div id="app"></div>');
  expect(isLayerOpen()).toBe(false);

  page('<div data-keyboard-layer=""></div>');
  expect(isLayerOpen()).toBe(true);

  page('<div id="app" inert></div>');
  expect(isLayerOpen()).toBe(true);
});

test('已被处理的事件与干净页面', () => {
  page('<div id="app"></div>');

  expect(isShortcutBlocked(digit('1', { defaultPrevented: true }))).toBe(true);
  expect(isShortcutBlocked(null)).toBe(true);
  expect(isShortcutBlocked(digit('1'))).toBe(false);
});
