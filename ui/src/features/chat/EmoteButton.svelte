<!-- 1.40 The button next to the message box that opens the emote menu above it (with
     the GIFs tab, 1.43, when `room` is a chat). -->
<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { layer } from '../../lib/escape';
  import { firstField, focusScope } from '../../lib/focusScope';
  import { floating } from '../../lib/place';
  import EmoteMenu from '../emotes/EmoteMenu.svelte';
  import { emoteMenu } from '../emotes/menus';
  import type { ChatRoom } from './room.svelte';

  interface Props {
    login: string;
    account: string | null;
    oninsert: (text: string) => void;
    room?: ChatRoom;
  }

  let { login, account, oninsert, room }: Props = $props();

  let open = $state(false);

  /** The menu's data starts on the way to the button, so it's there when the click lands (cached a minute). */
  function warm() {
    if (!open) emoteMenu(login, account).catch(() => {});
  }
  let wrap = $state<HTMLElement>();
  let pop = $state<HTMLElement>();
  /** Esc with nothing to hand focus back to: the message box this button sits beside.
      V108-C40b While the chat is locked there is no box: this button takes it. */
  const input = () => {
    for (let at = wrap?.parentElement; at; at = at.parentElement) {
      const box = at.querySelector<HTMLElement>('textarea:not(:disabled)');
      if (box) return box;
    }
    return wrap?.querySelector<HTMLElement>('.smile') ?? undefined;
  };

  $effect(() => {
    if (!open || !pop) return;
    // A click in the shared menu (right-click > Add to favorites) stays inside the picker.
    const down = (e: MouseEvent) => {
      const t = e.target as Element;
      if (wrap && !wrap.contains(t) && !t.closest?.('[data-shared-menu]')) open = false;
    };
    const off = layer('popover', () => (open = false));
    const release = focusScope(pop, { initial: firstField, fallback: input });
    addEventListener('mousedown', down, true);
    return () => {
      off();
      release();
      removeEventListener('mousedown', down, true);
    };
  });
</script>

<div class="wrap" bind:this={wrap}>
  <button class="smile" class:on={open} aria-label="Emotes" aria-haspopup="dialog" aria-expanded={open} use:tooltip={{ label: 'Emotes', hint: 'Twitch, 7TV, BTTV, FFZ, cyex.tv and emoji. Right-click one to keep it in Favorites.' }} onpointerenter={warm} onfocus={warm} onclick={() => (open = !open)}>
    <Icon name="emote" size={17} />
  </button>
  {#if open}
    <div class="pop" bind:this={pop} tabindex="-1" use:floating={{ anchor: wrap, side: 'above', align: 'end', gap: 8 }}>
      <EmoteMenu {login} {account} {oninsert} {room} onclose={() => (open = false)} />
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    display: flex;
  }
  .smile {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    background: none;
    border: 1px solid transparent;
    border-radius: var(--r-control);
    color: var(--muted);
  }
  .smile:hover,
  .smile.on {
    color: var(--text);
    background: var(--surface-hover);
  }
  /* V102-03 Fixed to the window, so panels around a chat can't cut it off. */
  .pop {
    position: fixed;
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
  }
</style>
