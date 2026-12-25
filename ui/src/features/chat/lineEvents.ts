// What a chat line's parts do, shared by every list of lines (chat, the usercard's logs):
// emote card and emote menu, @mentions, #channels, links and uploads, and the tips over
// badges, links and emoji. The lists delegate their clicks, keys and hovers here.

import { anchorRect } from '../../lib/nameRect';
import { sameTip } from './sameTip';
import { adoptTip, hideTip, lingerTip, previewTip, retitleTip, showTip } from '../../components/tooltip.svelte';
import type { MenuEntry } from '../../components/menu.svelte';
import { popOut } from '../../app/panels';
import type { LinkTarget } from '../../ipc/bindings/LinkTarget';
import { chatIpc } from '../../ipc/chat';
import { systemIpc } from '../../ipc/system';
import { copy } from '../../lib/clipboard';
import { errorText } from '../../lib/errors';
import { formatStamp } from '../../lib/format';
import { hostOf } from '../../lib/host';
import { settings } from '../../lib/settings.svelte';
import { toast } from '../../lib/toast.svelte';
import { readData } from './readData';
import { cardOf } from './cardData';
import { emojiName } from '../emotes/emoji';
import type { CardTarget } from '../emotes/emotes';
import { cancelEmoteMenu, emoteEditMenu } from '../emotes/edit/menu';
import { removeHere } from '../emotes/edit/run';
import { hidden } from '../emotes/hidden.svelte';
import { PREVIEW_PX } from './cardBox';
import { cardsShown, links } from './linkPreviews';
import { flipUnlisted, unlistedBlurred } from '../emotes/unlisted';
import { roomRoute } from './roomRoute';
import { EMOTE_DEF } from '../../components/menus/defs/emote';
import { menuEntries } from '../../components/menus/use';
import { emoteKey } from '../emotes/emotes';
import { emoteLarge } from './urls';

/** The parts `openPart` handles. */
export const PARTS = '[data-user],[data-channel],[data-link],[data-upload],[data-emote]';

export interface LineHost {
  /** The chat the lines are from. */
  channel: string;
  /** The account reading it, `null` when anonymous. */
  account: string | null;
  /** Who sent the line `el` is in. */
  senderOf: (el: HTMLElement) => string | undefined;
  openCard: (t: CardTarget) => void;
  openMenu: (e: MouseEvent, items: MenuEntry[]) => void;
  /** Twitch clips and VODs open in the app (1.19, 1.20, P7) instead of the browser. */
  onlink?: (target: LinkTarget) => void;
}

/** 1.41 The emote under `el`, placed for its card. */
export function emoteAt(el: HTMLElement, host: LineHost): CardTarget | undefined {
  // V114-M50 Made on click from what the element holds (cardData.ts).
  const d = cardOf(el);
  if (!d) return undefined;
  const sender = host.senderOf(el);
  return { ...d, ...(sender && { sender }), rect: anchorRect(el) };
}

/** Runs a click on a line's emote, link, upload, #channel or @name. False for anything else. */
export function openPart(e: MouseEvent, el: HTMLElement, host: LineHost): boolean {
  const d = el.dataset;
  if (d.emote !== undefined) {
    hideTip();
    const t = emoteAt(el, host);
    if (t) host.openCard(t);
  } else if (d.link) {
    e.preventDefault();
    const target = readData<LinkTarget>(d.target);
    if (target && host.onlink) host.onlink(target);
    else systemIpc.openChatLink(d.link).catch((err) => toast.error(errorText(err)));
  } else if (d.upload) {
    e.preventDefault();
    systemIpc.openUpload(d.upload).catch((err) => toast.error(errorText(err)));
  } else if (d.channel) {
    // V102-05 As this chat's account, or anonymously like it.
    hideTip();
    void popOut(roomRoute(d.channel, host.account), `${d.channel} chat`);
  } else if (d.user) {
    chatIpc.openUsercard(host.channel, d.user).catch((err) => toast.error(errorText(err)));
  } else return false;
  return true;
}

/** Enter on a focused emote, name or #channel (they're spans, not buttons) clicks it. */
export function enterClicks(e: KeyboardEvent): void {
  if (e.key !== 'Enter' || e.repeat || e.defaultPrevented) return;
  const el = e.target as HTMLElement;
  if (el.tagName === 'A' || el.tagName === 'BUTTON' || !el.matches?.('[role="button"],[role="link"]')) return;
  e.preventDefault();
  el.click();
}

