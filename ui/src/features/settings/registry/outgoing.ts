// V114-39 V114-40 Settings for what you send: shortened links and the name colour cycle (Chat page).

import type { Entry } from './entry';

export const OUTGOING: Entry[] = [
  {
    id: 'chat.shortenLinks.service',
    page: 'chat',
    label: 'Shorten links you send',
    description: 'Long links in your messages go out as short ones, from is.gd, v.gd or a service of your own.',
    keywords: ['url shortener', 'short link', 'is.gd', 'v.gd', 'link', 'shorten'],
  },
  {
    id: 'chat.shortenLinks.minLength',
    page: 'chat',
    label: 'Shorten links longer than',
    description: 'Shorter links stay as they are.',
    keywords: ['url shortener', 'link length'],
    anchor: 'chat.shortenLinks.service',
  },
  {
    id: 'chat.shortenLinks.template',
    page: 'chat',
    label: 'Your link shortener’s address',
    description: 'An https address with {url} where the link goes. It answers with the short link as plain text.',
    keywords: ['url shortener', 'custom', 'template'],
    anchor: 'chat.shortenLinks.service',
  },
  {
    id: 'chat.colorCycle.accounts',
    page: 'chat',
    label: 'Name color cycle',
    description: 'Your name color changes after each message you send, for the accounts you pick.',
    keywords: ['rainbow', 'name colour', 'username color', 'change color', 'cycle', 'colour'],
  },
  {
    id: 'chat.colorCycle.colors',
    page: 'chat',
    label: 'Name color cycle colors',
    description: 'Hex colors in order. Empty uses Twitch’s named colors. Hex colors need Prime or Turbo.',
    keywords: ['rainbow', 'prime', 'turbo', 'hex', 'colour list'],
    anchor: 'chat.colorCycle.accounts',
  },
];
