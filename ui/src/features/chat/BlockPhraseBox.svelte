<!-- V114-14 The box a message's "Block a phrase…" opens: the message text, trimmed by the mod,
     then a click to confirm adds it to the channel's blocked terms. Escape or a click outside
     closes it, and focus goes back to where it was. -->
<script lang="ts">
  import { frosted } from '../../design/glass';
  import { untrack } from 'svelte';
  import ConfirmButton from '../../components/ConfirmButton.svelte';
  import { firstField, focusScope } from '../../lib/focusScope';
  import { layer } from '../../lib/escape';
  import { oneLine, termProblem } from '../modview/terms';
  import { warnSpot } from './warnBox';

  interface Props {
    /** The message's text, to trim. */
    text: string;
    /** Where the menu was opened. */
    anchor: { left: number; top: number; bottom: number };
    /** Adds the term; true when it went through. */
    send: (term: string) => Promise<boolean>;
    onclose: () => void;
  }

  let { text, anchor, send, onclose }: Props = $props();

  let box = $state<HTMLElement>();
  let draft = $state(untrack(() => oneLine(text).trim()));
  let busy = $state(false);
  let spot = $state({ left: 0, top: 0 });

  const problem = $derived(termProblem(draft, []));
  const count = $derived([...draft.trim()].length);

  $effect(() => {
    if (!box) return;
    const r = box.getBoundingClientRect();
    spot = warnSpot(anchor, r, { width: window.innerWidth, height: window.innerHeight });
    const off = focusScope(box, { trap: true, initial: firstField });
    const gone = layer('popover', onclose);
    return () => {
      gone();
      off();
    };
  });

  async function go() {
    if (problem || busy) return;
    busy = true;
    const ok = await send(oneLine(draft).trim());
    busy = false;
    if (ok) onclose();
  }

  function outside(e: PointerEvent) {
    // The confirm bubble sits outside the box.
    const t = e.target as HTMLElement;
    if (box && !box.contains(t) && !t.closest('.callout')) onclose();
  }
</script>

<svelte:window onpointerdown={outside} />

<form
  class="blockbox"
  data-frost
  use:frosted
  bind:this={box}
  style:left="{spot.left}px"
  style:top="{spot.top}px"
  role="group"
  aria-label="Block a phrase"
  onsubmit={(e) => e.preventDefault()}
>
  <label class="cap" for="blockphrase">Trim it to the phrase to block</label>
  <!-- One line: Enter moves to Block (a second Enter arms it), pasted newlines turn into spaces. -->
  <textarea
    id="blockphrase"
    class="field"
    data-autofocus
    rows="3"
    maxlength="500"
    value={draft}
    oninput={(e) => (draft = oneLine(e.currentTarget.value))}
    onkeydown={(e) => {
      if (e.key !== 'Enter' || e.shiftKey || e.isComposing) return;
      e.preventDefault();
      box?.querySelector<HTMLElement>('.foot button')?.focus();
    }}
  ></textarea>
  <div class="foot">
    <span class="count" class:bad={!!problem && count > 0}>{problem && count > 0 ? problem : `${count} / 500`}</span>
    <ConfirmButton label="Block" icon="ban" variant="danger" confirm="Click to block this phrase" disabled={!!problem || busy} onconfirm={() => void go()} />
  </div>
</form>

<style>
  .blockbox {
    position: fixed;
    z-index: 50;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 300px;
    padding: 8px;
    background: var(--elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--r-surface);
    box-shadow: var(--shadow-pop);
  }
  .cap {
    color: var(--muted);
    font-size: 0.9em;
  }
  .field {
    padding-block: 6px;
    resize: vertical;
    min-height: 54px;
    max-height: 160px;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .count {
    min-width: 0;
    color: var(--dim);
    font-size: 0.85em;
  }
  .count.bad {
    color: var(--red);
  }
</style>
