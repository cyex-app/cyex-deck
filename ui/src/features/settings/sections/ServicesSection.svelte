<!-- V116-24 Online services: one switch per group of optional services, as on the installer's
     page. Off turns each of its settings off; on puts them back on. Changed one by one on their
     own pages, a group shows "Partly on". -->
<script lang="ts">
  import Row from '../../../components/Row.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import type { SettingsValues } from '../../../ipc/settings';
  import { systemIpc } from '../../../ipc/system';
  import { errorText } from '../../../lib/errors';
  import { settings } from '../../../lib/settings.svelte';
  import { toast } from '../../../lib/toast.svelte';
  import { pageOf } from '../registry/pages';
  import { PRIVACY_URL, SERVICE_GROUPS, serviceState, servicePatches, type ServiceGroup } from '../services';
  import SectionHead from '../SectionHead.svelte';

  const values = $derived(settings.v as unknown as Record<string, unknown>);

  async function set(g: ServiceGroup, on: boolean) {
    for (const [partition, patch] of Object.entries(servicePatches(g, on))) {
      await settings.patch(partition as keyof SettingsValues, patch as never);
    }
  }

  function hint(g: ServiceGroup, mixed: boolean): string {
    return mixed ? `${g.off} Partly on: some are off in ${pageOf(g.page)?.label ?? 'their page'}.` : g.off;
  }

  function open(e: MouseEvent) {
    e.preventDefault();
    systemIpc.openLink(PRIVACY_URL).catch((err) => toast.error(errorText(err)));
  }
</script>

<SectionHead title="Online services" level={2} page="services" />
<p class="intro">Twitch is always on: the app needs it.</p>

{#each SERVICE_GROUPS as g (g.id)}
  {@const st = serviceState(values, g)}
  <Row setting={`services:${g.id}`} label={g.label} hint={hint(g, st === 'mixed')}>
    <span class="switch">
      {#if st === 'mixed'}<span class="mixed">Partly on</span>{/if}
      <Toggle label={g.label} checked={st !== 'off'} onchange={(on) => void set(g, on)} />
    </span>
  </Row>
{/each}

<p class="foot" data-setting="services:privacy">
  What each service gets, and every switch one by one:
  <a href={PRIVACY_URL} onclick={open}>Privacy notice</a>
</p>

<style>
  .intro {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 0.82rem;
  }
  .switch {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
  }
  .mixed {
    color: var(--muted);
    font-size: 0.78rem;
    white-space: nowrap;
  }
  .foot {
    margin: 14px 0 0;
    color: var(--muted);
    font-size: 0.82rem;
  }
  .foot a {
    color: var(--text);
    text-decoration: underline;
    text-decoration-color: var(--border-strong);
    text-underline-offset: 2px;
  }
  .foot a:hover {
    text-decoration-color: currentColor;
  }
</style>