/** E4 Right-click an emote: card, copy, hide, and 7TV edits (K11 V106-31/32). */
export async function emoteMenu(e: MouseEvent, el: HTMLElement, host: LineHost): Promise<void> {
  e.preventDefault();
  const t = emoteAt(el, host);
  if (!t) return;
  const { emote } = t;
  const { account, channel } = host;
  hideTip();
  const unlisted = el.dataset.unlisted !== undefined;
  const edits = await emoteEditMenu(account, channel, emote, {
    add: (target) => host.openCard({ ...t, edit: { kind: 'add', target } }),
    rename: (here) => host.openCard({ ...t, edit: { kind: 'rename', here } }),
    remove: (h) => void removeHere(account!, channel, emote.id, h),
  });
  // Null: the user moved on or a newer right-click came in.
  if (!edits) return;
  // V110-U66 What shows and where comes from the emote menu's layout (Settings › Menus).
  const key = emoteKey(emote.provider, emote.id);
  const saved = settings.v.emotes.favorites;
  const favorite = saved.some((k) => emoteKey(k.source, k.id) === key);
  host.openMenu(
    e,
    menuEntries(
      EMOTE_DEF,
      {
        name: emote.name,
        unlisted,
        blurred: unlistedBlurred(),
        favorite,
        // V106-31/32 Add, rename, remove; none of it without a 7TV sign-in and an editable channel (Q2, Q6).
        edits,
        act: {
          card: () => host.openCard(t),
          copyName: () => void copy(emote.name, 'Emote name'),
          hide: () => hidden.hide({ source: emote.provider, id: emote.id, name: emote.name }),
          // V102-01 One switch for every unlisted 7TV emote, in every chat.
          blur: flipUnlisted,
          favorite: () =>
            void settings.patch('emotes', {
              favorites: favorite
                ? saved.filter((k) => emoteKey(k.source, k.id) !== key)
                : [...saved, { source: emote.provider, id: emote.id, name: emote.name }],
            }),
          copyLink: () => void copy(emoteLarge(emote.provider, emote.id, 'dark'), 'Link'),
        },
      },
      { values: { chan: channel } },
    ),
  );
}

/** A right-click away from an emote drops a 7TV menu still being read. */
export const notEmote = cancelEmoteMenu;

/** 1.52 Picture widths, Chatterino's sizes. */
const TIPPED = '[data-tip],[data-link],[data-emoji],[data-stamp]';

/** Tips for badges, links (X2, 1.52) and emoji (V102-07) inside `root`. c-4 A line that drops
 *  off, scrolls away or goes with the tab gives no mouseout, so its tip goes with it. */
export function lineTips(root: () => HTMLElement | undefined) {
  let tipEl: HTMLElement | null = null;
  const gone = new MutationObserver(() => tipEl && !tipEl.isConnected && (redrawn(tipEl) || drop()));

  /** V111-02 The newest line is drawn again under a resting pointer (its link resolved, say):
   *  the open tip moves to the new copy instead of closing and showing again (a quick flash). */
  function redrawn(old: HTMLElement): boolean {
    const hovered = [...document.querySelectorAll<HTMLElement>(':hover')].at(-1);
    const next = hovered?.closest<HTMLElement>(TIPPED);
    if (!next || !sameTip(old, next) || !adoptTip(old, next)) return false;
    tipEl = next;
    return true;
  }

  function hold(el: HTMLElement) {
    tipEl = el;
    const r = root();
    if (r) gone.observe(r, { childList: true, subtree: true });
  }

  function drop() {
    if (!tipEl) return;
    tipEl = null;
    gone.disconnect();
    hideTip();
  }

  /** V110-U59 The link's tip stays while the pointer crosses to its buttons; the line's hold ends. */
  function lingerLink() {
    tipEl = null;
    gone.disconnect();
    lingerTip();
  }

  function emojiTip(el: HTMLElement) {
    emojiName(el.dataset.emoji!)
      .then((name) => name && el.matches(':hover') && showTip(el, { label: name }))
      .catch(() => {});
  }

  /** The real domain right away, the final one once redirects are followed; with previews on,
   *  V108-C25 a loading card at once, then the card or "No preview". */
  function linkTip(el: HTMLElement) {
    const url = el.dataset.link!;
    const host = el.dataset.host!;
    const shown = cardsShown();
    // V110-U59 Copy and open sit in the tip, which lingers a moment so the pointer can reach them.
    const actions = [
      { label: 'Copy link', run: () => void copy(url, 'Link') },
      { label: 'Open in browser', run: () => void systemIpc.openChatLink(url).catch((err) => toast.error(errorText(err))) },
    ];
    // V114-42 A link shown as where it leads keeps what was written in its tip.
    const written = el.dataset.orig ? `, written as ${el.dataset.orig}` : '';
    showTip(el, { label: `Opens ${host}${written}`, actions, ...(shown && { card: { state: 'loading' } }) });
    links
      .get(url)
      .then((p) => {
        const finalHost = p?.finalUrl ? hostOf(p.finalUrl) : '';
        if (finalHost && finalHost !== host) retitleTip(el, `Opens ${host}, ends up on ${finalHost}${written}`);
        if (!shown) return;
        if (!p) return previewTip(el, { state: 'none' });
        const thumbWidth = PREVIEW_PX[settings.v.chat.linkThumbnails];
        previewTip(el, { state: 'ready', card: p, thumbWidth, blur: p.nsfw });
      })
      .catch(() => shown && previewTip(el, { state: 'none' }));
  }

  return {
    onmouseover(e: MouseEvent) {
      const el = (e.target as HTMLElement).closest<HTMLElement>(TIPPED);
      if (!el) return;
      hold(el);
      if (el.dataset.link) return linkTip(el);
      if (el.dataset.emoji) return emojiTip(el);
      // V110-C65 A line's time: the full date and time.
      if (el.dataset.stamp) return showTip(el, { label: formatStamp(Number(el.dataset.stamp)) });
      showTip(el, { label: el.dataset.tip ?? '', hint: el.dataset.hint, image: el.dataset.tipImg, paint: el.dataset.tipPaint });
    },
    onmouseout(e: MouseEvent) {
      const from = (e.target as HTMLElement).closest(TIPPED);
      if (!from || from.contains(e.relatedTarget as Node)) return;
      if ((from as HTMLElement).dataset.link) lingerLink();
      else drop();
    },
    drop,
  };
}
