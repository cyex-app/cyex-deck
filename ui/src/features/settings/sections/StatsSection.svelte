<!-- V115-ST4 Settings › Stats: the switch first; everything below is greyed and inert while it's
     off, except "Your data" when something is kept. What's kept, what counts, channels not
     counted, export and delete (ST13, ST14). Everything stays on this PC. -->
<script lang="ts">
  import Button from '../../../components/Button.svelte';
  import ConfirmButton from '../../../components/ConfirmButton.svelte';
  import IconButton from '../../../components/IconButton.svelte';
  import { openMenuAt } from '../../../components/menu.svelte';
  import Row from '../../../components/Row.svelte';
  import Segmented from '../../../components/Segmented.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { ChannelInfo } from '../../../ipc/bindings/ChannelInfo';
  import type { TabChannel } from '../../../ipc/bindings/TabChannel';
  import { statsIpc, type StatsKeep, type StatsMilestones, type StatsSettings, type WatchStatus } from '../../../ipc/stats';
  import { errorText } from '../../../lib/errors';
  import { formatBytes } from '../../../lib/format';
  import { toast } from '../../../lib/toast.svelte';
  import { dayLabel } from '../../stats/format';
  import { patchStats, statsPrefs } from '../../stats/prefs.svelte';
  import { isExcluded, MAX_EXCLUDED } from '../../stats/rules';
  import { DELETE_SCOPES, type DeleteScope, deleteRequest } from '../../stats/scopes';
  import { PRIVATE, S } from '../../stats/strings';
  import { statsPlace } from '../../stats/view.svelte';
  import ChannelPicker from '../../tabs/ChannelPicker.svelte';
  import SectionHead from '../SectionHead.svelte';

  const p = $derived(statsPrefs());
  const save = (patch: Partial<StatsSettings>) => void patchStats(patch);

  const MILESTONES: { value: StatsMilestones; label: string }[] = [
    { value: 'card', label: 'Corner card' },
    { value: 'page', label: 'Page only' },
    { value: 'off', label: 'Off' },
  ];
  const KEEP: { value: StatsKeep; label: string }[] = [
    { value: 'forever', label: 'Forever' },
    { value: 'years5', label: '5 years' },
    { value: 'years2', label: '2 years' },
    { value: 'year1', label: '1 year' },
  ];

  let status = $state.raw<WatchStatus | null>(null);
  async function readStatus() {
    try {
      status = await statsIpc.status();
    } catch {
      status = null;
    }
  }
  $effect(() => {
    void p.enabled;
    void statsPlace.rev;
    void readStatus();
  });
  const hasData = $derived(!!status?.hasData);

  // Channels not counted.
  let text = $state('');
  let picked = $state<ChannelInfo | null>(null);
  function add() {
    if (!picked) return;
    const c: TabChannel = { id: picked.id, login: picked.login, name: picked.name };
    if (isExcluded(p.excluded, c)) toast.info(`${c.name} is on the list already.`);
    else if (p.excluded.length >= MAX_EXCLUDED) toast.info(`${MAX_EXCLUDED} at most.`);
    else save({ excluded: [...p.excluded, c] });
    text = '';
    picked = null;
  }
  const removeExcluded = (c: TabChannel) => save({ excluded: p.excluded.filter((x) => x.id !== c.id) });

  function rowMenu(e: MouseEvent, c: TabChannel) {
    openMenuAt(e, [{ label: S.deleteChannel, icon: 'trash', danger: true, confirm: S.clickToDelete, run: () => void remove({ kind: 'channel', key: c.id }, S.deleted) }]);
  }

  // Your data.
  let scope = $state<DeleteScope>('hour');
  let exporting = $state(false);

  async function exportFile() {
    exporting = true;
    try {
      await statsIpc.export();
    } catch (e) {
      toast.error(errorText(e, 'export the stats'));
    } finally {
      exporting = false;
    }
  }

  async function remove(req: Parameters<typeof statsIpc.remove>[0], done: string) {
    try {
      await statsIpc.remove(req);
      toast.success(done);
      statsPlace.changed();
    } catch (e) {
      toast.error(errorText(e, 'delete the stats'));
    }
  }
</script>

<SectionHead title="Stats" level={2} page="stats" />

<Row setting="stats.enabled" label="Keep stats" hint={PRIVATE}>
  <Toggle label="Keep stats" checked={p.enabled} onchange={(enabled) => save({ enabled })} />
