<!-- V114-27 A team's page: banner, about and its members, live ones first (the same cards
     as home). Public data; Twitch lists the first 100 members. V115-08 Kept for the session
     (cache.svelte.ts). -->
<script lang="ts">
  import { untrack } from 'svelte';

  import Avatar from '../../components/Avatar.svelte';
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Loading from '../../components/Loading.svelte';
  import type { GameRef } from '../../ipc/bindings/GameRef';
  import type { Team } from '../../ipc/bindings/Team';
  import { teamIpc } from '../../ipc/browse';
  import { errorText } from '../../lib/errors';
  import { formatNumber } from '../../lib/format';
  import { settings } from '../../lib/settings.svelte';
  import ChannelTile from '../browse/ChannelTile.svelte';
  import type { Nav } from '../browse/open.svelte';
  import StreamCard from '../browse/StreamCard.svelte';
  import { visibleCards } from './hidden';
  import { keepPage, keptPage, newPage } from './cache.svelte';
  import { refreshInPlace } from './listCache';

  interface Props {
    /** The team's URL name. */
    name: string;
    /** Its name as the page that linked here showed it, until the page loads. */
    display?: string;
    nav: Nav;
    oncategory?: (game: GameRef) => void;
    ontag?: (tag: string) => void;
  }

  let { name, display, nav, oncategory, ontag }: Props = $props();

  const keyOf = (n: string) => `team ${n}`;
  // svelte-ignore state_referenced_locally
  const kept = keptPage<Team>(keyOf(name))?.value ?? null;
  // svelte-ignore state_referenced_locally
  if (!kept) newPage(keyOf(name));
  // V115-08 There before the first paint when kept, so the spot lands at once.
  let team = $state.raw<Team | null>(kept);
  let missing = $state(false);
  let problem = $state<string | null>(null);
  let bannerBroken = $state(false);
  /** Try again: a new number loads the page once more. */
  let attempt = $state(0);

  $effect(() => {
    const n = name;
    void attempt;
    let alive = true;
    missing = false;
    problem = null;
    const have = attempt ? undefined : untrack(() => keptPage<Team>(keyOf(n)));
    if (have) {
      // V115-08 Kept: as it was; stale, members are brought up to date in place. One who went
      // live or offline stays where they are until the page is loaded again.
      team = have.value;
      if (!have.fresh) {
        teamIpc
          .page(n)
          .then((t) => {
            if (!alive || !t || !team) return;
            const members = refreshInPlace(team.members, t.members, (m) => m.id, (a, b) => !!a.stream === !!b.stream);
            team = { ...t, members };
            keepPage(keyOf(n), keyOf(n), team);
          })
          .catch(() => {});
      }
      return () => (alive = false);
    }
    team = null;
    bannerBroken = false;
    teamIpc
      .page(n)
      .then((t) => {
        if (!alive) return;
        if (!t) return (missing = true);
        team = t;
        keepPage(keyOf(n), keyOf(n), t);
      })
      .catch((e) => alive && (problem = errorText(e)));
    return () => (alive = false);
  });

  // As home does: a hidden tag leaves a live member out; a hidden category does not.
  const live = $derived(
    visibleCards({ categories: [], tags: settings.v.browse.hiddenTags }, (team?.members ?? []).filter((m) => m.stream)),
  );
  const offline = $derived((team?.members ?? []).filter((m) => !m.stream));
  const more = $derived(team ? team.total - team.members.length : 0);
</script>

{#if problem}
  <EmptyState icon="alert" text={problem}>
    <Button small onclick={() => attempt++}>Try again</Button>
  </EmptyState>
{:else if missing}
  <EmptyState icon="alert" text="This team doesn’t exist." />
{:else if !team}
  <h1 class="plain">{display ?? name}</h1>
  <Loading cards={8} />
{:else}
  {#if team.banner && !bannerBroken}<img class="banner" src={team.banner} alt="" onerror={() => (bannerBroken = true)} />{/if}
  <div class="head">
    <Avatar src={team.logo} name={team.displayName} size={56} />
    <div class="who">
      <h1>{team.displayName}</h1>
      <span class="sub">
        {formatNumber(team.total)} {team.total === 1 ? 'member' : 'members'}{live.length ? ` · ${formatNumber(live.length)} live` : ''}{team.owner
          ? ` · by ${team.owner}`
          : ''}
      </span>
    </div>
  </div>
  {#if team.about}<p class="about">{team.about}</p>{/if}
  {#if live.length}
    <section>
      <h2><span class="dot"></span>Live <span class="count">{live.length}</span></h2>
      <div class="cards">
        {#each live as c (c.id)}
          <StreamCard card={c} {nav} {oncategory} {ontag} />
        {/each}
      </div>
    </section>
  {/if}
  {#if offline.length}
    <section>
      <h2>Offline <span class="count">{offline.length}</span></h2>
      <div class="tiles">
        {#each offline as c (c.id)}
          <ChannelTile card={c} {nav} />
        {/each}
      </div>
    </section>
  {/if}
  {#if more > 0}<p class="note">{formatNumber(more)} more members aren’t listed.</p>{/if}
{/if}

<style>
  .banner {
    display: block;
    width: 100%;
    max-height: 200px;
    margin-bottom: 14px;
    object-fit: cover;
    border-radius: var(--r-surface);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 12px;
  }
  h1 {
    margin: 0 0 4px;
    font-size: 1.2rem;
  }
  h1.plain {
    margin-bottom: 16px;
  }
  .sub {
    color: var(--dim);
    font-size: 0.85rem;
  }
  .about {
    max-width: 70ch;
    margin: 0 0 18px;
    color: var(--muted);
    font-size: 0.85rem;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  section {
    margin-bottom: 18px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 10px;
    font-size: 0.85rem;
    font-weight: 600;
  }
  .count {
    color: var(--dim);
    font-weight: 400;
  }
  .dot {
    width: 7px;
    height: 7px;
    background: var(--live);
    border-radius: 50%;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 20px 14px;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 10px;
  }
  .note {
    color: var(--dim);
    font-size: 0.8rem;
  }
</style>
