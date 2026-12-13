<!-- V115-ST5 Stats are off and nothing is kept: what they are, the privacy line, one switch on. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import Icon from '../../components/Icon.svelte';
  import { PRIVATE, S } from './strings';

  interface Props {
    onturnon: () => void;
    onsettings: () => void;
  }

  let { onturnon, onsettings }: Props = $props();
</script>

<section class="first" aria-labelledby="stats-first">
  <Icon name="chartBar" size={28} />
  <h2 id="stats-first">{S.firstTitle}</h2>
  <p>{S.firstBody}</p>
  <p class="private">{PRIVATE}</p>
  <Button variant="primary" onclick={onturnon}>{S.turnOnStats}</Button>
  <p class="hint">{S.firstHint}</p>
  <Button variant="link" hit onclick={onsettings}>{S.settings}</Button>
</section>

<style>
  .first {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    max-width: 420px;
    margin: 0 auto;
    padding: 56px 0 24px;
    color: var(--dim);
    text-align: center;
  }
  h2 {
    margin: 2px 0 0;
    color: var(--text);
    font-size: 1.05rem;
  }
  p {
    margin: 0;
    color: var(--muted);
    font-size: 0.87rem;
    line-height: 1.5;
  }
  .private {
    margin-bottom: 6px;
    color: var(--text);
  }
  .hint {
    color: var(--dim);
    font-size: 0.78rem;
  }
</style>
