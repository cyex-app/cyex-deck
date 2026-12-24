<!-- Captions pass 7: what this tile's captions still need, its size first, and the download. Shown
     only while CC is on and something is missing. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { captionsIpc, type CaptionOffer } from '../../ipc/captions';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import type { CaptionsUI } from './captions.svelte';
  import CaptionProgress from './CaptionProgress.svelte';
  import { caveat, language, t } from './captionText';
  import { amount, problem, what } from './download';
  import { downloads } from './models.svelte';
  import { quality } from './preferences';

  let { cc }: { cc: CaptionsUI } = $props();
  let offer = $state.raw<CaptionOffer>();
  const wish = $derived({ tile: cc.tile, spoken: cc.look.spoken, english: cc.look.show === 'en' });
  const job = $derived(offer?.state === 'download' ? downloads.jobs.find((j) => offer?.state === 'download' && j.key === offer.key) : undefined);

  $effect(() => {
    // Asked again when the choice changes, a model came or went, or a download ended.
    void [downloads.models, downloads.jobs.length, quality(), cc.status.state];
    let gone = false;
    captionsIpc.offer(wish).then(
      (o) => gone || (offer = o),
      () => gone || (offer = undefined),
    );
    return () => (gone = true);
  });

  const start = () => void captionsIpc.download(wish).catch((e) => toast.error(errorText(e)));
</script>

{#if offer?.state === 'download'}
  <div class="need">
    <div class="what">
      <span>{what(offer)}</span>
      {#if !job || job.state === 'failed'}<span class="size">{amount(offer)}</span>{/if}
    </div>
    {#if job && job.state !== 'failed'}
      <CaptionProgress {job} label={what(offer)} />
    {:else}
      {#if job?.state === 'failed'}
        <p class="error" role="alert">{problem(job.problem)}</p>
      {:else}
        <p>{offer.accurate ? t.accurateHint : t.once}</p>
        {#if !offer.accurate && caveat(offer.spoken)}<p>{caveat(offer.spoken)}</p>{/if}
      {/if}
      <Button small variant="primary" onclick={start}>
        {job ? t.again : offer.left < offer.bytes ? t.goOn : t.download}
      </Button>
    {/if}
  </div>
{:else if offer?.state === 'notYet'}
  <div class="need"><p>{t.notYet(language(offer.spoken))}</p></div>
{/if}

<style>
  .need {
    display: grid;
    gap: 6px;
    margin: 0 5px 3px;
  }
  .what {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0 8px;
  }
  .size {
    margin-left: auto;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  p {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-sub);
    line-height: 1.35;
  }
  .error {
    color: var(--red);
  }
</style>
