<!-- V114-23 Drops: the running campaigns for games (art, end, channels, drops with their
     minutes, a prompt to link the game account) and your inventory (progress bars, Claim,
     what you already earned). Reads when the page opens (Rust keeps a read for a minute);
     it never starts the miner. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import Loading from '../../components/Loading.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import type { DropsCampaign } from '../../ipc/bindings/DropsCampaign';
  import type { DropsView } from '../../ipc/bindings/DropsView';
  import { minerIpc } from '../../ipc/miner';
  import { systemIpc } from '../../ipc/system';
  import { errorText } from '../../lib/errors';
  import { formatDate } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { channelsText, dropPercent, endStamp, inScope, needText, progressText, safeLink, type Scope } from './drops';

  type Part = 'campaigns' | 'inventory';
  const PARTS: { value: Part; label: string }[] = [
    { value: 'campaigns', label: 'Campaigns' },
    { value: 'inventory', label: 'Inventory' },
  ];
  const SCOPES: { value: Scope; label: string }[] = [
    { value: 'mine', label: 'My games' },
    { value: 'all', label: 'All' },
  ];

  let part = $state<Part>('campaigns');
  let scope = $state<Scope>('mine');
  let view = $state.raw<DropsView | null>(null);
  let error = $state('');
  let busy = $state(false);
  let claiming = $state<string | null>(null);
  let fold = $state(false);

  const campaigns = $derived(inScope<DropsCampaign>(view?.campaigns ?? [], scope));
  const inventory = $derived(view?.inventory ?? []);
  const history = $derived(view?.history ?? []);
  const ready = $derived(inventory.flatMap((c) => c.drops).filter((d) => d.instance).length);

  async function load(force: boolean) {
    busy = true;
    try {
      view = await minerIpc.drops(force);
      error = '';
      // Nothing of yours running: show the rest rather than an empty page.
      if (scope === 'mine' && !view.campaigns.some((c) => c.mine) && view.campaigns.length) scope = 'all';
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function claim(instance: string) {
    if (claiming) return;
    claiming = instance;
    try {
      if (await minerIpc.dropClaim(instance)) toast.success('Claimed.');
      else toast.error('Twitch said no. Is the game account linked?');
      await load(true);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      claiming = null;
    }
  }

  function link(url: string | null) {
    const safe = safeLink(url);
    if (safe) systemIpc.openChatLink(safe).catch((e) => toast.error(errorText(e)));
  }

  onMount(() => void load(false));
</script>

<section class="drops">
  <div class="bar">
    <Segmented label="Drops page" options={PARTS} value={part} onchange={(p) => (part = p)} />
    {#if part === 'campaigns'}
      <Segmented label="Games" options={SCOPES} value={scope} onchange={(s) => (scope = s)} neutral />
    {/if}
    {#if ready}<span class="ready">{ready} to claim</span>{/if}
    <span class="grow"></span>
    <IconButton icon="refresh" label="Refresh" hint="Reads the drops again." disabled={busy} onclick={() => void load(true)} />
  </div>

  {#if !view && busy}
    <Loading label="Reading drops…" minHeight="160px" />
  {:else if error && !view}
    <div class="none"><EmptyState icon="gift" text={error}><Button onclick={() => void load(true)}>Try again</Button></EmptyState></div>
  {:else if part === 'campaigns'}
    {#each campaigns as c (c.id)}
      <article class="camp">
        {#if c.art}<img class="art" src={c.art} alt="" width="48" height="64" loading="lazy" />{:else}<span class="art"></span>{/if}
        <div class="body">
          <h3 title={c.name}>{c.name}</h3>
          <div class="sub">
            <span class="game" title={c.game ?? ''}>{c.game ?? ''}</span>
            {#if c.endsAt}<span class="ends" use:tooltip={'Ends'}>{endStamp(c.endsAt)}</span>{/if}
          </div>
          <div class="where" title={channelsText(c)}>{channelsText(c)}</div>
          <ul>
            {#each c.drops as d (d.id)}
              <li>
                {#if d.image}<img src={d.image} alt="" width="20" height="20" loading="lazy" />{:else}<span class="dot"></span>{/if}
                <span class="dn" title={d.name}>{d.name}</span>
                <span class="need">{needText(d.required, d.subs)}</span>
              </li>
            {/each}
          </ul>
          {#if c.linked === false && safeLink(c.linkUrl)}
            <div class="linkrow">
              <span>Game account not linked.</span>
              <Button variant="link" hit onclick={() => link(c.linkUrl)}>Link account</Button>
            </div>
          {/if}
        </div>
      </article>
    {:else}
      <div class="none"><EmptyState icon="gift" text={scope === 'mine' ? 'No campaigns for your games right now.' : 'No campaigns running right now.'} /></div>
    {/each}
  {:else}
    {#each inventory as c (c.id)}
      <article class="camp inv">
        {#if c.art}<img class="art" src={c.art} alt="" width="48" height="64" loading="lazy" />{:else}<span class="art"></span>{/if}
        <div class="body">
          <h3 title={c.name}>{c.name}</h3>
          <div class="sub">
            <span class="game" title={c.game ?? ''}>{c.game ?? ''}</span>
            {#if c.endsAt}<span class="ends" use:tooltip={'Ends'}>{endStamp(c.endsAt)}</span>{/if}
          </div>
          <ul class="prog">
            {#each c.drops as d (d.id)}
              <li class:done={d.claimed}>
                {#if d.image}<img src={d.image} alt="" width="20" height="20" loading="lazy" />{:else}<span class="dot"></span>{/if}
                <span class="dn" title={d.name}>{d.name}</span>
                {#if d.claimed}
                  <span class="tick"><Icon name="check" size={13} /> Claimed</span>
                {:else}
                  <span class="meter"><span style:width="{dropPercent(d.minutes, d.required)}%"></span></span>
                  <span class="need">{progressText(d.minutes, d.required)}</span>
                  {#if d.instance}
                    <Button small disabled={claiming !== null} onclick={() => void claim(d.instance!)}>Claim</Button>
                  {/if}
                {/if}
              </li>
            {/each}
          </ul>
          {#if c.linked === false && safeLink(c.linkUrl)}
            <div class="linkrow">
              <span>Game account not linked.</span>
              <Button variant="link" hit onclick={() => link(c.linkUrl)}>Link account</Button>
            </div>
          {/if}
        </div>
      </article>
    {:else}
      <div class="none"><EmptyState icon="gift" text="No drops in progress. Watch a channel with drops on to start." /></div>
    {/each}

    {#if history.length}
      <button class="fold" aria-expanded={fold} onclick={() => (fold = !fold)}>
        <Icon name={fold ? 'chevronDown' : 'chevronRight'} size={13} />Claimed <span class="count">{history.length}</span>
      </button>
      {#if fold}
        {#each history as h, i (i)}
          <div class="hist">
            {#if h.image}<img src={h.image} alt="" width="20" height="20" loading="lazy" />{:else}<span class="dot"></span>{/if}
            <span class="dn" title={h.name}>{h.name}</span>
            {#if h.game}<span class="game">{h.game}</span>{/if}
            <span class="need">{h.at ? formatDate(new Date(h.at * 1000)) : ''}</span>
          </div>
        {/each}
      {/if}
    {/if}
  {/if}
</section>

<style>
  .drops {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 4px;
  }
  .grow {
    flex: 1;
  }
  .ready {
    color: var(--green);
    font-size: 0.82rem;
    font-weight: 600;
  }
  .camp {
    display: grid;
    grid-template-columns: 48px minmax(0, 1fr);
    gap: 12px;
    padding: 10px;
    background: var(--surface);
    border-radius: var(--r-surface);
  }
  .art {
    width: 48px;
    height: 64px;
    border-radius: var(--r-inner-3);
    object-fit: cover;
    background: var(--surface-hover);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    overflow: hidden;
    font-size: 0.9rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    display: flex;
    gap: 10px;
    min-width: 0;
    color: var(--dim);
    font-size: var(--text-hint);
  }
  .game {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ends {
    flex: none;
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }
  .where {
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-hint);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
  li,
  .hist {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 26px;
    font-size: 0.82rem;
  }
  li img,
  .hist img,
  .dot {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: var(--r-inner-3);
    object-fit: contain;
  }
  .dot {
    background: var(--surface-hover);
  }
  .dn {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .need {
    flex: none;
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .prog .dn {
    flex: 0 1 40%;
  }
  .meter {
    flex: 1;
    min-width: 40px;
    height: 6px;
    overflow: hidden;
    background: var(--surface-hover);
    border-radius: var(--r-hair-3);
  }
  .meter span {
    display: block;
    height: 100%;
    background: var(--accent-line);
  }
  .done {
    color: var(--dim);
  }
  .tick {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: auto;
    color: var(--dim);
  }
  .linkrow {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
    color: var(--muted);
    font-size: 0.82rem;
  }
  .fold {
    display: flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    margin-top: 6px;
    padding: 2px 4px;
    background: none;
    border: 0;
    border-radius: var(--r-control);
    color: var(--muted);
    font-size: 0.82rem;
    font-weight: 600;
  }
  .fold:hover {
    background: var(--surface-hover);
  }
  .count {
    color: var(--dim);
  }
  .hist {
    padding: 0 8px;
  }
  .hist .game {
    flex: 0 1 30%;
    color: var(--dim);
  }
  .none {
    display: flex;
    padding: 20px 0;
  }
</style>
