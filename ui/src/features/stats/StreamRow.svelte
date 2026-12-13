<!-- V115-ST10 One stream: who, when, what, how long, the parts bar and Continue in VOD. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { formatDate, formatTime } from '../../lib/format';
  import type { WatchStreamRow } from '../../ipc/stats';
  import ChannelName from './ChannelName.svelte';
  import { formatWatch } from './format';
  import { categoryName } from './lists';
  import { resumeAction } from './parts';
  import PartsBar from './PartsBar.svelte';
  import { lookups } from './lookup.svelte';
  import { findVod, openVodAt, type StatsNav } from './resume';

  interface Props {
    row: WatchStreamRow;
    nav: StatsNav;
  }

  let { row, nav }: Props = $props();

  const action = $derived(resumeAction(row.resume, row.lengthS));
  const started = $derived(new Date(row.startedMs));
  const ch = $derived(row.channel);

  function go() {
    const a = action;
    if (!a) return;
    const c = { key: ch.key, login: lookups.login(ch), name: ch.name };
    if (a.kind === 'find') void findVod(nav, c);
    else void openVodAt(nav, c, a.vodId, a.at);
  }
</script>

<div class="stream">
  <div class="main">
    <div class="top">
      <span class="who"><ChannelName channel={ch} size={24} strong /></span>
      <span class="when">{formatDate(started)} {formatTime(started)}</span>
      <span class="cat cap-text clip">{categoryName(row.category)}</span>
      <span class="time">{formatWatch(row.secs)}</span>
    </div>
    <!-- Under the name, past the picture (the 24 px slot and the 8 px gap). -->
    <div class="below">
      <div class="title cap-text clip" use:tooltip={{ label: row.title ?? '', when: () => !!row.title }}>{row.title ?? ''}</div>
      <PartsBar lengthS={row.lengthS} parts={row.parts} resume={row.resume} />
    </div>
  </div>
  <div class="act">
    {#if action?.kind === 'again'}
      <span class="note">{action.note}</span>
      <Button small icon="play" onclick={go}>{action.label}</Button>
    {:else if action}
      <span use:tooltip={{ label: action.tip }}><Button small icon={action.kind === 'find' ? 'search' : 'play'} onclick={go}>{action.label}</Button></span>
    {/if}
  </div>
</div>

<style>
  .stream {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 150px;
    align-items: center;
    gap: 12px;
    padding: 8px var(--st-row-pad);
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  /* Fixed columns: a long name or category cuts off and never moves the date or the time. */
  .top {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) 128px minmax(0, 1fr) var(--st-num);
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .who {
    min-width: 0;
  }
  .when,
  .time {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .time {
    text-align: right;
  }
  .when,
  .cat {
    color: var(--muted);
  }
  .cat {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .below {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding-left: calc(var(--st-pic) + 8px);
  }
  .title {
    min-height: 1em;
    overflow: hidden;
    color: var(--dim);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
  }
  .note {
    color: var(--dim);
    font-size: 0.75rem;
  }
</style>
