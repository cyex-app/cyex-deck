<!-- One chat line (1.8, 1.9): user message, notice or system line. Name colors are
     readable per theme (C8); deleted lines follow the C14 setting. Highlights (2.6),
     repeat counts (C2), near-duplicates (F6), the app it came from (C26), translations
     (C17), power-ups (1.42), link cards (C30) and inline whispers (1.26). -->
<script lang="ts">
  import { imgDecoding } from '../../lib/platform';
  import { getContext } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import type { ChatMessage } from '../../ipc/bindings/ChatMessage';
  import type { Look } from '../../ipc/bindings/Look';
  import { foldPresence } from './presenceFold';
  import { formatDuration, formatNumber, formatTime } from '../../lib/format';
  import { uniqueKeys } from '../../lib/keys';
  import { MOD_ROLE_NOTE, modButtonsFor, takesModRole, type LineMod } from '../modview/lineMod';
  import { goneBy, goneNote } from './gone';
  import { settings } from '../../lib/settings.svelte';
  import { streamer } from '../../lib/streamer.svelte';
  import { looks } from '../emotes/looks.svelte';
  import { wornFont } from '../emotes/nameFont';
  import { wornPaint } from '../emotes/wornPaint';
  import Badges from './Badges.svelte';
  import Body from './Body.svelte';
  import { CLIENTS, COSMIC, effectOf, highlightStyle } from './highlight';
  import HeldLine from './HeldLine.svelte';
  import LinkCard from './LinkCard.svelte';
  import { notifyEvents } from '../../ipc/notify';
  import { fxSleep } from './fxSleep';
  import { isHot, isPicked } from './hover.svelte';
  import { HOVER_OWNER } from './hoverOwner';
  import { replyParentName, shownName } from './names';
  import { replyPlace } from './replySpot';
  import { ownNameColor } from './ownColor';
  import { foldRecipients } from './recipients';
  import { splitEmote, splitNames } from './noticeNames';
  import ChatEmote from './ChatEmote.svelte';
  import type { Fragment } from '../../ipc/bindings/Fragment';
  import { lineBadges } from './sharedBadges';
  import { catalogs } from './catalog.svelte';
  import { lineStacks } from './stacked';
  import { uploadLine } from './upload';

  interface Props {
    m: ChatMessage;
    channel: string;
    /** Show the reply button on hover. */
    canReply?: boolean;
    /** In the whispers view: no "Whisper" label over each line. */
    inWhispers?: boolean;
    /** V101-01 The tinted one of alternating lines. */
    stripe?: boolean;
    /** 1.57 Set only where this account moderates the chat. */
    mod?: LineMod | null;
    /** V1051-03 The cosmetics preview: draw this look instead of the sender's. */
    look?: Look | null;
    /** V109-C01 The thread view: no "Replying to" row for a reply to this line (it is shown just above). */
    replyHidden?: string;
  }

  let { m, channel, canReply = false, inWhispers = false, stripe = false, mod = null, look, replyHidden }: Props = $props();

  /** The hover buttons exist only under the pointer (or the keyboard's pick, F54): a long history has none to carry. */
  const hoverOwner = getContext<symbol | undefined>(HOVER_OWNER);
  const hot = $derived(isHot(m.id, hoverOwner));
  const picked = $derived(isPicked(m.id, hoverOwner));

  const c = $derived(settings.v.chat);
  const has = (flag: ChatMessage['flags'][number]) => m.flags.includes(flag);
  const sender = $derived(m.sender);
  const name = $derived(sender ? shownName(sender, c.names, c.users[sender.id]) : null);
  const replyParent = $derived(m.reply ? replyParentName(m.reply, c.names) : '');
  const action = $derived(has('action'));
  const deleted = $derived(has('deleted'));
  const notice = $derived(m.notice);
  /** V107-R34 "(deleted)", "(timed out by Kuni)": after the text while it stays visible. */
  const gone = $derived(deleted && c.deleted !== 'hidden' ? goneNote(m.gone) : '');
  /** V111-16 The same note with the mod's name cut out, to open their usercard. */
  const goneMod = $derived(gone ? goneBy(m.gone) : null);
  /** V105-11 Our own upload line: both links are clickable. */
  const upLine = $derived(notice && !sender && notice.kind === 'info' ? uploadLine(notice.text) : null);
  const time = $derived(c.timestamps.show ? formatTime(new Date(m.ts), c.timestamps) : '');
  // V108-N08 Your own colour for them wins over theirs.
  const nameColor = $derived(sender ? (ownNameColor(c.users[sender.id]?.color) ?? sender.color) : null);
  const colorVars = $derived(nameColor ? `--cd:${nameColor.dark};--cl:${nameColor.light}` : '');
  /** 1.37 The sender's 7TV paint, as a class, and its name for a tip (V101-36). */
  const worn = $derived(sender ? (look !== undefined ? look : looks.look(sender.id)) : null);
  const paintId = $derived(wornPaint(worn, c));
  const paint = $derived(looks.paintClass(paintId));
  const paintName = $derived(paint ? looks.paintName(paintId) : null);
  /** V118-97 Their cyex.tv name font, once it's loaded. */
  const font = $derived(name ? looks.fontFamily(wornFont(worn, name.name, c)) : null);
  const recipients = $derived(notice?.recipients ?? []);
  let recipientsOpen = $state(false);
  const fold = $derived(foldRecipients(recipients, recipientsOpen));
  // V108-C11 The gifter and a lone recipient in the text open their usercard.
  const noticeParts = $derived(notice?.links.length ? splitNames(notice.text, notice.links) : null);
  // C37 V108-C03 Joins and parts: each name opens its usercard.
  const presence = $derived(notice?.presence);
  // V111-01 An emote-change line shows the emote after its name, like a chat emote (tip and card too).
  const noticeEmote = $derived(notice?.emote);
  const emoteParts = $derived(noticeEmote ? splitEmote(notice!.text, noticeEmote.name) : null);
  const emoteFragment = $derived<Extract<Fragment, { t: 'emote' }> | null>(
    noticeEmote
      ? { t: 'emote', provider: noticeEmote.provider, id: noticeEmote.id, name: noticeEmote.name, animated: noticeEmote.animated || undefined, size: noticeEmote.size }
      : null,
  );
  /** V110-F84 Names repeat in a long join list; a keyed each throws on a repeat. */
  const presenceKeys = $derived(uniqueKeys(presence?.names ?? [], (login) => login));
  // V111-07 With "Minimize join/part messages" on, a long list shows 5 names and a Show more / Show less toggle (per line).
  let presenceOpen = $state(false);
  const presenceFold = $derived(foldPresence(presence?.names ?? [], c.minimizePresence, presenceOpen));
  const hl = $derived(highlightStyle(m));
  /** V114-09 Monitored or restricted sender (mods only: the flag comes with the mod role). */
  const lowTrust = $derived(has('restricted') ? 'restricted' : has('monitored') ? 'monitored' : null);
  /** V107-Mj Zalgo stays inside its line. */
  const stacked = $derived(lineStacks(m.body, notice?.text, m.sender?.display, m.reply?.parentDisplay, m.reply?.parentBody));
  const client = $derived(c.showClient && m.client ? CLIENTS[m.client] : null);
  /** V108-N12 A Shared Chat line from another channel: that channel, once its room is read. */
  const from = $derived(m.source ? catalogs.room(m.source.roomId) : undefined);
  const effect = $derived(c.effects ? effectOf(m) : null);
  /** 1.26 A whisper shown in a chat: who it's with, for the label and a click. */
  const whisperWith = $derived(has('whisper') && !inWhispers ? (m.whisperTo ?? sender?.login ?? null) : null);
  /** V101-34 Any chat message can be pinned, a mod's or the broadcaster's too. */
  const canPin = $derived(!!mod && !!sender && !notice && !deleted && !has('history'));
  /** V101-33 Mod mode's buttons, for people this account can act on. */
  const modButtons = $derived(!notice && modButtonsFor(mod, sender, channel));
  /** V107-R44 Every line keeps all its buttons, a deleted one's (timed out, banned) too. */
  const slots = $derived(modButtons && mod ? mod.slots : []);
  /** V107-R44 The broadcaster's timeout or ban on a mod takes the mod role: said in the tip. */
  const roleNote = $derived(slots.length && takesModRole(mod, sender, channel) ? MOD_ROLE_NOTE : undefined);
  /** C30 The first link, for a card under the message. V110-C66 Trusted links only (`embed`).
   *  V110-F45 A deleted or timed-out line loses its card; Strike and Faded keep only the text. */
  const firstLink = $derived(
    c.linkCards && c.linkPreviews && !deleted && !streamer.hides('hideLinkPreviews')
      ? m.body.find((f) => f.t === 'link' && f.embed && !f.target)
      : undefined,
  );
