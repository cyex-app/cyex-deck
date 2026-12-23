// V103-13 Settings in the Watching group: Player, Captions, Miner and Stats.

import { t } from '../../captions/captionText.ts';
import type { Entry } from './entry';

/** A prediction setting, shown once betting is on. */
const bet = (field: string, label: string, description?: string, keys?: string[]): Entry => ({
  id: `miner.bets.${field}`,
  page: 'miner',
  label,
  description,
  keywords: ['predictions', 'bet'],
  keys,
  anchor: 'miner.bets.enabled',
});

/** V115-ST4 A Stats row below the switch. */
const stat = (field: string, label: string, description?: string, keywords?: string[]): Entry => ({
  id: `stats.${field}`,
  page: 'stats',
  label,
  description,
  keywords: ['stats', ...(keywords ?? [])],
});

export const WATCHING: Entry[] = [
  // Captions (V118-40)
  {
    id: 'general.captions', page: 'captions', needs: 'captions', label: t.title, description: t.settingsHint,
    keywords: ['CC', 'subtitles', 'translation', 'opacity', 'font', 'outline', 'size', 'high contrast',
      'quality', 'accuracy', 'model', 'download', 'remove', 'licenses', 'licences', 'color', 'colour'],
    keys: ['source','spoken','show','place.x','place.y','width','maxLines','align','font','size',
      'weight','color','outline','back','backOpacity','contrast','model'].map(k => 'general.captions.' + k),
  },
  // Player
  {
    id: 'player.blockAds',
    page: 'player',
    label: 'Block ads',
    description: 'Cuts Twitch’s ads out of streams, or plays a clean copy while they run.',
    keywords: ['ads', 'adblock', 'commercials'],
  },
  {
    id: 'player.lowLatency',
    page: 'player',
    needs: 'lowLatency',
    label: 'Low latency',
    description: 'A few seconds behind the stream instead of about ten.',
    keywords: ['delay'],
  },
  {
    id: 'player.liveRewind',
    page: 'player',
    label: 'Live VODs',
    description: 'Go back in live streams where Twitch allows it.',
    keywords: ['rewind', 'dvr', 'live vod', 'stream rewind', 'go back'],
  },
  {
    id: 'player.replayMinutes',
    page: 'player',
    label: 'Replay',
    description: 'Go back in what played here, where Twitch has no rewind. Dropped after a pause of over 10 minutes.',
    keywords: ['rewind', 'go back', 'replay', 'dvr', 'buffer', 'timeshift'],
  },
  {
    id: 'player.seekStep',
    page: 'player',
    label: 'Skip step',
    description: 'How far Left and Right, or J and L, jump.',
    keywords: ['arrow', 'seek', 'skip', 'keys', 'j', 'l'],
  },
  {
    id: 'player.quality',
    page: 'player',
    label: 'Quality',
    description: 'What players start in.',
    keywords: ['resolution', 'source', '1080p', '720p'],
  },
  {
    id: 'player.offlineScreens',
    page: 'player',
    label: 'Offline screens',
    description: 'A channel’s own clip or picture from cyex.tv while it’s offline.',
    keywords: ['offline', 'offline picture', 'banner', 'cyex.tv', 'animated', 'still picture', 'loop', 'clip', 'video'],
  },
  {
    id: 'player.awayMode',
    page: 'player',
    label: 'Tabs out of sight',
    description: 'A stream in a background tab or minimized window drops to lowest quality or audio only.',
    keywords: ['save resources', 'background', 'minimized', 'audio only', 'lowest', 'battery', 'ram', 'cpu'],
  },
  {
    id: 'player.awaySecs',
    page: 'player',
    label: 'After',
    description: 'How long a tab is out of sight before it drops.',
    keywords: ['save resources', 'delay', 'background', 'minute'],
    anchor: 'player.awayMode',
  },
  {
    id: 'player.pauseHidden',
    page: 'player',
    label: 'Pause animations when hidden',
    description: 'Animated emotes and chat effects rest while the window is hidden or minimized.',
    keywords: ['save resources', 'emotes', 'animated', 'minimized', 'gif'],
  },
  {
    id: 'player:proxy',
    page: 'player',
    label: 'Ad-block proxy',
    description: 'When no clean copy is found, streams load through this HTTP proxy.',
    keywords: ['ads', 'adblock', 'vpn', 'country'],
  },

  // Miner
  {
    id: 'miner.order',
    page: 'miner',
    label: 'What goes first',
    description: 'Which channels the miner picks: starred, watch streaks, drops, points, list order.',
    keywords: ['priority', 'order', 'channel points', 'starred', 'stars', 'longest watch streak', 'list order', 'fewest points', 'most points', 'multiplier'],
  },
  {
    id: 'miner.fillSlots',
    page: 'miner',
    label: 'Fill empty slots',
    description: 'Free slots go to the next live channels in your list.',
    keywords: ['slots', 'rules', 'order', 'channel points'],
  },
  {
    id: 'miner.source',
    page: 'miner',
    label: 'Use my follows',
    description: 'Your follows count after your list, minus the ones you skip. Off: only your list.',
    keywords: ['follows', 'following', 'followed', 'skip', 'list', 'channels', 'slots'],
  },
  {
    id: 'miner.badges.auto',
    page: 'miner',
    label: 'Earn badges on their own',
    description: 'Picks every open watch-time badge. Off: tick the ones you want in the Miner view.',
    keywords: ['badges', 'campaign', 'watch time'],
  },
  {
    id: 'miner.badges.findChannels',
    page: 'miner',
    label: 'Find channels for badges',
    description: 'Watches up to 10 channels per badge outside your list, never added to it.',
    keywords: ['badges', 'helper', 'channels'],
  },
  {
    id: 'miner.claimInTabs',
    page: 'miner',
    label: 'Bonus chests in open tabs',
    description: 'With each tab’s account, not only in mined channels.',
    keywords: ['claim', 'channel points'],
  },
  { id: 'miner.claimMoments', page: 'miner', label: 'Claim moments', keywords: ['moments'] },
  {
    id: 'miner.joinRaids',
    page: 'miner',
    label: 'Join raids',
    description: 'Goes along with a raid for its points.',
    keywords: ['raid'],
  },
  {
    id: 'miner.claimDrops',
    page: 'miner',
    label: 'Claim drops',
    description: 'Twitch wants the game account linked first.',
    keywords: ['drops', 'rewards'],
  },
  {
    id: 'miner.watchingEarns',
    page: 'miner',
    label: 'Watching here earns points',
    description: 'Streams you watch in the app count like on twitch.tv, drops included.',
    keywords: ['channel points', 'watch time'],
  },
  {
    id: 'miner.goals',
    page: 'miner',
    label: 'Community goals',
    description: 'Puts points toward a channel’s goals on its own.',
    keywords: ['channel points'],
  },
  {
    id: 'miner.chat',
    page: 'miner',
    label: 'Sit in their chats',
    description: 'Some channel bots reward people in chat.',
    keywords: ['presence', 'join chat'],
  },
  {
    id: 'miner.bets.enabled',
    page: 'miner',
    label: 'Bet on predictions',
    description: 'Spends points.',
    keywords: ['predictions', 'gamble'],
  },
  { ...bet('strategy', 'Prediction pick', 'Which side the miner bets on.'), keywords: ['predictions', 'bet', 'underdog', 'most voters', 'best payout'] },
  bet('outcome', 'Prediction side', '1 is the first (blue) side.'),
  bet('gap', 'Close bets', 'Gap between the two sides’ voters. Close bets go to the better payout.'),
  bet('percent', 'Bet size', 'Percent of your balance, with an example.'),
  bet('maxPoints', 'Most points per bet'),
  bet('keep', 'Points to keep', 'No bets while the balance is at or under this.'),
  bet('stealth', 'Stay small', 'Never bet more than the biggest bet on that side.'),
  bet('delay', 'When to bet', undefined, ['miner.bets.delayMode']),
  bet('filter', 'Only bet if', undefined, ['miner.bets.filter.by', 'miner.bets.filter.cmp', 'miner.bets.filter.value']),

  // V115-ST4 Stats
  {
    id: 'stats.enabled',
    page: 'stats',
    label: 'Keep stats',
    description: 'Everything stays on this PC. Nothing is sent anywhere.',
    keywords: ['watch time', 'statistics', 'history', 'lurkr', 'privacy'],
  },
  stat('watchTime', 'Watch time', 'Minutes per channel and category, by day and hour.', ['hours watched']),
  stat('streamParts', 'Parts of streams', 'Which parts of each stream you saw, for Continue in VOD. Needs watch time.', ['resume', 'continue in vod']),
  stat('chat', 'Chat activity', 'How many messages you send per channel and your most used emotes. Never the messages.', ['messages', 'emotes']),
  stat('milestones', 'Milestones', 'A small note when you pass a total, like 100 hours with a channel.', ['achievements']),
  stat('keep', 'Keep for', 'Older months are deleted on the 1st.', ['retention', 'delete old']),
  stat('countHeard', 'Streams you only hear', 'A stream in a tab you can’t see counts while it isn’t muted.', ['background', 'audio']),
  stat('countVods', 'Count VODs'),
  stat('countClips', 'Count clips'),
  stat('excluded', 'Channels not counted', 'Nothing is counted for these, not even chat.', ['exclude', 'ignore']),
  { id: 'stats:export', page: 'stats', label: 'Export stats', description: 'A JSON file with everything kept.', keywords: ['backup', 'json', 'download'] },
  { id: 'stats:delete', page: 'stats', label: 'Delete stats', description: 'The last hour, today, 7 or 30 days, or everything.', keywords: ['clear', 'remove', 'erase'] },
];
