// V114-20..22 The creator dashboard's Helix sections: schedule, subscribers and the Bits
// leaderboard, Custom Power-ups, Teams (V116-T1..T8). `account`: whose channel (the dashboard's pick).

import { invoke } from '@tauri-apps/api/core';

import type { CategoryHit } from './bindings/CategoryHit';
import type { DashBitsPeriod } from './bindings/DashBitsPeriod';
import type { DashLeader } from './bindings/DashLeader';
import type { DashPowerUp } from './bindings/DashPowerUp';
import type { DashPowerUpEdit } from './bindings/DashPowerUpEdit';
import type { DashPowerUpSwitch } from './bindings/DashPowerUpSwitch';
import type { DashSchedule } from './bindings/DashSchedule';
import type { DashSegmentEdit } from './bindings/DashSegmentEdit';
import type { DashSubPage } from './bindings/DashSubPage';
import type { DashTeamRoster } from './bindings/DashTeamRoster';
import type { DashTeams } from './bindings/DashTeams';
import type { DashTeamWrite } from './bindings/DashTeamWrite';
import type { DashVacationEdit } from './bindings/DashVacationEdit';

export const dashIpc = {
  /** V114-20 The next planned streams and the vacation, if any. */
  schedule: (account?: string | null) => invoke<DashSchedule>('dash_schedule', { account }),
  createSegment: (edit: DashSegmentEdit, account?: string | null) => invoke<void>('dash_segment_create', { edit, account }),
  updateSegment: (id: string, edit: DashSegmentEdit, account?: string | null) =>
    invoke<void>('dash_segment_update', { id, edit, account }),
  deleteSegment: (id: string, account?: string | null) => invoke<void>('dash_segment_delete', { id, account }),
  /** A window turns vacation on; null turns it off. */
  vacation: (window: DashVacationEdit | null, account?: string | null) => invoke<void>('dash_vacation', { window, account }),
  categories: (query: string, account?: string | null) => invoke<CategoryHit[]>('dash_categories', { query, account }),
  /** V114-21 A page of subscribers after `cursor`. */
  subs: (cursor: string | null, account?: string | null) => invoke<DashSubPage>('dash_subs', { cursor, account }),
  bits: (period: DashBitsPeriod, account?: string | null) => invoke<DashLeader[]>('dash_bits', { period, account }),
  /** V114-22 The channel's Custom Power-ups. */
  powerUps: (account?: string | null) => invoke<DashPowerUp[]>('dash_power_ups', { account }),
  /** The first thing Twitch would refuse about these fields; null when they look fine. */
  powerUpCheck: (edit: DashPowerUpEdit) => invoke<string | null>('dash_power_up_check', { edit }),
  createPowerUp: (edit: DashPowerUpEdit, account?: string | null) =>
    invoke<DashPowerUp | null>('dash_power_up_create', { edit, account }),
  updatePowerUp: (id: string, edit: DashPowerUpEdit, account?: string | null) =>
    invoke<DashPowerUp | null>('dash_power_up_update', { id, edit, account }),
  switchPowerUp: (id: string, change: DashPowerUpSwitch, account?: string | null) =>
    invoke<DashPowerUp | null>('dash_power_up_switch', { id, change, account }),
  deletePowerUp: (id: string, account?: string | null) => invoke<void>('dash_power_up_delete', { id, account }),
  /** V116-T1 Your teams, invites and what this build can do with them (`can`). */
  teams: (account?: string | null) => invoke<DashTeams>('dash_teams', { account }),
  /** V116-T2 A team's members, and its open invites when you own it. */
  teamRoster: (team: string, account?: string | null) => invoke<DashTeamRoster>('dash_team_roster', { team, account }),
  /** V116-T3..T6 One write; the app refuses one the source can't do. */
  teamAct: (change: DashTeamWrite, account?: string | null) => invoke<void>('dash_team_act', { change, account }),
};
