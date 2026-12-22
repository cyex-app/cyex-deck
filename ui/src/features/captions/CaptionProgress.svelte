<!-- Captions pass 7: a model on its way: a bar, how far it is, and a way to stop it. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { captionsIpc, type CaptionJob } from '../../ipc/captions';
  import { errorText } from '../../lib/errors';
  import { toast } from '../../lib/toast.svelte';
  import { t } from './captionText';
  import { part, progress } from './download';

  let { job, label }: { job: CaptionJob; label: string } = $props();
  const done = $derived(part(job));
  const cancel = () => void captionsIpc.cancelDownload(job.key).catch((e) => toast.error(errorText(e)));
</script>

<div class="going">
  <div class="bar" role="progressbar" aria-label={label} aria-valuenow={Math.round(done * 100)} aria-valuemin={0} aria-valuemax={100}
    aria-valuetext={progress(job)}>
    <div class="fill" style:transform="scaleX({done})"></div>
  </div>
  <span class="amount">{progress(job)}</span>
  <Button small onclick={cancel}>{t.cancel}</Button>
</div>

<style>
  .going {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 6px 8px;
    min-width: 0;
  }
  .bar {
    grid-column: 1 / -1;
    height: 4px;
    border-radius: var(--r-inner);
    background: var(--border-strong);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent-line);
    transform-origin: left;
    transition: transform var(--base) ease-out;
  }
  .amount {
    color: var(--muted);
    font-size: var(--text-sub);
    font-variant-numeric: tabular-nums;
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }
</style>
