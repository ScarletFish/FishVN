// @vitest-environment jsdom
import { afterEach, expect, test } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import Menu from './Menu.svelte';
import SelectDd from './SelectDd.svelte';
import SuggestField from './SuggestField.svelte';

let app = null;

afterEach(() => {
  if (app) unmount(app);
  app = null;
  document.body.innerHTML = '';
});

function render(Component, props = {}) {
  const modalRoot = document.createElement('div');
  modalRoot.id = 'modal-root';
  const target = document.createElement('div');
  document.body.append(modalRoot, target);
  app = mount(Component, { target, props });
  flushSync();
  return target;
}

function layerCount() {
  return document.querySelectorAll('[data-keyboard-layer]').length;
}

test('收起状态的下拉不挂键盘层', () => {
  render(SelectDd, { options: [{ value: 'a', label: 'A' }], value: 'a' });

  expect(layerCount()).toBe(0);
});

test('收起状态的操作菜单不挂键盘层', () => {
  render(Menu, { items: [{ label: 'x', onclick: () => {} }] });

  expect(layerCount()).toBe(0);
});

test('建议列表展开时挂层，收起后撤掉', () => {
  const target = render(SuggestField, { options: ['a'] });
  const toggle = target.querySelector('.suggest-field__toggle');

  toggle.click();
  flushSync();
  expect(layerCount()).toBe(1);

  toggle.click();
  flushSync();
  expect(layerCount()).toBe(0);
});

test('下拉展开时挂层', () => {
  const target = render(SelectDd, { options: [{ value: 'a', label: 'A' }], value: 'a' });

  target.querySelector('.select-dd-trigger').click();
  flushSync();

  expect(layerCount()).toBe(1);
});

test('操作菜单展开时挂层', () => {
  const target = render(Menu, { items: [{ label: 'x', onclick: () => {} }] });
  const trigger = target.querySelector('.menu__trigger');

  trigger.dispatchEvent(
    new PointerEvent('pointerdown', { bubbles: true, button: 0, pointerType: 'mouse' }),
  );
  flushSync();

  expect(layerCount()).toBe(1);
});
