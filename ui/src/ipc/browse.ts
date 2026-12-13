import { invoke } from '@tauri-apps/api/core';

import type { Category } from './bindings/Category';
import type { CategoryStreams } from './bindings/CategoryStreams';
import type { ChannelCard } from './bindings/ChannelCard';
import type { ChannelSchedule } from './bindings/ChannelSchedule';
import type { Clip } from './bindings/Clip';
import type { FollowsUpdate } from './bindings/FollowsUpdate';
import type { ClipPeriod } from './bindings/ClipPeriod';
import type { ClipSort } from './bindings/ClipSort';
import type { NextStream } from './bindings/NextStream';
import type { Page } from './bindings/Page';
import type { Recap } from './bindings/Recap';
import type { SearchResults } from './bindings/SearchResults';
import type { Story } from './bindings/Story';
import type { StreamFilter } from './bindings/StreamFilter';
import type { Team } from './bindings/Team';
import type { TeamRef } from './bindings/TeamRef';

export const homeIpc = {
  /** 1.6 The account's follows. `force` fetches the whole list again. */
  follows: (account: string, force = false) => invoke<ChannelCard[]>('home_follows', { account, force }),
  /** V115-L2 What changed since version `have` of the list (`null`: the whole list). */
  followsUpdate: (account: string, force: boolean, have: number | null) =>
    invoke<FollowsUpdate>('home_follows_update', { account, force, have }),
  /** H2 Channels by user id. */
  channels: (ids: string[]) => invoke<ChannelCard[]>('home_channels', { ids }),
};

export const discoverIpc = {
  streams: (filter: StreamFilter, after: string | null = null) =>
    invoke<Page<ChannelCard>>('discover_streams', { filter, after }),
  categories: (after: string | null = null) => invoke<Page<Category>>('discover_categories', { after }),
  /** `null` if there's no such category. */
  category: (slug: string, filter: StreamFilter, after: string | null = null) =>
    invoke<CategoryStreams | null>('discover_category', { slug, filter, after }),
  search: (text: string) => invoke<SearchResults>('discover_search', { text }),
  searchMore: (text: string, after: string) => invoke<Page<ChannelCard>>('discover_search_more', { text, after }),
  /** H4 Empty without a GQL sign-in. */
  followedCategories: (account: string) => invoke<Category[]>('discover_followed_categories', { account }),
  /** V114-24 A category's clips. */
  categoryClips: (slug: string, period: ClipPeriod, sort: ClipSort) =>
    invoke<Clip[]>('category_clips', { slug, period, sort }),
  /** V114-24 Twitch's trending clips. */
  trendingClips: () => invoke<Clip[]>('trending_clips'),
};

export const recapsIpc = {
  /** V114-26 The recap of each channel (user ids) that has one, newest first. Needs a GQL sign-in. */
  followed: (account: string, ids: string[]) => invoke<Recap[]>('recaps_followed', { account, ids }),
  /** V114-26 One channel's recap parts, oldest first. */
  stories: (account: string, channelId: string) => invoke<Story[]>('channel_recap_stories', { account, channelId }),
};

export const teamIpc = {
  /** V114-27 The team a channel shows, if any. */
  ofChannel: (login: string) => invoke<TeamRef | null>('channel_team', { login }),
  /** V114-27 A team's page; null if there's no such team. */
  page: (name: string) => invoke<Team | null>('team_page', { name }),
};

export const scheduleIpc = {
  /** V108-N03 A channel's upcoming streams and vacation. */
  channel: (login: string) => invoke<ChannelSchedule>('schedule_channel', { login }),
  /** V108-N03 The next planned stream of each channel (by user id) that has one. */
  next: (ids: string[]) => invoke<NextStream[]>('schedule_next', { ids }),
  /** V108-N03 Saves the schedule as an .ics file; the path, or null when cancelled. */
  saveIcs: (login: string, name: string) => invoke<string | null>('schedule_save_ics', { login, name }),
};
