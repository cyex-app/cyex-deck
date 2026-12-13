<!-- V115-ST15 Streamer mode with "Hide stats" on: the page shows nothing until "Show anyway". -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import { S } from './strings';

  interface Props {
    onshow: () => void;
  }

  let { onshow }: Props = $props();
</script>

<div class="cover">
  <EmptyState icon="eyeOff" text={S.hidden}>
    <Button onclick={onshow}>{S.showAnyway}</Button>
  </EmptyState>
</div>

<style>
  .cover {
    flex: 1;
    display: flex;
    padding: 56px 0;
  }
</style>
