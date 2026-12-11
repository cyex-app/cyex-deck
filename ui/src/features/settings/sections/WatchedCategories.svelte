<!-- V114-34 Watched categories: add by search (the same category search the dashboard uses), take
     away with the chip. Live channels in one get a star on their tab and say so in their alert. -->
<script lang="ts">
  import Icon from '../../../components/Icon.svelte';
  import Row from '../../../components/Row.svelte';
  import type { CategoryHit } from '../../../ipc/bindings/CategoryHit';
  import { dashIpc } from '../../../ipc/dashboard';
  import { enterKey } from '../../../lib/keys';
  import { settings } from '../../../lib/settings.svelte';
  import { withoutWatched, withWatched } from '../../tabs/watched';

  const list = $derived(settings.v.browse.watchedCategories);

  let query = $state('');
  let hits = $state<CategoryHit[]>([]);

  // Search after a short pause in typing; a late answer can't reopen the list.
  $effect(() => {
    const q = query.trim();
    if (!q) {
      hits = [];
      return;
    }
    let stale = false;
    const t = setTimeout(() => {
      dashIpc
        .categories(q, null)
        .then((h) => !stale && (hits = h.slice(0, 8)))
        .catch(() => !stale && (hits = []));
    }, 250);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  });

  function add(h: CategoryHit) {
    query = '';
    hits = [];
    const next = withWatched(list, { id: h.id, name: h.name });
    if (next.length !== list.length) void settings.patch('browse', { watchedCategories: next });
  }
</script>

<Row
  setting="browse.watchedCategories"
  label="Watched categories"
  hint="A live channel in one gets a star on its tab, and its alert says so."
  stacked
>
  <input
    class="field"
    placeholder="Search categories"
    aria-label="Add a watched category"
    bind:value={query}
    onkeydown={(e) => {
      if (enterKey(e) && hits.length) {
        e.preventDefault();
        add(hits[0]);
      } else if (e.key === 'Escape' && query) {
        e.stopPropagation();
        query = '';
      }
    }}
  />
  {#if hits.length}
    <ul class="hits">
      {#each hits as h (h.id)}
        <li><button type="button" onclick={() => add(h)}>{h.name}</button></li>
      {/each}
    </ul>
  {/if}
  {#if list.length}
    <div class="hid">
      {#each list as c (c.id)}
        <button class="hide" aria-label="Stop watching {c.name}" onclick={() => void settings.patch('browse', { watchedCategories: withoutWatched(list, c.id) })}>
          {c.name}<Icon name="x" size={12} />
        </button>
      {/each}
    </div>
  {/if}
</Row>

<style>
  .hits {
    margin: 4px 0 0;
    padding: 2px;
    list-style: none;
    background: var(--elevated);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .hits button {
    width: 100%;
    padding: 4px 8px;
    background: none;
    border: 0;
    border-radius: var(--radius);
    color: var(--text);
    font-size: 0.82rem;
    text-align: left;
  }
  .hits button:hover {
    background: var(--surface-hover);
  }
  .hid {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 6px;
  }
  .hide {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 24px;
    padding: 1px 8px;
    background: none;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--muted);
    font-size: 0.78rem;
  }
  .hide:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }
</style>
