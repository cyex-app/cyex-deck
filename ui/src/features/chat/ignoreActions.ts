// V118-30 Ignores or allows someone's highlights from the usercard, the name menu and Settings. Only
// a setting, so it needs no open chat. Both can be undone from the toast.

import { settings } from '../../lib/settings.svelte';
import { toast } from '../../lib/toast.svelte';
import { CAPS } from '../settings/rules/caps';
import { isIgnored, type Who, withIgnored, withoutIgnored } from './ignoredHighlights';
import { withUndo } from './undo';

const now = () => settings.v.highlights;

function put(w: Who): boolean {
  if (isIgnored(now(), w)) return false;
  const next = withIgnored(now(), w, CAPS.names);
  if (!next) {
    toast.info(`${CAPS.names} at most. Allow someone again first.`);
    return false;
  }
  void settings.patch('highlights', next);
  return true;
}
const take = (w: Who) => void settings.patch('highlights', withoutIgnored(now(), w));

export const ignoreHighlights = (w: Who) => withUndo(`${w.login}’s highlights are ignored.`, () => put(w), () => take(w));
export const allowHighlights = (w: Who) => withUndo(`${w.login}’s highlights are allowed again.`, () => take(w), () => put(w));
