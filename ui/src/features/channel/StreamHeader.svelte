<!-- Top of a tile's stream side: avatar (with the stories ring), what's on, and the
     switch between the stream and the channel's pages (1.21). Carries the tile's buttons
     and drag handle when the chat isn't next to it. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  import Icon from '../../components/Icon.svelte';
  import Popover from '../../components/Popover.svelte';
  import type { IconName } from '../../components/icons';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { ChannelInfo } from '../../ipc/bindings/ChannelInfo';
  import type { Tile } from '../../ipc/bindings/Tile';
  import { formatNumber } from '../../lib/format';
  import { liveTip, offlineTip } from './channelTip';
  import { knownLastStream, loadLastStream } from './channelInfo.svelte';
  import type { Page } from '../player/players.svelte';
  import StoryRing from '../player/StoryRing.svelte';
  import Uptime from './Uptime.svelte';
  import ViewerChart from './ViewerChart.svelte';
  import { whoText } from '../../lib/who.svelte';
  import { accounts } from '../../lib/accounts.svelte';
  import { headerVisible } from '../subs/shop';
  import { shopState } from '../subs/shopState.svelte';
  import { tierLabel } from '../subs/labels';

  interface Props {
    tile: Tile;
    info: ChannelInfo | undefined;
    page: Page;
    onpage: (p: Page) => void;
    onstories: () => void;
    actions?: Snippet;
    onheaderdown?: (e: PointerEvent) => void;
  }

  let { tile, info, page, onpage, onstories, actions, onheaderdown }: Props = $props();

  const stream = $derived(info?.stream);
  // V113-06 Hovering the name says what's on, or what was.
  let hoverAt = $state(0);
  // V115-05 It opens under the picture at the bar's start, not under the middle of the bar.
  let bar = $state<HTMLElement>();
  const nameTip = $derived({
    ...(stream ? liveTip(stream, hoverAt || Date.now()) : offlineTip(whoText(tile.channel.login, tile.channel.name), knownLastStream(tile.channel.login), hoverAt || Date.now())),
    align: 'start' as const,
    anchor: () => bar?.firstElementChild as HTMLElement | null,
  });
  /** "Stream" isn't the stream manager's `radio`, which looked like the same button (V101-28). */
  const PAGES: { kind: 'stream' | 'about' | 'clips' | 'videos'; label: string; icon: IconName }[] = [
    { kind: 'stream', label: 'Stream', icon: 'tv' },
    { kind: 'about', label: 'About', icon: 'info' },
    { kind: 'clips', label: 'Clips', icon: 'clapper' },
    { kind: 'videos', label: 'Videos', icon: 'film' },
  ];
  /** A clip or VOD from a list counts as that list. */
  const current = $derived(page.kind === 'vod' ? 'videos' : page.kind === 'clip' ? 'clips' : page.kind);

  /** V106-18 The viewers chart popover. */
  let chart = $state(false);

  // V116-SG1 Subscribe and Gift: only with Twitch's own sign-in and a channel that sells subs.
  const login = $derived(tile.channel.login.toLowerCase());
  const twitchSignIn = $derived(!!tile.account && accounts.can('wallet', tile.account));
  const subsShown = $derived(headerVisible(tile.account, twitchSignIn, shopState.sells[login]));
  const subTier = $derived(tile.account ? shopState.subbed[`${tile.account}:${login}`] : null);
  $effect(() => {
    if (twitchSignIn) shopState.check(login);
  });
  $effect(() => {
    if (subsShown && tile.account) shopState.checkSub(tile.account, login);
  });
  // V116-38 "Subscribed" updates after a checkout.
  shopState.follow();
</script>