</script>

<!-- Hover buttons are drawn for the line under the pointer (hover.svelte.ts). -->
<div
  class="line kind-{notice?.kind ?? 'chat'} {hl.cls}"
  class:stripe
  class:hot
  class:picked
  class:history={has('history')}
  class:similar={has('similar')}
  class:lt={!!lowTrust && settings.v.highlights.lowTrustTint && !hl.cls}
  class:lt-restricted={lowTrust === 'restricted'}
  class:effect={!!effect}
  class:del-strike={deleted && c.deleted === 'strike'}
  class:del-faded={deleted && c.deleted === 'faded'}
  class:del-hidden={deleted && c.deleted === 'hidden'}
  class:system={notice && !sender}
  class:whisper={!!whisperWith}
  class:stacked
  data-id={m.id}
  style="{colorVars};{hl.vars}"
>
  {#if effect}<div class="fx fx-{effect}" aria-hidden="true" use:fxSleep>
      {#if effect === 'cosmic-abyss'}<video src={COSMIC} autoplay loop muted playsinline></video>{/if}
    </div>{/if}
  {#if whisperWith}
    <div class="context" data-whisper={whisperWith}>
      <Icon name="whisper" size={12} />
      <span>{m.whisperTo ? `Whisper to ${m.whisperTo}` : 'Whisper'}</span>
    </div>
  {:else if m.reply && m.reply.parentId !== replyHidden}
    <!-- V109-C01 A click opens the thread; Shift+click still jumps to the line it answers. -->
    <div class="context" data-jump={m.reply.parentId} data-thread={m.reply.threadId}>
      <Icon name="replied" size={12} />
      <span>Replying to <b>@{replyParent}</b>: <bdi>{m.reply.parentBody}</bdi></span>
    </div>
  {/if}
  <!-- V105-06 A first message can also be a reply: both show. -->
  {#if has('firstMessage')}
    <div class="context">First message</div>
  {/if}
  {#if m.reward}
    <div class="context reward">
      <Icon name="points" size={12} />
      <span>{#if m.reward.title}Redeemed <b>{m.reward.title}</b>{#if m.reward.cost}{" · "}{formatNumber(m.reward.cost)}{/if}{:else}Redeemed a reward{/if}</span>
    </div>
  {/if}
  {#if notice?.held}
    <!-- V111-17 AutoMod held it: Approve and Deny where this account moderates. -->
    <HeldLine held={notice.held} {channel} account={mod?.me ?? null} {time} ts={m.ts} />
  {:else if notice}
    <!-- V111-30 A send that didn't go through ends in its text, Retry where it can help, and Copy. -->
    <div class="notice-text">
      {#if !sender && time}<span class="ts" data-stamp={m.ts}>{time}</span>{/if}{#if upLine}Uploaded <a class="up" href={upLine.link} data-upload={upLine.link}>{upLine.link}</a>{#if upLine.deletion}
        · delete: <a class="up" href={upLine.deletion} data-upload={upLine.deletion}>{upLine.deletion}</a>{/if}{:else if presence}{presence.joined ? 'joined: ' : 'parted: '}{#each presenceFold.shown as login, i (presenceKeys[i])}{i ? ', ' : ''}<span
            class="who"
            role="link"
            tabindex="-1"
            data-user={login}>{login}</span
          >{/each}{#if presenceFold.toggle}{' '}<button class="more presence-toggle" aria-expanded={presenceOpen} aria-label={presenceOpen ? 'Show less' : `Show more: ${formatNumber(presenceFold.hidden)} names`} onclick={() => (presenceOpen = !presenceOpen)}>{presenceFold.toggle}</button>{/if}{:else if emoteParts && emoteFragment}{emoteParts[0]}<span class="notice-emote"><ChatEmote f={emoteFragment} bare /></span>{emoteParts[1]}{:else if noticeParts}{#each noticeParts as p}{#if p.login}<span class="who" class:tint={!!p.color} style={p.color ? `--cd:${p.color.dark};--cl:${p.color.light}` : undefined} role="link" tabindex="-1" data-user={p.login}>{p.text}</span
          >{:else}{p.text}{/if}{/each}{:else}{notice.text}{/if}{#if notice.action === 'signIn'}{' '}<button
          class="more"
          onclick={() => void notifyEvents.open({ kind: 'settings', page: 'accounts' })}>Sign in again</button
        >{/if}{#if notice.unsent}{' '}<span class="unsent">“<bdi>{notice.unsent.text}</bdi>”</span>{#if notice.unsent.retry}<button class="more" data-retry>Retry</button
          >{/if}<button class="more" data-unsent-copy>Copy</button>{/if}
    </div>
    {#if recipients.length && c.giftSubs === 'names'}
      <!-- C16 V114-36 A row of who got a sub, a long list folded. "One summary" leaves it out. -->
      <div class="recipients">{#each fold.shown as r, i (i)}<div class="rcp">{#if r.login}<span class="who" role="link" tabindex="-1" data-user={r.login}>{r.name}</span>{:else}{r.name}{/if}</div>{/each}{#if fold.hidden}<button class="more fold" onclick={() => (recipientsOpen = true)}>+{formatNumber(fold.hidden)} more</button>{/if}</div>
    {/if}
  {/if}
  {#if m.plugin && !sender && !notice}
    <!-- S7 A plugin's line: always its mark, never a name. -->
    <div class="msg">
      {#if time}<span class="ts" data-stamp={m.ts}>{time}</span>{/if}
      <span class="from-plugin" data-tip="From {m.plugin.name}" data-hint="A plugin"><Icon name="puzzle" size={12} /></span>
      <span class="body"><Body fragments={m.body} {channel} /></span>
    </div>
  {/if}
  {#if sender && name && (!notice || m.body.length)}
    <div class="msg">
      {#if slots.length}
        <span class="mods" data-login={sender.login}>
          {#each slots as s (s.key)}
            {#if s.kind === 'timeout'}
              <button
                class="mb"
                class:len={s.short}
                aria-label="Time out {formatDuration(s.secs)}"
                data-mod="timeout"
                data-secs={s.secs}
                data-tip="Time out {formatDuration(s.secs)}"
                data-hint={roleNote}
                >{#if s.short}{formatDuration(s.secs).replace(' ', '')}{:else}<Icon name="clock" size={13} />{/if}</button
              >
            {:else if s.kind === 'delete'}
              <button class="mb" aria-label="Delete" data-mod="delete" data-tip="Delete"><Icon name="trash" size={13} /></button>
            {:else if s.kind === 'warn'}
              <button class="mb" aria-label="Warn" data-mod="warn" data-tip="Warn"><Icon name="alert" size={13} /></button>
            {:else if s.kind === 'unban'}
              <button class="mb" aria-label="Unban" data-mod="unban" data-tip="Unban"><Icon name="undo" size={13} /></button>
            {:else}
              <button class="mb ban" aria-label="Ban" data-mod="ban" data-tip="Ban" data-hint={roleNote}><Icon name="gavel" size={13} /></button>
            {/if}
          {/each}
        </span>
      {/if}
      {#if time}<span class="ts" data-stamp={m.ts}>{time}</span>{/if}
      {#if lowTrust}<span
          class="lowtrust"
          data-tip={lowTrust === 'restricted' ? 'Restricted: only mods see their messages' : 'Monitored: their messages are marked for mods'}
          ><Icon name={lowTrust === 'restricted' ? 'shield' : 'eye'} size={12} /></span
        >{/if}
      {#if client}<span class="client" data-tip={client.label}><Icon name={client.icon} size={12} /></span>{/if}
      {#if m.source}<!-- V108-N12 Which channel of the shared chat it was sent in. -->{#if from?.avatar}<img
            class="from"
            src={from.avatar}
            alt=""
            data-tip="Message from {from.name}"
            loading="lazy"
            decoding={imgDecoding()}
          />{:else}<span class="from" data-tip={from ? `Message from ${from.name}` : 'Message from another channel'}></span>{/if}{/if}
      <Badges badges={lineBadges(m.source, sender.badges)} {channel} userId={sender.id} login={inWhispers || has('whisper') ? undefined : sender.login} {look} /><!-- V118-101 No space here: the last badge's gap is the one between badges. --><span
        class="name {paint ?? ''}"
        class:painted={!!paint}
        class:fonted={!!font}
        style:--nf={font}
        role="link"
        tabindex="-1"
        data-user={sender.login}
        data-tip={paintName}
        data-tip-paint={paintName ? paint : null}>{name.name}</span
      >{#if name.extra}<span class="extra">{` (${name.extra})`}</span>{/if}{#if !action}<span class="colon">{': '}</span>{:else}{' '}{/if}<span
        class="body"
        class:action
        dir="auto"><Body fragments={m.body} {channel} giant={has('gigantified')} words={m.highlight?.words} /></span
      >{#if m.repeat}<span class="repeat" data-tip="Said {m.repeat} times in a row">×{m.repeat}</span>{/if}{#if gone}<span
          class="gone">{#if goneMod}{goneMod.head}<span class="who" role="link" tabindex="-1" data-user={goneMod.login}>{goneMod.name}</span>{goneMod.tail}{:else}{gone}{/if}</span
        >{/if}{#if hot && canReply && !notice}<!-- V116-04 Right after the last character: an empty anchor, so nothing rewraps or grows (replySpot.ts). --><span
          class="end-reply"><button aria-label="Reply" data-reply={m.id} data-tip="Reply" use:replyPlace><Icon name="reply" size={12} /></button></span
        >{/if}
    </div>
  {/if}
  {#if m.translation}
    <div class="translation" data-tip="Translated from {m.translation.from || 'another language'}">
      <Icon name="languages" size={12} />{m.translation.text}
    </div>
  {/if}
  {#if firstLink?.t === 'link'}<LinkCard url={firstLink.url} />{/if}
  {#if hot && canPin}
    <!-- V108-F51 One small square bar on the row's top right edge, over the line above like 7TV's.
         V116-04 Pin only: Reply follows the text. -->
    <div class="acts">
      <button aria-label="Pin" data-pin={m.id} data-tip="Pin"><Icon name="pin" size={12} /></button>
    </div>
  {/if}
</div>

<style>
  .line {
    position: relative;
    padding: 2px 10px;
    /* Text rows are normal height; a row with an emote grows to fit it (the emote sits on
       the text's middle, margins off; V111-43 below). */
    font: var(--chat-size) / var(--lh) var(--chat-font);
    overflow-wrap: anywhere;
    -webkit-user-select: text;
    user-select: text;
    content-visibility: auto;
    contain-intrinsic-size: auto calc(1.45 * var(--chat-size) + 4px);
  }
  /* V118-09 Not in WebKitGTK: when the chat jumps by several lines, the ones coming into view stay
     empty for two frames (the chat flickered: 30 times in 25 s of busy chat). Drawing them all also
     costs less there, 31 % of a core against 41 %. */
  :global(:root[data-os='linux']) .line {
    content-visibility: visible;
    contain: layout style;
  }
  /* V113-25 1px above and below each scaled picture (an emote, a stack of zero-width emotes, a
     slide box, an emoji), so pictures on rows next to each other keep a 2px gap at any emote
     scale (user). The line box holds the margins, so the gap holds in wrapped rows too.
     V113-26 Text next to a taller picture: centred on it, or on its bottom edge (Chatterino's
     rows are bottom-aligned): text-bottom puts the picture's margin edge on the text's lowest
     point, so the text keeps its place in the row and the picture rises like a big letter. */
  .line :global(.emote:not(.stack > .emote, .slide-box > .emote)),
  .line :global(.stack),
  .line :global(.slide-box:not(.stack > .slide-box)),
  .line :global(.emoji > .emoji-img) {
    margin: 1px 0;
    vertical-align: middle;
  }
  :global(:root[data-emote-text='bottom']) .line :global(:is(.emote:not(.stack > .emote, .slide-box > .emote), .stack, .slide-box:not(.stack > .slide-box), .emoji > .emoji-img)) {
    vertical-align: text-bottom;
  }
  /* V113-25 redrawLines.ts: every line draws once after a size change. */
  :global(:root[data-lines-all]) .line {
    content-visibility: visible;
  }
  /* V111-43 A row with a full-size emote drops its 2px top and bottom padding: the emote
     already gives it room, and the row stays 4px taller than a text row instead of 8px, so the
     gaps between messages stop jumping. Never shorter than a text row (small emote size).
     Nothing leaves its own row; the pictures' own 1px margins keep rows apart (V113-25).
     V111-44 A shorter emote (very wide or small) keeps the padding, like a smiley.
     V113-26 Bottom keeps the 2px under the row, so text sits as far from the row's bottom as in
     a text row and baselines don't jump; the picture only adds height above. */
  .line:not(.effect):has(:global(img.emote:not(.smiley, .short))) {
    padding-block: 0;
    min-height: calc(1.45 * var(--chat-size) + 4px);
  }
  :global(:root[data-emote-text='bottom']) .line:not(.effect):has(:global(img.emote:not(.smiley, .short))) {
    padding-bottom: 2px;
  }
  /* V107-Mj Zalgo (a long run of combining marks) is cut at the line's edge, top and
     bottom only. Just these lines: a bouncing or turned emote may leave its line. */
  .stacked {
    overflow-x: visible;
    overflow-y: clip;
  }
  /* V101-01 Alternating lines (2.1): the stripe stays with its line (stripes.ts). */
  .stripe {
    background: var(--row-alt);
  }
  .line:hover,
  .line.hot {
    background: var(--row-hover);
  }
  /* V108-F60a The line picked with the keyboard: the selection tint (like a chosen whisper
     thread), a step stronger so it reads apart from plain hover. */
  .line.picked {
    background: var(--accent-wash);
  }
  .ts {
    margin-right: 6px;
    color: var(--dim);
    font-size: 0.85em;
    font-variant-numeric: tabular-nums;
  }
  .name {
    color: color-mix(in srgb, var(--cd) var(--name-own), var(--text));
    font-weight: 700;
    cursor: pointer;
  }
  :global(:root[data-theme='light']) .name,
  :global(:root[data-theme='light']) .action {
    color: color-mix(in srgb, var(--cl) var(--name-own), var(--text));
  }
  .name:hover {
    text-decoration: underline;
  }
  .extra {
    color: var(--dim);
    font-size: 0.9em;
  }
  .from-plugin {
    display: inline-flex;
    margin-right: 4px;
    color: var(--dim);
    vertical-align: -1px;
  }
  .action {
    color: color-mix(in srgb, var(--cd) var(--name-own), var(--text));
  }
  .context {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--dim);
    font-size: 0.85em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .context span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .context[data-jump],
  .context[data-whisper] {
    cursor: pointer;
  }
  .context[data-jump]:hover,
  .context[data-whisper]:hover {
    color: var(--muted);
  }
  /* V106-29 The reply mark grows with the chat text. */
  .context[data-jump] > :global(svg) {
    width: 1.15em;
    height: 1.15em;
  }
  .whisper {
    background: color-mix(in srgb, var(--cyan) 7%, transparent);
  }
  .reward {
    color: var(--twitch);
  }
  .reward > :global(svg) {
    flex: none;
  }
  .notice-text {
    color: var(--muted);
  }
  .up {
    color: var(--accent-text);
    text-decoration: none;
    word-break: break-all;
  }
  .up:hover {
    text-decoration: underline;
  }
  .recipients {
    margin: 2px 0 0;
    padding: 0 0 0 10px;
    color: var(--dim);
    line-height: calc(1.3 + var(--lh-add));
    overflow-wrap: anywhere;
  }
  .recipients .rcp {
    overflow-wrap: anywhere;
  }
  .recipients .fold {
    margin: 0;
  }
  .more {
    margin: 2px 0 0 10px;
    padding: 0 4px;
    border: 0;
    border-radius: var(--r-control);
    background: none;
    color: var(--dim);
    font: inherit;
    cursor: pointer;
  }
  .more:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  /* V111-07 Sits in the line's text, after the names. */
  .presence-toggle {
    margin: 0 0 0 2px;
  }
  .who {
    cursor: pointer;
  }
  .who:hover {
    text-decoration: underline;
  }
  /* V111-16 A name in a mod line keeps its chat colour. */
  .who.tint {
    color: color-mix(in srgb, var(--cd) var(--name-own), var(--text));
  }
  :global(:root[data-theme='light']) .who.tint {
    color: color-mix(in srgb, var(--cl) var(--name-own), var(--text));
  }
  /* V111-01 The emote of an emote-change line: a hair of room, no space in the text. */
  .notice-emote {
    margin-inline: 0.3em 0.1em;
  }
  .system .notice-text {
    color: var(--dim);
  }
  .kind-sub,
  .kind-gift,
  .kind-raid,
  .kind-announcement,
  .kind-bits,
  .kind-milestone,
  .kind-redemption {
    /* V110-A35 One colour for the event lines: the highlight setting's (--hl) when set, else the Twitch purple.
       V113-09 A tint only, no side bar (user: no coloured left bars anywhere). */
    background: color-mix(in srgb, var(--hl, var(--twitch)) 7%, transparent);
  }
  .kind-sub .notice-text,
  .kind-gift .notice-text,
  .kind-raid .notice-text,
  .kind-announcement .notice-text {
    color: var(--text);
    font-weight: 600;
  }
  .kind-error .notice-text {
    color: var(--red);
  }
  /* V111-30 The text that didn't go out, readable inside the red line. */
  .unsent {
    color: var(--text);
    overflow-wrap: anywhere;
  }
  /* 2.6 Highlights: a rule's own color, or the kind's. V113-09 A tint only, no side rail. */
  .hl {
    background: color-mix(in srgb, var(--hl) 18%, transparent);
  }
  /* V110-F93 Windows contrast themes drop the tint: a real border keeps a highlighted chat line
     apart (3px less padding, so the text stays where it is). The only side bar left, for contrast themes. */
  @media (forced-colors: active) {
    .hl.kind-chat {
      border-left: 3px solid Highlight;
      padding-left: 7px;
    }
  }
  .hl-mention {
    --hl: var(--hl-mention);
  }
  .hl-rule {
    --hl: var(--hl-rule);
  }
  .hl-firstMessage {
    --hl: var(--hl-first);
  }
  .hl-redeemed,
  .hl-sub,
  .hl-announcement {
    --hl: var(--twitch);
  }
  .hl-watchStreak {
    --hl: var(--cyan);
  }
  .hl-own {
    --hl: var(--accent-hover);
  }
  /* V114-09 A tint only, never a side bar; a highlight's own tint wins. */
  .lt {
    background: color-mix(in srgb, var(--yellow) 14%, transparent);
  }
  .lt.lt-restricted {
    background: color-mix(in srgb, var(--red) 14%, transparent);
  }
  .lowtrust {
    display: inline-flex;
    margin-right: 4px;
    vertical-align: -1px;
    color: var(--dim);
  }
  .lt-restricted .lowtrust {
    color: var(--red);
  }
  /* F6 */
  .similar {
    opacity: 0.45;
  }
  /* C2 */
  .repeat {
    margin-left: 6px;
    padding: 0 4px;
    border-radius: var(--r-inner-3);
    background: color-mix(in srgb, var(--red) 18%, transparent);
    color: var(--red);
    font: 700 0.8em var(--font-mono);
  }
  /* V108-N12 Badge-sized, round like every channel picture. */
  .from {
    display: inline-block;
    width: 18px;
    height: 18px;
    margin-right: 3px;
    border-radius: 50%;
    vertical-align: -3px;
    background: var(--surface);
    object-fit: cover;
  }
  /* C26 */
  .client {
    display: inline-flex;
    margin-right: 4px;
    vertical-align: -1px;
    color: var(--dim);
  }
  /* C17 */
  .translation {
    display: flex;
    gap: 5px;
    align-items: baseline;
    color: var(--muted);
    font-size: 0.92em;
  }
  .translation :global(svg) {
    flex: none;
    color: var(--dim);
  }
  /* 1.42 Message effects, after twitch.tv's. */
  .effect {
    margin: 4px 6px;
    padding: 6px 10px;
    border-radius: var(--r-fixed-3);
    isolation: isolate;
    overflow: hidden;
  }
  .fx {
    position: absolute;
    inset: 0;
    z-index: -1;
    pointer-events: none;
  }
  .fx-simmer {
    background: linear-gradient(90deg, #3866dd, #ff4c5b);
  }
  .fx-simmer::after,
  .fx-cosmic-abyss::after,
  .fx-rainbow-eclipse::after {
    content: '';
    position: absolute;
    inset: 4px;
    border-radius: var(--r-fixed-3);
    background: var(--bg);
    opacity: 0.88;
  }
  .fx-rainbow-eclipse {
    filter: blur(4px);
  }
  .fx-rainbow-eclipse::before {
    content: '';
    position: absolute;
    left: 50%;
    top: 50%;
    width: 200%;
    aspect-ratio: 1;
    translate: -50% -50%;
    background: conic-gradient(#b23ff8, #3cc890, #38a7ca, #b23ff8);
    /* V118-P4 60 steps a second (design/loops.css). */
    animation: spin 4s steps(240) infinite;
  }
  .fx-cosmic-abyss video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  :global(.still) .fx-rainbow-eclipse::before,
  :global(.asleep) .fx-rainbow-eclipse::before,
  .fx-rainbow-eclipse:global(.asleep)::before {
    animation-play-state: paused;
  }
  @keyframes spin {
    to {
      rotate: 1turn;
    }
  }
  /* V108-F48c Dark theme: history lines fade by colour, not by 0.55 opacity over the whole
     line (notice text 3,4:1, system notices 2,9:1, /me lines 2,4:1). Text is --text 60 % over
     --bg (#e8e8ea on #1e1f23 gives #97989a, 5,7:1; 5,2:1 on --row-hover). Pictures keep the
     opacity. A /me line keeps its name colour, which is held to 4,5:1 (C8). Timestamp and name
     stay clear like in light (F48). */
  .history .body,
  .history .notice-text {
    color: color-mix(in srgb, var(--text) 60%, var(--bg));
  }
  .history .body.action {
    color: color-mix(in srgb, var(--cd) var(--name-own), var(--text));
  }
  .history .body :global(img) {
    opacity: 0.55;
  }
  .del-strike .body {
    --emote-alpha: 0.5;
    color: var(--dim);
    text-decoration: line-through;
  }
  /* V107-P6 Pictures dim like the text (emotes.css keeps appear/leave within it), and
     the strike crosses each emote on top: the text's line runs behind pictures. */
  .del-strike .body :global(img) {
    opacity: var(--emote-alpha);
  }
  .del-strike .body :global(.emote-wrap) {
    display: inline-grid;
    vertical-align: middle;
  }
  :global(:root[data-emote-text='bottom']) .del-strike .body :global(.emote-wrap) {
    vertical-align: text-bottom;
  }
  .del-strike .body :global(.emote-wrap > img),
  .del-strike .body :global(.emote-wrap)::after {
    grid-area: 1 / 1;
  }
  /* The text's line sits a little above an emote's middle and is about 0.06em thick. */
  .del-strike .body :global(.emote-wrap)::after {
    content: '';
    align-self: center;
    z-index: 1;
    height: 0.06em;
    translate: 0 -0.14em;
    background: currentcolor;
    pointer-events: none;
  }
  /* V107-R22b The message fades; its Unban button stays clear. */
  /* Global: badges are another component's elements. */
  .del-faded > :global(:not(.msg)),
  .del-faded .msg > :global(:not(.mods, .gone, .end-reply)) {
    opacity: 0.4;
  }
  /* V108-F22 Light theme: dimmed and highlighted lines keep 4.5:1 text (S2b-03). */
  /* V108-F48 Only the message text fades: timestamp and name keep full contrast (Q-R02). */
  /* V108-F48b Faded by colour, not opacity: --text 70 % over --bg (#1b1c20 on #f3f3f4 gives
     #5c5d60, 6,0:1; the old --muted at 0.8 opacity read 3,2:1). Pictures fade on their own;
     sub, gift, raid, announcement and moderation lines fade the same way. */
  :global(:root[data-theme='light']) .history .body,
  :global(:root[data-theme='light']) .history .notice-text {
    color: color-mix(in srgb, var(--text) 70%, var(--bg));
  }
  :global(:root[data-theme='light']) .history .body :global(img) {
    opacity: 0.8;
  }
  :global(:root[data-theme='light']) .del-faded > :global(:not(.msg)),
  :global(:root[data-theme='light']) .del-faded .msg > :global(:not(.mods, .gone, .end-reply)) {
    opacity: 0.75;
  }
  :global(:root[data-theme='light']) .hl .ts,
  :global(:root[data-theme='light']) .del-faded .ts,
  :global(:root[data-theme='light']) .del-faded .context {
    color: var(--muted);
  }
  :global(:root[data-theme='light']) .reward {
    color: color-mix(in srgb, var(--twitch) 70%, #000);
  }
  /* V107-R34 Why it went: small, dim, never struck, no taller row. */
  .gone {
    margin-left: 5px;
    color: var(--dim);
    font-size: 0.82em;
    line-height: 1;
    white-space: nowrap;
    -webkit-user-select: none;
    user-select: none;
  }
  .del-hidden {
    display: none;
  }
  /* V108-F51 Square, near-sharp, on the top right edge (user, 2026/11/03). The row lifts on
     hover and drops its paint containment so the bar can reach over the line above. */
  /* V109-F69 Only the paint clip goes on hover. Layout and style containment stay (content-
     visibility: auto had them), so the row lays out exactly as at rest and nothing moves. */
  .line:hover,
  .line.hot {
    z-index: 1;
    content-visibility: visible;
    contain: layout style;
  }
  .acts {
    position: absolute;
    top: -9px;
    right: 8px;
    display: none;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface-2);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.25);
  }
  .line:hover .acts,
  .line.hot .acts {
    display: flex;
  }
  .acts button {
    display: grid;
    place-items: center;
    width: 22px;
    height: 20px;
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-inner-1);
    color: var(--muted);
  }
  .acts button:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  /* V116-04 Reply after the text. The anchor is an empty inline span: no width, no text, so the
     row wraps and measures exactly as without it, and it can't land alone on a row of its own.
     The button hangs from it out of flow, centred on the last row: a 24px hit area over a 20px
     plate that reads over stripes and highlights. */
  .end-reply {
    position: relative;
  }
  .end-reply > button {
    position: absolute;
    left: 3px;
    top: 50%;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    translate: 0 -50%;
    background: none;
    border: 0;
    color: var(--muted);
    cursor: pointer;
  }
  .end-reply > button::before {
    content: '';
    position: absolute;
    inset: 2px;
    z-index: -1;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-hair-3);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.25);
  }
  .end-reply > button:hover {
    color: var(--text);
  }
  .end-reply > button:hover::before {
    background: var(--surface-hover);
  }
  .end-reply > button:active {
    opacity: 0.6;
    transition: none;
  }
  /* No room after the text (it ends at the right edge, or under the Pin bar): docked on the top
     right like the old bar, left of Pin when there is one, borders shared. Static anchor, so the
     line places it. */
  .end-reply:global([data-dock]) {
    position: static;
  }
  .end-reply:global([data-dock]) > button {
    top: -9px;
    right: 8px;
    left: auto;
    width: 24px;
    height: 22px;
    translate: none;
  }
  .end-reply:global([data-dock='bar']) > button {
    right: 31px;
  }
  .end-reply:global([data-dock]) > button::before {
    inset: 0;
    border-radius: var(--r-hair-2);
  }
  /* V101-33 Mod mode's buttons, in front of the line. */
  .mods {
    display: inline-flex;
    gap: 1px;
    margin-right: 5px;
    vertical-align: -3px;
  }
  .mb {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--r-fixed-3);
    color: var(--dim);
  }
  .mb:hover {
    background: var(--row-hover);
    color: var(--text);
  }
  .mb.ban:hover {
    color: var(--red);
  }
  /* M10 Several timeouts: their lengths instead of the clock. */
  .mb.len {
    width: auto;
    padding: 0 3px;
    font: 600 0.7rem var(--font-mono);
  }
</style>
