<!-- V116-42 Debug report: an opt-in recording of the app's own activity and a report file the
     user can send to the developer. Nothing is sent from here. -->
<script lang="ts">
  import Button from '../../../components/Button.svelte';
  import Row from '../../../components/Row.svelte';
  import Toggle from '../../../components/Toggle.svelte';
  import { debugIpc } from '../../../ipc/debug';
  import { everyShown } from '../../../lib/awake';
  import { errorText } from '../../../lib/errors';
  import { formatBytes } from '../../../lib/format';
  import { settings } from '../../../lib/settings.svelte';
  import { toast } from '../../../lib/toast.svelte';
  import SectionHead from '../SectionHead.svelte';

  const on = $derived(settings.v.general.diagnostics === true);

  let bytes = $state(0);
  $effect(() => {
    void on;
    const read = () =>
      void debugIpc
        .status()
        .then((s) => (bytes = s.bytes))
        .catch(() => {});
    read();
    return everyShown(read, 10_000);
  });

  let saving = $state(false);
  async function save() {
    saving = true;
    try {
      const path = await debugIpc.saveReport();
      const name = path.split(/[\\/]/).pop() ?? path;
      toast.success(`Saved ${name}`);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      saving = false;
    }
  }
</script>

<SectionHead title="Debug report" />
<p class="intro">For sending to the developer when something goes wrong. Nothing is sent anywhere: you choose whether to share the file.</p>

<Row
  setting="general.diagnostics"
  label="Record diagnostics"
  hint={on
    ? `Recording cyex deck’s own activity on this PC: CPU and memory, stutters, player and sound events, failed requests. ${formatBytes(bytes)} so far, 50 MB at most.`
    : "Records only cyex deck’s own activity on this PC. Off by default."}
>
  <Toggle label="Record diagnostics" checked={on} onchange={(v) => settings.patch('general', { diagnostics: v })} />
</Row>
<Row setting="about:debugReport" label="Save report" hint="One file in Downloads: the recording, logs and system details. Sign-ins, tokens, names and chat are left out.">
  <Button small disabled={saving} onclick={() => void save()}>{saving ? 'Saving…' : 'Save report'}</Button>
</Row>

<style>
  .intro {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 0.82rem;
  }
</style>