<!-- The header drags a tile in a tiled tab (U3); its buttons stay clickable. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<header data-tile-head bind:this={bar} onpointerdown={onheaderdown}>
  <StoryRing
    channelId={tile.channel.id}
    account={tile.account}
    avatar={info?.avatar}
    name={tile.channel.name}
    login={tile.channel.login}
    onopen={onstories}
    onplain={() => onpage({ kind: 'about' })}
  />
  <div class="what">
    {#if stream}
      <span class="title" onpointerenter={() => (hoverAt = Date.now())} use:tooltip={nameTip}>
        <span class="dot" class:rerun={stream.rerun}></span><span class="text">{stream.title || whoText(tile.channel.login, tile.channel.name)}</span>
      </span>
      <span class="meta">
        {#if stream.game}{stream.game}{' · '}{/if}<span class="wrap"><button
            class="watching"
            aria-expanded={chart}
            use:tooltip={'Viewers over time'}
            onclick={() => (chart = !chart)}>{formatNumber(stream.viewers)} watching</button><Popover bind:open={chart} align="start" label="Viewers over time"><ViewerChart channelId={tile.channel.id} /></Popover></span><Uptime startedAt={stream.startedAt} />
      </span>
    {:else}
      <!-- V110-F84 In its own span: ellipsis doesn't reach text straight inside a flex box. -->
      <span
        class="title"
        onpointerenter={() => {
          hoverAt = Date.now();
          loadLastStream(tile.channel.login);
        }}
        use:tooltip={nameTip}><span class="text">{whoText(tile.channel.login, tile.channel.name)}</span></span>
      <span class="meta">Offline</span>
    {/if}
  </div>
  <!-- V117-08 What only some users see sits left of the always-present pages, so those never move. -->
  {#if subsShown && tile.account}
    {@const account = tile.account}
    <div class="subs">
      <button
        class="sub-btn"
        aria-label={subTier ? `Subscribed · ${tierLabel(subTier)}` : 'Subscribe'}
        use:tooltip={subTier ? `Subscribed · ${tierLabel(subTier)}` : 'Subscribe'}
        onclick={() => shopState.show(account, login, { tab: 'subscribe' })}
      >
        <Icon name="star" size={14} /><span class="name">{subTier ? `Subscribed · ${tierLabel(subTier)}` : 'Subscribe'}</span>
      </button>
      <button class="sub-btn" aria-label="Gift subs" use:tooltip={'Gift subs'} onclick={() => shopState.show(account, login, { tab: 'gift', mode: 'community' })}>
        <Icon name="gift" size={14} />
      </button>
    </div>
  {/if}
  <nav aria-label="Channel pages">
    {#each PAGES as p (p.kind)}
      <button class:on={current === p.kind} aria-label={p.label} use:tooltip={p.label} onclick={() => onpage({ kind: p.kind })}>
        <Icon name={p.icon} size={14} /><span class="name">{p.label}</span>
      </button>
    {/each}
  </nav>
  {@render actions?.()}
</header>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 6px 0 8px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
    container-type: inline-size;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: calc(1.2 + var(--lh-add));
  }
  .title,
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 700;
    font-size: 0.85rem;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    color: var(--dim);
    font-size: 0.72rem;
    /* Room for the hit area below, which the ellipsis clip would cut. Layout unchanged. */
    padding-block: 5px;
    margin-block: -5px;
  }
  .wrap {
    display: inline;
  }
  .watching {
    padding: 0;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    cursor: pointer;
    position: relative;
  }
  /* 24 px to hit, 14 px to see. */
  .watching::before {
    content: '';
    position: absolute;
    inset: -5px -4px;
  }
  .watching:hover {
    color: var(--text);
    text-decoration: underline;
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--live);
    box-shadow: 0 0 6px color-mix(in srgb, var(--live) 80%, transparent);
  }
  .dot.rerun {
    background: var(--yellow);
    box-shadow: none;
  }
  nav {
    display: flex;
    gap: 2px;
    /* V110-F90 The title gives way first; the page buttons are never cut. */
    flex: none;
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 7px;
    background: none;
    border: 0;
    border-radius: var(--r-chip);
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
  }
  nav button:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  nav button.on {
    background: var(--accent-dim);
    color: var(--accent-text);
  }
  /* V108-F58 C2 Forced colours: the open page is a Highlight block with a ring. */
  @media (forced-colors: active) {
    nav button {
      color: ButtonText;
    }
    nav button.on {
      background: Highlight;
      color: HighlightText;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
      forced-color-adjust: none;
    }
  }
  /* V116-SG1 Plain buttons, no accent. */
  .subs {
    display: flex;
    gap: 2px;
    flex: none;
  }
  .sub-btn {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 7px;
    background: none;
    border: 0;
    border-radius: var(--r-chip);
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .sub-btn:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  :global([data-corners='rounded']) .sub-btn {
    background: var(--surface);
    padding-inline: 6px;
  }
  :global([data-corners='rounded']) .sub-btn:hover {
    background: var(--surface-hover);
  }
  @container (min-width: 721px) {
    :global([data-corners='rounded']) .sub-btn:first-child,
    :global([data-corners='rounded']) nav button {
      padding-inline: 10px;
    }
  }
  @container (max-width: 720px) {
    .subs .name {
      display: none;
    }
  }
  @container (max-width: 560px) {
    .name {
      display: none;
    }
  }
  @container (max-width: 320px) {
    header {
      gap: 4px;
    }
    .subs {
      display: none;
    }
    nav button {
      padding: 0 5px;
    }
  }
</style>
