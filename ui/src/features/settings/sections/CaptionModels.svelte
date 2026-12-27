<!-- Captions pass 7: the downloaded caption models, what they take, and a way to remove them. -->
<script lang="ts">
  import Button from '../../../components/Button.svelte';
  import ConfirmButton from '../../../components/ConfirmButton.svelte';
  import Row from '../../../components/Row.svelte';
  import { captionsIpc, type CaptionModel, type CaptionModels } from '../../../ipc/captions';
  import { errorText } from '../../../lib/errors';
  import { formatBytes } from '../../../lib/format';
  import { toast } from '../../../lib/toast.svelte';
  import CaptionNotices from '../../captions/CaptionNotices.svelte';
  import CaptionProgress from '../../captions/CaptionProgress.svelte';
  import { language, t } from '../../captions/captionText';
  import { problem, what } from '../../captions/download';
  import { downloads, onModels } from '../../captions/models.svelte';
  import SectionHead from '../SectionHead.svelte';

  let models = $state.raw<CaptionModels>();
  let removing = $state<string>();
  let licences = $state(false);

  const read = () => void captionsIpc.models().then((m) => (models = m), () => {});
  $effect(() => {
    read();
    return onModels(read);
  });

  const total = $derived(models ? models.list.reduce((sum, m) => sum + m.bytes, models.shared) : 0);
  const name = (m: CaptionModel) =>
    m.translation ? t.intoEnglish(language(m.languages[0])) : m.accurate ? t.accurate : language(m.languages[0]);

  async function remove(m: CaptionModel) {
    removing = m.id;
    try {
      await captionsIpc.remove(m.id);
    } catch (e) {
      toast.error(errorText(e));
    }
    removing = undefined;
    read();
  }
</script>

{#if models}
  <SectionHead title={t.modelsTitle}>{models.canDownload || models.list.length ? t.modelsHint : t.noHost}</SectionHead>
  {#each models.list as m (m.id)}
    <Row label={name(m)} hint={[formatBytes(m.bytes), m.accurate && m.languages.map(language).join(', '), m.inUse && t.inUse].filter(Boolean).join(' · ')}>
      {#if removing === m.id}
        <Button small disabled>{t.removing}</Button>
      {:else if models.canRemove && m.inUse}
        <ConfirmButton label={t.remove} confirm={m.translation ? t.removeTranslation : t.removeInUse} disabled={!!removing} onconfirm={() => void remove(m)} />
      {:else if models.canRemove}
        <Button small disabled={!!removing} onclick={() => void remove(m)}>{t.remove}</Button>
      {/if}
    </Row>
  {/each}
  {#each downloads.jobs as j (j.key)}
    {@const label = what({ ...j, speech: true })}
    <Row {label} hint={j.state === 'failed' ? problem(j.problem) : undefined}>
      {#if j.state === 'failed'}
        <Button small onclick={() => void captionsIpc.cancelDownload(j.key)}>{t.dismiss}</Button>
      {:else}
        <div class="job"><CaptionProgress job={j} {label} /></div>
      {/if}
    </Row>
  {/each}
  {#if !models.list.length && !downloads.jobs.length && models.canDownload}<p>{t.noModels}</p>{/if}
  <p class="foot">
    {#if models.list.length}<span>{models.shared ? t.totalShared(formatBytes(total), formatBytes(models.shared)) : t.total(formatBytes(total))}</span>{/if}
    <Button small variant="link" hit onclick={() => (licences = true)}>{t.licences}</Button>
  </p>
  {#if licences}<CaptionNotices offered={models.offered} onclose={() => (licences = false)} />{/if}
{/if}

<style>
  .job {
    width: 260px;
    max-width: 100%;
  }
  p {
    margin: 10px 0;
    color: var(--muted);
    font-size: var(--text-sub);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    align-items: center;
  }
</style>
