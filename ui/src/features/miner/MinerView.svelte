<!-- The points miner (08): on or off, which account mines, and its channels (1.31,
     1.33, 1.44, W3), stats (1.32) and log (W4). Settings → Miner has the rest. -->
<script lang="ts">
  import { onMount } from 'svelte';
  import Avatar from '../../components/Avatar.svelte';
  import NeedsSignIn from '../../components/NeedsSignIn.svelte';
  import Icon from '../../components/Icon.svelte';
  import IconButton from '../../components/IconButton.svelte';
  import { type MenuEntry, openMenuAt } from '../../components/menu.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Toggle from '../../components/Toggle.svelte';
  import { tooltip } from '../../components/tooltip.svelte';
  import { accounts } from '../../lib/accounts.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { statusLine } from './badges';
  import { miner } from './miner.svelte';
  import MinerBets from './MinerBets.svelte';
  import MinerChannels from './MinerChannels.svelte';
  import MinerDrops from './MinerDrops.svelte';
  import MinerHeaderStats from './MinerHeaderStats.svelte';
  import MinerLog from './MinerLog.svelte';
  import MinerStats from './MinerStats.svelte';
  import { whoName } from '../../lib/who.svelte';

  interface Props {
    /** Opens Settings → Miner. */
    onsettings: () => void;
  }

  let { onsettings }: Props = $props();

  type Page = 'channels' | 'drops' | 'bets' | 'stats' | 'log';
  const PAGES: { value: Page; label: string }[] = [
    { value: 'channels', label: 'Channels' },
    { value: 'drops', label: 'Drops' },
    { value: 'bets', label: 'Bets' },
    { value: 'stats', label: 'Stats' },
    { value: 'log', label: 'Log' },
  ];
  let page = $state<Page>('channels');

  // V115-P2 The channel rows come along in the status only while this page is open.
  onMount(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void miner.watchRows().then((un) => (gone ? un() : (off = un)));
    return () => {
      gone = true;
      off?.();
    };
  });

  const s = $derived(settings.v.miner);
  const able = $derived(accounts.list.filter((a) => a.features.includes('miner')));
  const owner = $derived(
    accounts.list.find((a) => a.userId === (miner.status?.account ?? s.account ?? accounts.current?.userId)),
  );
  const line = $derived.by(() => {
    const st = miner.status;
    if (!s.enabled) return ''; // the Mining switch already says so
    if (!st) return '';
    if (st.problem) return st.problem;
    const badge = statusLine({ badges: miner.badges, focus: miner.focus, channels: st.channels, streakBreak: st.streakBreak });
    if (badge) return badge;
    const mining = miner.mining;
    const watching = st.channels.filter((c) => c.watching).map((c) => whoName(c.login, c.name));
    const parts = [];
    if (mining.length) parts.push(`Mining ${mining.join(' and ')}`);
    if (watching.length) parts.push(`watching ${watching.join(' and ')} here`);
    if (parts.length) return parts.join(', ');
    return st.channels.some((c) => c.live) ? 'Starting…' : 'Nothing live to mine';
  });

  function pickAccount(e: MouseEvent) {
    const items: MenuEntry[] = able.map((a) => ({
      label: a.displayName,
      checked: a.userId === miner.status?.account,
      run: () => void settings.patch('miner', { account: a.userId }),
    }));
    openMenuAt(e, items);
  }
</script>

<div class="miner">
  <header>
    <h1>Miner</h1>
    {#if owner}
      <button class="account" disabled={able.length < 2} onclick={pickAccount}>
        <Avatar src={owner.avatar} name={owner.displayName} size={20} />
        <span class="cap-text">{owner.displayName}</span>
        {#if able.length > 1}<Icon name="chevronDown" size={14} />{/if}
      </button>
    {/if}
    <Segmented label="Page" options={PAGES} value={page} onchange={(p) => (page = p)} />
    <span class="status" class:on={miner.mining.length > 0}>{line}</span>
    <span class="grow"></span>
    <span class="switch" use:tooltip={{ label: 'Mining', hint: 'Watches channels in the background to collect points and drops.' }}>
      <span class="sw-label">Mining</span>
      <Toggle label="Mining" checked={s.enabled} onchange={(enabled) => void settings.patch('miner', { enabled })} />
    </span>
    <IconButton icon="settings" label="Miner settings" hint="Which channels win, raids, bets and drops." onclick={onsettings} />
  </header>

  {#if s.enabled && able.length && miner.status?.header}<MinerHeaderStats header={miner.status.header} />{/if}

  <div class="scroll">
    {#if !able.length}
      <div class="note">
        <NeedsSignIn kind="gql" text="The miner needs it." />
      </div>
    {:else if page === 'channels'}
      <MinerChannels />
    {:else if page === 'drops'}
      <MinerDrops />
    {:else if page === 'bets'}
      <MinerBets {onsettings} />
    {:else if page === 'stats'}
      <MinerStats />
    {:else}
      <MinerLog />
    {/if}
  </div>
</div>

<style>
  .miner {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    /* V114-52 Five pages: in a narrow window the page switch takes a row of its own. */
    flex-wrap: wrap;
    gap: 10px;
    padding: 12px 20px;
    border-bottom: 1px solid var(--border);
  }
  h1 {
    margin: 0 4px 0 0;
    font-size: 1.05rem;
  }
  .account {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px 0 4px;
    background: none;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    font-size: 0.8rem;
  }
  .account:disabled {
    opacity: 1;
    cursor: default;
  }
  .account:not(:disabled):hover {
    background: var(--surface-hover);
  }
  .status {
    /* Takes what is left and is cut there; it never pushes the header onto a new row. */
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    color: var(--dim);
    font-size: 0.82rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status.on {
    color: var(--accent-text);
  }
  .switch {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .sw-label {
    color: var(--muted);
    font-size: 0.82rem;
  }
  .grow {
    flex: 1;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 12px 20px 40px;
    /* V115-S2 Opaque, so it scrolls on its own layer (HomeView). */
    background: var(--page);
  }
  .note {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
