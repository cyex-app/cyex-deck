// V113-07 Something above the message box can take over its send for a while (the resub
// share): Enter and the send button hand the box's text to `run` instead of chat, empty text
// included. Escape or the owner's own close calls `cancel`.

import type { IconName } from '../../components/icons';

export interface SendOverride {
  /** The send button's label and tooltip, e.g. "Share". */
  label: string;
  icon: IconName;
  /** The empty box's placeholder; also its name for screen readers. */
  placeholder: string;
  /** Gets the trimmed text. Throws to keep the text; the box shows the error. */
  run: (text: string) => Promise<void>;
  cancel: () => void;
}
