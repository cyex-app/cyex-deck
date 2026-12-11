<!-- V114-21 Dashboard › Community › Supporters: your subscribers and the Bits leaderboard,
     two tabs in one section to keep the menu short. -->
<script lang="ts">
  import Card from '../../components/PanelCard.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import BitsBoard from './BitsBoard.svelte';
  import SubsList from './SubsList.svelte';

  type Tab = 'subs' | 'bits';
  const TABS: { value: Tab; label: string }[] = [
    { value: 'subs', label: 'Subscribers' },
    { value: 'bits', label: 'Bits' },
  ];

  let tab = $state<Tab>('subs');
</script>

<Card title="Supporters" flush>
  {#snippet tools()}
    <Segmented options={TABS} value={tab} label="Subscribers or Bits" onchange={(t) => (tab = t)} />
  {/snippet}
  {#if tab === 'subs'}<SubsList />{:else}<BitsBoard />{/if}
</Card>
