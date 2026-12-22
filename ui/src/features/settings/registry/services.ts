// V116-24 Online services (V116-25: a block on Settings › About): one entry per group, read
// from the group list, and the privacy notice link.

import { SERVICE_GROUPS } from '../services.ts';
import type { Entry } from './entry';

const WORDS = ['privacy', 'online services', 'third party', 'data', 'network', 'tracking', 'telemetry', 'turn off'];

export const SERVICES: Entry[] = [
  ...SERVICE_GROUPS.map(
    (g): Entry => ({
      id: `services:${g.id}`,
      page: 'about',
      label: g.label,
      description: g.off,
      keywords: [...WORDS, ...g.keywords],
    }),
  ),
  {
    id: 'services:privacy',
    page: 'about',
    label: 'Privacy notice',
    description: 'What each service gets, and every switch one by one.',
    keywords: WORDS,
  },
];
