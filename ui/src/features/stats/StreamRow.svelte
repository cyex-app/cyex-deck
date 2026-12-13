<!-- V115-ST10 One stream: who, when, what, how long, the parts bar and Continue in VOD. -->
<script lang="ts">
  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { formatDate, formatTime } from '../../lib/format';
  import type { WatchStreamRow } from '../../ipc/stats';
  import { formatWatch } from './format';
  import { categoryName } from './lists';
  import { resumeAction } from './parts';
  import PartsBar from './PartsBar.svelte';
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
    if (a.kind === 'find') void findVod(nav, ch);
    else void openVodAt(nav, ch, a.vodId, a.at);
  }
</script>

<div class="stream">
  <Avatar src={ch.avatar} name={ch.name} size={28} />
  <div class="main">
    <div class="top">
      <span class="who cap-text">{ch.name}</span>
      <span class="when">{formatDate(started)} {formatTime(started)}</span>
      <span class="cat">{categoryName(row.category)}</span>
      <span class="grow"></span>
      <span class="time">{formatWatch(row.secs)}</span>
    </div>
    <div class="title" use:tooltip={{ label: row.title ?? '', when: () => !!row.title }}>{row.title ?? ''}</div>
    <PartsBar lengthS={row.lengthS} parts={row.parts} resume={row.resume} />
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
    grid-template-columns: 28px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 8px;
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
  }
  .who {
    font-weight: 600;
    white-space: nowrap;
  }
  .when,
  .time {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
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
  .grow {
    flex: 1;
  }
  .title {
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
    min-width: 128px;
  }
  .note {
    color: var(--dim);
    font-size: 0.75rem;
  }
</style>
