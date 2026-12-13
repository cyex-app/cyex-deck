//! V115-ST11 Chat activity per account: messages per channel and day, most used emotes.

use std::collections::{BTreeMap, HashMap};

use super::Span;
use crate::clock;
use crate::model::{WatchAccountCount, WatchAccountRef, WatchChat, WatchChatChannel, WatchDayCount, WatchEmote, WatchRange};
use crate::side::ChatMonth;
use crate::store::Store;
use crate::store::files;

const EMOTES: usize = 50;
/// Bars for every day of a range up to a year; longer ones show the days with messages.
const FILL_DAYS: i64 = 366;

impl Store {
    /// An account's chat months in a span, side files written first.
    fn chat_months(&mut self, account: &str, span: &Span) -> Vec<ChatMonth> {
        let _ = self.flush();
        let lo = span.from.map(clock::month_of);
        let hi = span.to.map(clock::month_of);
        let day = clock::day_key(self.today());
        let p = self.paths.clone();
        p.chat_months(account)
            .into_iter()
            .filter(|m| lo.as_ref().is_none_or(|lo| m >= lo) && hi.as_ref().is_none_or(|hi| m <= hi))
            .map(|m| files::read_json::<ChatMonth>(&p, &p.chat(account, &m), &day, &mut self.health))
            .collect()
    }

    fn in_span(span: &Span, day: &str) -> bool {
        let Some(d) = clock::parse_day(day) else { return false };
        span.from.is_none_or(|f| d >= f) && span.to.is_none_or(|t| d <= t)
    }

    /// `account`: the one to show (falls back to the first with data). `logins`: account id -> login.
    pub fn chat(&mut self, account: Option<&str>, r: &WatchRange, logins: &HashMap<String, String>) -> WatchChat {
        let _ = self.flush();
        let ids = self.paths.chat_accounts();
        let accounts: Vec<WatchAccountRef> =
            ids.iter().map(|id| WatchAccountRef { id: id.clone(), login: logins.get(id).cloned().unwrap_or_else(|| id.clone()) }).collect();
        let Some(account) = account.filter(|a| ids.iter().any(|i| i == a)).or_else(|| ids.first().map(String::as_str)).map(str::to_owned)
        else {
            return WatchChat { accounts, ..WatchChat::default() };
        };
        let span = self.span(r);
        let months = self.chat_months(&account, &span);
        let mut per_day: BTreeMap<String, u32> = BTreeMap::new();
        let mut per_channel: HashMap<String, u32> = HashMap::new();
        let mut emotes: HashMap<String, u32> = HashMap::new();
        let mut emote_names: HashMap<String, String> = HashMap::new();
        let mut moving: HashMap<String, bool> = HashMap::new();
        let mut heat = [0u32; 168];
        let mut unplaced = 0u32;
        let mut hours_from: Option<String> = None;
        let names = &self.index().names;
        for m in &months {
            for (day, d) in m.days.iter().filter(|(day, _)| Self::in_span(&span, day)) {
                let n = d.messages();
                *per_day.entry(day.clone()).or_default() += n;
                let placed = d.placed();
                unplaced += n.saturating_sub(placed);
                if placed > 0 {
                    if hours_from.as_ref().is_none_or(|f| day < f) {
                        hours_from = Some(day.clone());
                    }
                    if let Some(date) = clock::parse_day(day) {
                        let row = usize::from(clock::weekday(date)) * 24;
                        for (h, x) in d.hours().iter().enumerate() {
                            heat[row + h] += x;
                        }
                    }
                }
                for (c, n) in &d.ch {
                    *per_channel.entry(names.resolve(c).to_owned()).or_default() += n;
                }
                for (e, n) in &d.em {
                    *emotes.entry(e.clone()).or_default() += n;
                }
            }
            emote_names.extend(m.names.iter().map(|(k, v)| (k.clone(), v.clone())));
            moving.extend(m.an.iter().map(|(k, v)| (k.clone(), *v)));
        }
        if let (Some(from), Some(to)) = (span.from, span.to)
            && (to - from).whole_days() < FILL_DAYS
        {
            let mut d = from;
            while d <= to {
                per_day.entry(clock::day_key(d)).or_default();
                let Some(next) = d.next_day() else { break };
                d = next;
            }
        }
        let messages = per_day.values().sum();
        let busiest = per_day
            .iter()
            .filter(|(_, n)| **n > 0)
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| a.0.cmp(b.0)))
            .map(|(day, n)| WatchDayCount { day: day.clone(), messages: *n });
        let mut channels: Vec<WatchChatChannel> = per_channel
            .into_iter()
            .map(|(k, n)| WatchChatChannel {
                login: names.known_login(&k),
                name: names.known_name(&k),
                avatar: names.channels.get(&k).and_then(|c| c.avatar.clone()),
                key: k,
                messages: n,
            })
            .collect();
        channels.sort_by(|a, b| b.messages.cmp(&a.messages).then_with(|| a.name.cmp(&b.name)));
        let mut emotes: Vec<WatchEmote> = emotes
            .into_iter()
            .filter_map(|(k, uses)| {
                let (provider, id) = k.split_once(':')?;
                let animated = moving.get(&k).copied();
                Some(WatchEmote { provider: provider.into(), id: id.into(), name: emote_names.get(&k).cloned().unwrap_or_default(), uses, animated })
            })
            .collect();
        emotes.sort_by(|a, b| b.uses.cmp(&a.uses).then_with(|| a.name.cmp(&b.name)));
        emotes.truncate(EMOTES);
        let days = per_day.into_iter().map(|(day, messages)| WatchDayCount { day, messages }).collect();
        WatchChat { accounts, account: Some(account), messages, channels, days, busiest, emotes, heat: heat.to_vec(), unplaced, hours_from }
    }

    /// Messages in one channel per account, in a span.
    pub(crate) fn chat_for_channel(&mut self, key: &str, span: &Span, logins: &HashMap<String, String>) -> Vec<WatchAccountCount> {
        let mut out = Vec::new();
        for account in self.paths.chat_accounts() {
            let months = self.chat_months(&account, span);
            let names = &self.index().names;
            let n: u32 = months
                .iter()
                .flat_map(|m| m.days.iter())
                .filter(|(day, _)| Self::in_span(span, day))
                .flat_map(|(_, d)| d.ch.iter())
                .filter(|(c, _)| names.resolve(c) == key)
                .map(|(_, n)| *n)
                .sum();
            if n > 0 {
                out.push(WatchAccountCount { login: logins.get(&account).cloned().unwrap_or_else(|| account.clone()), account, messages: n });
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.messages));
        out
    }
}
