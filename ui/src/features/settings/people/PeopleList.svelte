<!-- V118-32 A list of people in Settings → Ignores: picture, name, a hint, one button. From
     SEARCH_FROM people on it gets a search box, and a long one scrolls in a box of its own, so the
     lists under it stay near. Only the rows near the view are built. -->
<script lang="ts">
  import Avatar from '../../../components/Avatar.svelte';
  import Button from '../../../components/Button.svelte';
  import SearchField from '../../../components/SearchField.svelte';
  import WindowedGrid from '../../../components/WindowedGrid.svelte';
  import { formatNumber } from '../../../lib/format';
  import { whoText } from '../../../lib/who.svelte';
  import { findPeople, SEARCH_FROM, type Person } from './people';
  import { pictures } from './pictures.svelte';

  interface Props {
    people: readonly Person[];
    /** What the list is, for screen readers. */
    label: string;
    /** The button on every row, e.g. "Unblock". */
    action: string;
    onaction: (p: Person) => void;
    /** The row whose button is working. */
    busy?: string | null;
  }

  let { people, label, action, onaction, busy = null }: Props = $props();

  let query = $state('');
  const searchable = $derived(people.length >= SEARCH_FROM);
  const shown = $derived(searchable ? findPeople(people, query) : people);
  const nameOf = (p: Person) => (p.login ? whoText(p.login, p.name || p.login) : p.name || 'Unknown user');
</script>

{#if searchable}
  <div class="find">
    <SearchField bind:value={query} placeholder="Search {formatNumber(people.length)} people" label="Search {label}" small />
  </div>
{/if}
{#if shown.length}
  <div class="people" class:boxed={people.length >= SEARCH_FROM} role="group" aria-label={label}>
    <WindowedGrid items={shown} key={(p) => p.key} estimate={42}>
      {#snippet item(p)}
        <div class="person" role="group" aria-label={nameOf(p)}>
          <Avatar src={pictures.of(p.id, p.login)} name={p.login || p.name} size={26} />
          <span class="who"><bdi class="name">{nameOf(p)}</bdi>{#if p.hint}<span class="hint">{p.hint}</span>{/if}</span>
          <Button small variant="ghost" disabled={busy === p.key} onclick={() => onaction(p)}>{action}</Button>
        </div>
      {/snippet}
    </WindowedGrid>
  </div>
{:else if query}
  <p class="none">Nobody here matches “{query.trim()}”.</p>
{/if}

<style>
  .find {
    display: flex;
    padding: 8px 0;
  }
  .boxed {
    max-height: 346px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--r-surface);
  }
  .person {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: 42px;
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
  }
  .boxed .person {
    padding: 6px 8px 6px 10px;
  }
  .who {
    display: flex;
    flex: 1;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .hint {
    flex: none;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .none {
    margin: 0;
    padding: 10px 0;
    color: var(--dim);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
</style>
