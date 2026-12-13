// V115-ST4..ST16 Every fixed line of the Stats view and its settings, as the spec gives them.

export const PRIVATE = 'Everything stays on this PC. Nothing is sent anywhere.';

export const S = {
  title: 'Stats',
  settings: 'Stats settings',
  settingsHint: 'Your own watch time, streams, chat and milestones.',
  keptSince: (date: string) => `Kept since ${date}`,

  firstTitle: 'Watch stats',
  firstBody: 'How long you watch each channel and category, the parts of streams you saw, and what you say in chat.',
  turnOnStats: 'Turn on stats',
  firstHint: 'Counting starts now. Turn it off or delete it any time in Settings.',
  offLine: 'Stats are off. Nothing new is counted.',
  turnOn: 'Turn on',

  hidden: 'Hidden in streamer mode',
  showAnyway: 'Show anyway',

  back: 'Back',
  page: 'Page',
  range: 'Range',

  overviewEmpty: 'Nothing yet. Watch a stream and it shows up here within a minute.',
  topChannels: 'Top channels',
  topCategories: 'Top categories',
  recentDays: 'Recent days',
  allChannels: 'All channels',
  allCategories: 'All categories',
  heatmap: 'When you watch',
  less: 'Less',
  more: 'More',
  emptyRange: 'Nothing watched in this range.',

  monthEmpty: (month: string) => `Nothing watched in ${month}.`,
  prevMonth: 'Previous month',
  nextMonth: 'Next month',
  dayPieces: 'What you watched',
  dayChat: (n: string) => `${n} messages sent`,

  searchChannels: 'Search channels',
  noChannelMatch: 'No channel matches.',
  noChannelsInRange: 'No channels in this range.',
  openChannel: 'Open channel',
  dontCount: 'Don’t count this channel',
  deleteChannel: 'Delete its stats',
  clickToDelete: 'Click to delete',
  moreActions: 'More',

  searchCategories: 'Search categories',
  noCategoryMatch: 'No category matches.',
  noCategoriesInRange: 'No categories in this range.',
  noCategory: 'No category',

  streams: 'Streams',
  clips: 'Clips',
  noStreams: 'No streams yet.',
  noClips: 'No clips yet.',
  continueVod: 'Continue in VOD',
  opensAt: (at: string) => `Opens the VOD at ${at}`,
  watchedEnd: 'Watched to the end',
  watchAgain: 'Watch again',
  findVod: 'Find the VOD',
  vodUnknown: 'The VOD isn’t known yet.',
  showMore: 'Show more',

  chatOff: 'Chat activity is off.',
  noMessages: 'No messages sent yet.',
  account: 'Account',
  messagesInRange: 'Messages',
  channelsChatted: 'Channels',
  busiestDay: 'Busiest day',
  perDay: 'Messages per day',
  perChannel: 'By channel',
  topEmotes: 'Most used emotes',

  milestonesOff: 'Milestones are off.',
  noMilestones: 'None yet. The first is 10 hours with one channel.',
  reached: 'Reached',
  nextUp: 'Next up',
  showAll: (n: number) => `Show all ${n}`,
  showFewer: 'Show fewer',

  // Settings › Stats
  turnedOff: 'Nothing new is counted. What’s kept stays until you delete it.',
  whatsKept: 'What’s kept',
  whatCounts: 'What counts',
  notCounted: 'Channels not counted',
  yourData: 'Your data',
  exportHint: 'A JSON file with everything kept.',
  deleted: 'Deleted.',
  deletedAll: 'Deleted everything.',
} as const;
