// Subscriptions (1.28) and Twitch's own pages in the app (3.8, 1.27).

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { ChannelSub } from './bindings/ChannelSub';
import type { Checkout } from './bindings/Checkout';
import type { CheckoutOpen } from './bindings/CheckoutOpen';
import type { SubsChanged } from './bindings/SubsChanged';
import type { Shop } from './bindings/Shop';
import type { ShopUser } from './bindings/ShopUser';
import type { MySubs } from './bindings/MySubs';
import type { Streak } from './bindings/Streak';
import type { StreakChanged } from './bindings/StreakChanged';
import type { StreakStatus } from './bindings/StreakStatus';

/** Twitch pages the app opens in its Twitch window. */
export type TwitchPage = 'wallet' | 'subscriptions' | 'bits' | 'subscribe' | 'gift';

export const subsIpc = {
  mine: (account: string) => invoke<MySubs>('subs_mine', { account }),
  channel: (account: string, login: string) => invoke<ChannelSub | null>('subs_channel', { account, login }),
  shareResub: (account: string, login: string, tokenId: string, message: string, streak: boolean) =>
    invoke<void>('subs_share_resub', { account, login, tokenId, message, streak }),
  /** V108-N23 The watch streak the account can share in a channel, if any. */
  streak: (account: string, login: string) => invoke<Streak>('subs_streak', { account, login }),
  /** V114-06 The streak for the Bits menu: count, streams to the next share, earned. */
  streakStatus: (account: string, login: string) => invoke<StreakStatus>('subs_streak_status', { account, login }),
  /** V108-N23 Posts it to chat as Twitch's own notice. Only from a click. */
  shareStreak: (account: string, channelId: string, milestoneId: string, value: number) =>
    invoke<void>('subs_share_streak', { account, channelId, milestoneId, value }),
  /** V108-N23 Follows the milestones topic while a prompt could show. */
  watchStreak: (account: string, on: boolean) => invoke<void>('subs_watch_streak', { account, on }),
  onStreak: (handler: (e: StreakChanged) => void) => listen<StreakChanged>('subs:streak', (e) => handler(e.payload)),
  prime: (account: string, channelId: string) => invoke<void>('subs_prime', { account, channelId }),
  stopRenewal: (account: string, subId: string) => invoke<void>('subs_stop_renewal', { account, subId }),
  /** Opens a Twitch page in the account's Twitch window. */
  page: (account: string, kind: TwitchPage, login: string | null = null) =>
    invoke<void>('twitch_page', { account, kind, login }),
  /** Opens any twitch.tv address there. */
  open: (account: string, url: string) => invoke<void>('twitch_open', { account, url }),
  /** Clears the account's sign-in on Twitch's pages. */
  signOut: (account: string) => invoke<void>('twitch_sign_out', { account }),
  /** V108-04 Twitch's login in the account's Twitch window; `true` once signed in there. */
  connect: (account: string) => invoke<boolean>('twitch_connect', { account }),
  /** V108-04 The accounts whose Twitch pages are signed in. */
  connected: () => invoke<string[]>('twitch_connected'),
  onConnected: (handler: (accounts: string[]) => void) =>
    listen<string[]>('twitch-pages:changed', (e) => handler(e.payload)),
  /** V116-SG9 What the channel sells and where the account stands (`account` null: signed out). */
  shop: (account: string | null, login: string, recipient = '') =>
    invoke<Shop | null>('subs_shop', { account, login, recipient }),
  /** V116-SG1 Whether the channel sells subs. */
  sells: (login: string) => invoke<boolean>('subs_sells', { login }),
  /** V116-SG5 `null`: no such user. */
  canGift: (account: string, recipient: string, productId: string) =>
    invoke<boolean | null>('subs_can_gift', { account, recipient, productId }),
  searchUsers: (text: string) => invoke<ShopUser[]>('subs_search_users', { text }),
  /** V116-SG7 Twitch's checkout page in the account's Twitch window. Only from the primary button. */
  checkout: (account: string, product: string, checkout: Checkout, channelId: string, login: string) =>
    invoke<CheckoutOpen>('subs_checkout', { account, product, checkout, channelId, login }),
  /** V116-SG11 Twitch's login in the account's Twitch window, then the checkout there. Only from Sign in. */
  checkoutSignIn: (account: string, product: string, checkout: Checkout, channelId: string, login: string) =>
    invoke<boolean>('subs_checkout_sign_in', { account, product, checkout, channelId, login }),
  /** V116-SG14 Twitch's login in the account's Twitch window, then the page there. Only from Sign in. */
  pageSignIn: (account: string, kind: TwitchPage, login: string | null = null) =>
    invoke<boolean>('twitch_page_sign_in', { account, kind, login }),
  /** V116-SG11 Whether the account's Twitch window is signed in to twitch.tv. */
  webSession: (account: string) => invoke<boolean>('twitch_web_session', { account }),
  /** V116-SG8 The account's Twitch window closed. */
  onTwitchClosed: (handler: (account: string) => void) =>
    listen<string>('twitch-window:closed', (e) => handler(e.payload)),
  /** V116-38 A checkout in the Twitch window ended (finished, left or closed): read again. */
  onChanged: (handler: (c: SubsChanged) => void) => listen<SubsChanged>('subs:changed', (e) => handler(e.payload)),
};