</Row>
{#if !p.enabled && hasData}<p class="note">{S.turnedOff}</p>{/if}

<div class="block" class:off={!p.enabled} inert={!p.enabled}>
  <SectionHead title={S.whatsKept} />
  <Row setting="stats.watchTime" label="Watch time" hint="Minutes per channel and category, by day and hour.">
    <Toggle label="Watch time" checked={p.watchTime} onchange={(watchTime) => save({ watchTime })} />
  </Row>
  <Row setting="stats.streamParts" label="Parts of streams" hint="Which parts of each stream you saw, for Continue in VOD. Needs watch time.">
    <Toggle label="Parts of streams" checked={p.streamParts && p.watchTime} disabled={!p.watchTime} onchange={(streamParts) => save({ streamParts })} />
  </Row>
  <Row setting="stats.chat" label="Chat activity" hint="How many messages you send per channel and your most used emotes. Never the messages.">
    <Toggle label="Chat activity" checked={p.chat} onchange={(chat) => save({ chat })} />
  </Row>
  <Row setting="stats.milestones" label="Milestones" hint="A small note when you pass a total, like 100 hours with a channel.">
    <Segmented label="Milestones" options={MILESTONES} value={p.milestones} onchange={(milestones) => save({ milestones })} />
  </Row>
  <Row setting="stats.keep" label="Keep for" hint="Older months are deleted on the 1st.">
    <Segmented label="Keep for" options={KEEP} value={p.keep} onchange={(keep) => save({ keep })} />
  </Row>

  <SectionHead title={S.whatCounts} />
  <Row setting="stats.countHeard" label="Streams you only hear" hint="A stream in a tab you can’t see counts while it isn’t muted.">
    <Toggle label="Streams you only hear" checked={p.countHeard} onchange={(countHeard) => save({ countHeard })} />
  </Row>
  <Row setting="stats.countVods" label="VODs">
    <Toggle label="VODs" checked={p.countVods} onchange={(countVods) => save({ countVods })} />
  </Row>
  <Row setting="stats.countClips" label="Clips">
    <Toggle label="Clips" checked={p.countClips} onchange={(countClips) => save({ countClips })} />
  </Row>

  <SectionHead title={S.notCounted} setting="stats.excluded" />
  <p class="note">Nothing is counted for these, not even chat.</p>
  <div class="add">
    <div class="picker" role="presentation" onkeydown={(e) => { if (e.key === 'Escape' && text) { e.stopPropagation(); text = ''; } }}>
      <ChannelPicker bind:text bind:picked onsubmit={add} />
    </div>
    <Button disabled={!picked} onclick={add}>Add</Button>
  </div>
  {#if p.excluded.length}
    <ul class="excluded">
      {#each p.excluded as c (c.id)}
        <li>
          <span class="cap-text name">{c.name}</span>
          <IconButton icon="x" label="Remove" hint="Counted again from now." onclick={() => removeExcluded(c)} />
          <IconButton icon="more" label={S.moreActions} haspopup="menu" onclick={(e) => rowMenu(e, c)} />
        </li>
      {/each}
    </ul>
  {/if}
</div>

<div class="block" class:off={!p.enabled && !hasData} inert={!p.enabled && !hasData}>
  <SectionHead title={S.yourData} />
  {#if status?.since}
    <p class="note num">{S.keptSince(dayLabel(status.since))} · {formatBytes(status.bytes)}</p>
  {/if}
  <Row setting="stats:export" label="Export" hint={S.exportHint}>
    <Button icon="download" disabled={exporting || !hasData} onclick={() => void exportFile()}>Export</Button>
  </Row>
  <Row setting="stats:delete" label="Delete">
    <div class="delete">
      <Segmented label="What to delete" options={DELETE_SCOPES} value={scope} onchange={(v) => (scope = v)} neutral />
      <ConfirmButton
        label="Delete"
        confirm={S.clickToDelete}
        variant="danger"
        disabled={!hasData}
        onconfirm={() => void remove(deleteRequest(scope, Date.now()), scope === 'all' ? S.deletedAll : S.deleted)}
      />
    </div>
  </Row>
</div>

<style>
  .block {
    transition: opacity var(--fast) ease-out;
  }
  .block.off {
    opacity: 0.5;
  }
  .note {
    margin: 8px 0;
    color: var(--dim);
    font-size: var(--text-hint, 0.78rem);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .add {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    max-width: 520px;
  }
  .picker {
    flex: 1;
    min-width: 0;
  }
  .excluded {
    max-width: 520px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  .excluded li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 0 4px 8px;
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* V117-19 On the right like the other rows; under the label, still right-aligned, only when the row is too narrow. */
  .delete {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
  }
  :global(.row[data-setting='stats:delete']) {
    flex-wrap: wrap;
  }
  :global(.row[data-setting='stats:delete'] > .control) {
    flex: 1 1 auto;
    justify-content: flex-end;
  }
</style>
