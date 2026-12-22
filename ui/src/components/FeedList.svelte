<!-- Timed lines, newest first: the activity feeds (1.35, 1.48) and the mod actions
     (V103-15). The time (24 h, 3.2; with the date when it isn't today, 3.1), a colour by
     kind on the left, then the line's own content. -->
<script lang="ts" generics="T extends { key: string; ts: number; kind: string }">
  import type { Snippet } from 'svelte';

  import { formatDate, formatTime } from '../lib/format';
  import EmptyState from './EmptyState.svelte';
  import type { IconName } from './icons';
  import { everyShown } from '../lib/awake';

  interface Props {
    rows: T[];
    row: Snippet<[T]>;
    empty: string;
    /** V110-A17 The 28 px icon over the empty line. */
    icon?: IconName;
    /** Under the last line, e.g. "Load older". */
    foot?: Snippet;
    /** V107-R30 Show every line's date, and its time. Unset: the time, with the date when
     *  it isn't today. */
    date?: boolean;
    time?: boolean;
  }

  let { rows, row, empty, icon = 'activity', foot, date, time }: Props = $props();
  const fixed = $derived(date !== undefined || time !== undefined);
  const stamped = $derived(!fixed || date || time);

  // s2-12 A feed left open past midnight: the day moves on, and so do the labels.
  let today = $state(formatDate(new Date()));
  $effect(() => {
    return everyShown(() => (today = formatDate(new Date())), 60_000);
  });

  function when(ts: number): string {
    const d = new Date(ts);
    const day = formatDate(d);
    if (fixed) return [date ? day : '', time ? formatTime(d) : ''].filter(Boolean).join(' ');
    return day === today ? formatTime(d) : `${day} ${formatTime(d)}`;
  }
</script>

{#if rows.length === 0}
  <div class="none"><EmptyState {icon} text={empty} /></div>
{:else}
  <div class="feed">
    <ul>
      {#each rows as r (r.key)}
        <li class="kind-{r.kind}">
          {#if stamped}<span class="t">{when(r.ts)}</span>{/if}
          <span class="text" class:wide={!stamped}>{@render row(r)}</span>
        </li>
      {/each}
    </ul>
  </div>
{/if}
{#if foot}<div class="foot">{@render foot()}</div>{/if}

<style>
  /* v1.07 T4: one time column for every line, so today's short times don't pull
     their text left of the dated lines'. */
  ul {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    margin: 0;
    padding: 4px 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    column-gap: 8px;
    padding: 4px 10px;
    font-size: 0.82rem;
  }
  /* V113-09 The kind is a small dot before the text, not a side bar (user: no coloured left bars). */
  .text::before {
    content: '';
    display: inline-block;
    width: 6px;
    height: 6px;
    margin: 0 6px 0 0;
    vertical-align: 0.12em;
    border-radius: 50%;
    background: var(--kind, transparent);
  }
  /* V107-R30 No date or time: the text takes the whole line. */
  .wide {
    grid-column: 1 / -1;
  }
  /* v1.07 T4: a narrow panel gives the text the room instead: each line's time as long as it is. */
  .feed {
    container-type: inline-size;
  }
  @container (max-width: 420px) {
    ul {
      display: block;
    }
    li {
      display: flex;
      gap: 8px;
    }
  }
  li:nth-child(even) {
    background: var(--row-alt);
  }
  /* Activity */
  li.kind-sub,
  li.kind-gift {
    --kind: var(--twitch);
  }
  li.kind-cheer,
  li.kind-powerup,
  li.kind-hype,
  li.kind-suspicious {
    --kind: var(--yellow);
  }
  li.kind-raid {
    --kind: var(--red);
  }
  li.kind-redemption,
  li.kind-goal {
    --kind: var(--cyan);
  }
  li.kind-follow {
    --kind: var(--green);
  }
  /* Mod actions */
  li.kind-ban {
    --kind: var(--red);
  }
  li.kind-timeout,
  li.kind-warn {
    --kind: var(--yellow);
  }
  li.kind-delete {
    --kind: var(--border-strong);
  }
  li.kind-mode {
    --kind: var(--cyan);
  }
  li.kind-role {
    --kind: var(--green);
  }
  li.kind-automod {
    --kind: var(--twitch);
  }
  .t {
    flex-shrink: 0;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    -webkit-user-select: text;
    user-select: text;
  }
  .none {
    display: flex;
    padding: 20px 12px;
    font-size: var(--text-sub);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px 10px;
    color: var(--muted);
    font-size: var(--text-hint);
  }
</style>
