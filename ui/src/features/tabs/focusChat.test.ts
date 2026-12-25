import assert from 'node:assert/strict';
import { test } from 'node:test';

import { inOtherField, mayFocusChat, takesTab } from './focusChat.ts';

/** Just enough of an element for the rules. */
function el(opts: { tag?: string; type?: string; field?: boolean; chat?: boolean; switcher?: boolean }): Element {
  return {
    tagName: opts.tag ?? 'INPUT',
    type: opts.type,
    matches: (sel: string) => (sel.includes('.compose') ? !!opts.chat : sel.includes('input') ? opts.field !== false : false),
    closest: (sel: string) => (sel.includes('Quick switcher') && opts.switcher ? {} : null),
  } as unknown as Element;
}

test('focus follows a switch unless a layer is open or another field has it (V107-H15)', () => {
  assert.equal(mayFocusChat({ otherField: false, layerOpen: false }), true);
  assert.equal(mayFocusChat({ otherField: false, layerOpen: true }), false);
  assert.equal(mayFocusChat({ otherField: true, layerOpen: false }), false);
});

test('which focused elements count as typing elsewhere', () => {
  assert.equal(inOtherField(null), false);
  assert.equal(inOtherField(el({ field: false, tag: 'BUTTON' })), false, 'a tab or button');
  assert.equal(inOtherField(el({})), true, 'a text box');
  assert.equal(inOtherField(el({ type: 'checkbox' })), false);
  assert.equal(inOtherField(el({ tag: 'TEXTAREA', chat: true })), false, 'a chat input hands over');
  assert.equal(inOtherField(el({ switcher: true })), false, 'the switcher\'s own search');
});

test('V118-94 only the first plain Tab after a click or switch goes to the chat box', () => {
  const at = { otherField: false, layerOpen: false, armed: true, inChatBox: false, modifier: false };
  assert.equal(takesTab(at), true);
  assert.equal(takesTab({ ...at, armed: false }), false, 'the second Tab');
  assert.equal(takesTab({ ...at, inChatBox: true }), false, 'Tab completes there');
  assert.equal(takesTab({ ...at, modifier: true }), false, 'Shift+Tab');
  assert.equal(takesTab({ ...at, otherField: true }), false, 'typing in a search box');
  assert.equal(takesTab({ ...at, layerOpen: true }), false, 'a dialog or menu is open');
});
