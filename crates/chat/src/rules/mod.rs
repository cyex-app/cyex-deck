//! What the user's rules do to a message as it arrives (2.6, F2, F4, F6, C2): hide it,
//! swap words, highlight it, flag near-duplicates, count repeats, and name the feed tabs
//! it's copied into. Your name and replies ping first, then words (V106-33: old mentions
//! and phrases in one list). Built once from settings; every room shares it.

mod compile;
pub mod pcre;
pub mod when;
mod words;

use std::collections::{HashMap, HashSet};

use cyex_settings::schema::{Alert, BlockedShow, Highlights};

use crate::lookalike;
use crate::mentions::{self, MentionSet};
use crate::model::{ChatMessage, Client, Flag, Fragment, Highlight, HighlightKind, ModRole, NoticeKind, Reply, Sender, plain};
use crate::similar::{RepeatCheck, SimilarCheck};
use compile::Rule;
use when::{Cond, Ctx};

/// V105-16 A Chatterino (PCRE2) highlight pattern in the Rust flavor, ready to store, or
/// why it can't be imported.
pub fn import_regex(pattern: &str) -> Result<String, String> {
    let rust = pcre::to_rust(pattern)?;
    match compile::highlight_error(&rust) {
        Some(e) => Err(e),
        None => Ok(rust),
    }
}

/// V118-31 What a reply shows instead of a hidden person's line.
const QUOTE_HIDDEN: &str = "Message hidden";

/// What happened to a message, for the app: sounds, the taskbar, pop-ups, feed tabs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub sound: bool,
    pub flash: bool,
    /// V104-01 A Windows pop-up.
    pub notify: bool,
    /// V104-01 The first match's own sound file, played instead of the chime.
    pub sound_file: Option<String>,
    /// F4 Feed tabs to copy it into.
    pub routes: Vec<String>,
}

impl Outcome {
    /// V106-33 What every match adds: sound (its own file wins if it's the first), flash,
    /// pop-up, the Mentions tab (`show`), its feed tab.
    pub fn add(&mut self, a: &Alert) {
        self.sound |= a.sound;
        self.flash |= a.flash;
        self.notify |= a.notify;
        if a.sound && !a.sound_file.is_empty() && self.sound_file.is_none() {
            self.sound_file = Some(a.sound_file.clone());
        }
        if a.show {
            self.feed();
        }
        if !a.route.is_empty() && !self.has_route(&a.route) {
            self.routes.push(a.route.clone());
        }
    }

    /// The Mentions feed tab, once.
    pub fn feed(&mut self) {
        if !self.has_route(mentions::FEED) {
            self.routes.push(mentions::FEED.to_owned());
        }
    }

    /// R22 One test for both: "Mentions" and "mentions" are the same tab.
    fn has_route(&self, r: &str) -> bool {
        self.routes.iter().any(|x| x.trim().eq_ignore_ascii_case(r.trim()))
    }

    pub fn pings(&self) -> bool {
        self.sound || self.flash || self.notify
    }
}

#[derive(Default)]
pub struct Rules {
    builtin: Vec<(HighlightKind, Alert)>,
    /// V106-33 Your name and replies to you, when that row is on.
    me: Option<Alert>,
    replies: Option<Alert>,
    /// V106-33 Old mentions and phrases, in list order.
    words: MentionSet,
    /// V110-C59 Each word row's conditions, by its place in the list.
    word_when: Vec<Option<Cond>>,
    /// V116-13 The Global mentions list (empty while its switch is off), for chats open in
    /// the app (`Ctx::home`): there a match is the chat's own mention.
    global: MentionSet,
    /// V116-13 Every signed-in account: their lines are never a global mention.
    own_ids: HashSet<String>,
    users: Vec<Rule>,
    badges: Vec<(String, compile::BadgeMatch, Alert, Option<Cond>)>,
    apps: Vec<(Client, Alert, Option<Cond>)>,
    /// V110-C59 The longest burst any rule asks for, (messages, ms): rooms count only then.
    burst: Option<(usize, i64)>,
    /// V118-30 Ignored highlights: by user id, and by login where the id isn't known.
    never: HashSet<String>,
    never_ids: HashSet<String>,
    /// C27 Channels that never ping.
    muted: HashSet<String>,
    /// C28
    hidden_users: HashSet<String>,
    /// V108-N07 Hidden in one chat only: user id -> channel logins.
    hidden_here: HashMap<String, HashSet<String>>,
    /// C32 Ignores only (V106-33: words have their own).
    lookalikes: bool,
    ignores: Vec<compile::Ignore>,
    blocked: Option<BlockedShow>,
    /// F2 Twitch blocks of every signed-in account, by user id.
    blocked_ids: HashSet<String>,
    pub similar: Option<SimilarCheck>,
    pub similar_own: bool,
    pub repeat: Option<RepeatCheck>,
    /// V111-48 Names typed without `@` open the usercard when the room knows them.
    pub plain_names: bool,
    /// V114-36 Gift notices stay separate lines instead of merging into their mass gift's.
    pub gifts_each: bool,
}

impl Rules {
    pub fn new(h: &Highlights) -> Self {
        let builtin = [
            (HighlightKind::FirstMessage, &h.first_message),
            (HighlightKind::Redeemed, &h.redeemed),
            (HighlightKind::Sub, &h.subs),
            (HighlightKind::Announcement, &h.announcements),
            (HighlightKind::WatchStreak, &h.watch_streaks),
            (HighlightKind::Own, &h.own),
        ]
        .into_iter()
        .filter(|(_, b)| b.enabled)
        .map(|(k, b)| (k, b.alert.clone()))
        .collect();
        let s = &h.similar;
        let word_when: Vec<Option<Cond>> = h.phrases.iter().map(|p| Cond::new(p.when.as_ref())).collect();
        let users = compile::users(&h.users);
        let badges: Vec<_> = h
            .badges
            .iter()
            .filter(|b| b.enabled && !b.is_blank())
            .map(|b| {
                let (set, want) = compile::badge(&b.badge);
                (set, want, b.alert.clone(), Cond::new(b.when.as_ref()))
            })
            .collect();
        let apps: Vec<_> = h
            .apps
            .iter()
            .filter(|a| a.enabled)
            .map(|a| (compile::client(a.app), a.alert.clone(), Cond::new(a.when.as_ref())))
            .collect();
        let ignores = compile::ignores(&h.ignores);
        let burst = word_when
            .iter()
            .chain(users.iter().map(|r| &r.when))
            .chain(badges.iter().map(|b| &b.3))
            .chain(apps.iter().map(|a| &a.2))
            .chain(ignores.iter().map(|i| &i.when))
            .filter_map(|c| c.as_ref()?.burst())
            .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)));
        Self {
            builtin,
            me: h.me.enabled.then(|| h.me.alert.clone()),
            replies: h.replies.enabled.then(|| h.replies.alert.clone()),
            words: MentionSet::new(&h.phrases),
            word_when,
            global: MentionSet::new(&h.global_rules()),
            own_ids: HashSet::new(),
            users,
            badges,
            apps,
            burst,
            never: h.never.iter().filter(|l| !h.never_ids.contains_key(*l)).cloned().collect(),
            never_ids: h.never_ids.values().cloned().collect(),
            muted: h.muted.iter().cloned().collect(),
            hidden_users: h.hidden_users.iter().filter(|u| u.channel.is_empty()).map(|u| u.id.clone()).collect(),
            hidden_here: h.hidden_users.iter().filter(|u| !u.channel.is_empty()).fold(
                HashMap::new(),
                |mut by: HashMap<String, HashSet<String>>, u| {
                    by.entry(u.id.clone()).or_default().insert(u.channel.clone());
                    by
                },
            ),
            lookalikes: h.lookalikes,
            ignores,
            blocked: h.blocked.enabled.then_some(h.blocked.show),
            blocked_ids: HashSet::new(),
            similar: s.enabled.then(|| SimilarCheck {
                threshold: f32::from(s.threshold) / 100.0,
                max_age_ms: i64::from(s.max_age_secs) * 1000,
                depth: usize::from(s.depth),
                same_user: s.same_user,
            }),
            similar_own: s.own,
            repeat: None,
            plain_names: false,
            gifts_each: false,
        }
    }

    /// V110-C59 Rooms keep each sender's recent message times only when this is set.
    pub fn burst(&self) -> Option<(usize, i64)> {
        self.burst
    }

    pub fn set_blocked(&mut self, ids: HashSet<String>) {
        self.blocked_ids = ids;
    }

    /// V116-13 The signed-in accounts' user ids.
    pub fn set_own_ids(&mut self, ids: HashSet<String>) {
        self.own_ids = ids;
    }


    /// C27 This chat never plays sounds or flashes.
    pub fn muted(&self, channel: &str) -> bool {
        self.muted.contains(channel)
    }

    /// V107-Mq, V118-30 This person's highlights are ignored (global mentions check it too). A
    /// name whose id is known matches by id alone, so a rename changes nothing.
    pub fn never(&self, s: &Sender) -> bool {
        self.never_ids.contains(&s.id) || self.never.contains(&s.login)
    }

    /// V118-30 Something an ignored person typed that Activity lists: a highlighted message or an
    /// announcement. Subs, raids and other events aren't about what they wrote and stay.
    pub fn ignored_line(&self, m: &ChatMessage) -> bool {
        let typed = m.has(Flag::Highlighted) || m.notice.as_ref().is_some_and(|n| n.kind == NoticeKind::Announcement);
        typed && m.sender.as_ref().is_some_and(|s| self.never(s))
    }

    /// The text ignores match against: C32 folds look-alike letters.
    fn text_of(&self, m: &ChatMessage) -> String {
        let text = crate::model::plain(&m.body);
        if self.lookalikes {
            lookalike::fold(&text)
        } else {
            text
        }
    }

    /// V108-N07 `id` is hidden for you in `channel` (everywhere, or just there).
    pub fn hides_user(&self, id: &str, channel: &str) -> bool {
        self.hidden_users.contains(id) || self.hidden_here.get(id).is_some_and(|c| c.contains(channel))
    }

    /// V118-31 The same people are hidden in every chat.
    pub fn hides_same(&self, other: &Self) -> bool {
        self.hidden_users == other.hidden_users
    }

    /// V119-10 The same people are hidden in the same places: nothing shown has to go.
    pub fn same_people(&self, other: &Self) -> bool {
        self.hidden_users == other.hidden_users
            && self.hidden_here == other.hidden_here
            && self.blocked == other.blocked
            && self.blocked_ids == other.blocked_ids
    }

    /// V118-31 `id` is hidden for you in every chat.
    pub fn hides_everywhere(&self, id: &str) -> bool {
        self.hidden_users.contains(id)
    }

    /// V118-31 Nothing of `id` shows in `channel`: hidden for you, or blocked on Twitch and not let
    /// through by "Still show them" for our `role` there (asked only then; `None`: a viewer or
    /// not known). Chats, Global mentions, quoted replies and Activity all ask this.
    pub fn hides_person(&self, id: &str, channel: &str, role: impl FnOnce() -> Option<ModRole>) -> bool {
        if self.hides_user(id, channel) {
            return true;
        }
        let Some(show) = self.blocked.filter(|_| self.blocked_ids.contains(id)) else { return false };
        !match show {
            BlockedShow::Never => false,
            BlockedShow::Moderator => role().is_some(),
            BlockedShow::Broadcaster => role() == Some(ModRole::Broadcaster),
        }
    }

    /// V118-31 A reply that quotes someone hidden or blocked: the quote goes, the reply stays.
    pub fn hush_quote(&self, m: &mut ChatMessage, ctx: &Ctx) {
        if let Some(r) = m.reply.as_mut()
            && r.parent_was.is_none()
            && self.hides_quoted(r, ctx)
        {
            r.parent_was = Some(std::mem::replace(&mut r.parent_body, QUOTE_HIDDEN.to_owned()));
        }
    }

    fn hides_quoted(&self, r: &Reply, ctx: &Ctx) -> bool {
        !r.parent_user.is_empty() && self.hides_person(&r.parent_user, ctx.channel, || ctx.role)
    }

    /// V118-S2 The quote of `m` was hidden and its person shows again: `m` with the quote back.
    pub fn unhush_quote(&self, m: &ChatMessage, ctx: &Ctx) -> Option<ChatMessage> {
        let r = m.reply.as_ref()?;
        if r.parent_was.is_none() || self.hides_quoted(r, ctx) {
            return None;
        }
        let mut m = m.clone();
        let r = m.reply.as_mut()?;
        r.parent_body = r.parent_was.take()?;
        Some(m)
    }

    /// F2 Hidden from `ctx`'s room, given our role in it. Copies still go to `routes`.
    pub fn hidden(&self, m: &ChatMessage, ctx: &Ctx, routes: &mut Vec<String>) -> bool {
        if m.sender.as_ref().is_some_and(|s| self.hides_person(&s.id, ctx.channel, || ctx.role)) {
            return true;
        }
        let text = self.text_of(m);
        let mut hide = false;
        for ig in self
            .ignores
            .iter()
            .filter(|i| i.block && when::holds(i.when.as_ref(), ctx) && i.matcher.is_match(&text))
        {
            hide = true;
            if !ig.route.is_empty() {
                routes.push(ig.route.clone());
            }
        }
        hide
    }

    /// F2 Swaps ignored words in the text parts of a message.
    pub fn replace(&self, m: &mut ChatMessage, ctx: &Ctx) {
        for ig in self.ignores.iter().filter(|i| !i.block && when::holds(i.when.as_ref(), ctx)) {
            for f in &mut m.body {
                if let Fragment::Text { text } = f
                    && let Some(new) = ig.matcher.replace(text, &ig.replace)
                {
                    *text = new;
                }
            }
        }
    }

    /// 2.6 Picks the highlight; the first rule to match sets the color (Chatterino's
    /// order: your name, replies, words), and every match adds its sound, flash and feed tabs.
    /// V106-33 `Flag::Mention` is settled here: your name or a reply only while that row is
    /// on (O2: off is fully off), or a word with the Mentions tab on (Q10).
    /// V110-C59 A rule whose conditions don't hold in `ctx` is skipped.
    pub fn highlight(&self, m: &mut ChatMessage, ctx: &Ctx) -> Outcome {
        let mut pick = Pick::default();
        let builtin = |k: HighlightKind| self.builtin.iter().find(|(b, _)| *b == k).map(|(_, a)| a);
        let own = m.has(Flag::Own);
        let me = self.me.as_ref().filter(|_| !own && m.has(Flag::NamesMe));
        let reply = self.replies.as_ref().filter(|_| !own && m.has(Flag::RepliesToMe));
        let mut mentioned = me.is_some() || reply.is_some();
        if m.has(Flag::Mention) {
            m.flags.retain(|f| *f != Flag::Mention);
        }
        // V118-30 Ignored highlights: nothing they type lights up, pings, counts as a mention or
        // reaches a feed, your name and replies included. Only the event rows below still see them.
        let ignored = m.sender.as_ref().is_some_and(|s| self.never(s));
        mentioned &= !ignored;
        if let Some(sender) = m.sender.as_ref().filter(|_| !ignored) {
            // Q4 Both always go to the Mentions tab (sanitize locks `show` on too).
            for a in me.into_iter().chain(reply) {
                pick.mention(a);
                pick.out.feed();
            }
            if !own && !self.words.is_empty() {
                let text = plain(&m.body);
                self.words.each_match(&text, &mut String::new(), |r| {
                    // V110-C59
                    if !when::holds(self.word_when.get(r.index).and_then(Option::as_ref), ctx) {
                        return;
                    }
                    // V110-C57 The rule that sets the color may keep it to its matched words.
                    let first = pick.hit.is_none();
                    let marked = first && r.words_only;
                    if r.alert.show {
                        pick.mention(&r.alert);
                        mentioned = true;
                    } else {
                        pick.take(HighlightKind::Rule, &r.alert);
                    }
                    if marked && let Some(h) = pick.hit.as_mut() {
                        let marks = words::marks(&m.body, &r.spans(&text));
                        h.words = (!marks.is_empty()).then_some(marks);
                    }
                });
            }
            if own && let Some(a) = builtin(HighlightKind::Own) {
                pick.take(HighlightKind::Own, a);
            }
            for r in self
                .users
                .iter()
                .filter(|r| when::holds(r.when.as_ref(), ctx) && r.matcher.is_match(&sender.login))
            {
                pick.take(HighlightKind::Rule, &r.alert);
            }
            for (set, want, a, c) in &self.badges {
                if when::holds(c.as_ref(), ctx)
                    && sender
                    .badges
                    .iter()
                    .any(|b| *b.set == **set && want.matches(&b.version))
                {
                    pick.take(HighlightKind::Rule, a);
                }
            }
            if let Some(client) = m.meta.client {
                for (_, a, _) in self
                    .apps
                    .iter()
                    .filter(|(c, _, w)| *c == client && when::holds(w.as_ref(), ctx))
                {
                    pick.take(HighlightKind::Rule, a);
                }
            }
            if m.has(Flag::Highlighted)
                && let Some(a) = builtin(HighlightKind::Redeemed)
            {
                pick.take(HighlightKind::Redeemed, a);
            }
            if m.has(Flag::FirstMessage)
                && let Some(a) = builtin(HighlightKind::FirstMessage)
            {
                pick.take(HighlightKind::FirstMessage, a);
            }
            // V116-13 Global mentions rows show here like the chat's own: a row with the Mentions
            // tab on is a mention, one without only colours. Last, so any own rule keeps its
            // colour. Sounds and feeds come from the global path (`chat::global`), not from here.
            // V117-16 In every chat, not only ones open when the line came: a chat opened later
            // shows its kept lines and history in the row's colour too.
            if !own && !self.global.is_empty() && !self.own_ids.contains(&sender.id) {
                let text = plain(&m.body);
                self.global.each_match(&text, &mut String::new(), |r| {
                    let first = pick.hit.is_none();
                    if r.alert.show {
                        mentioned = true;
                    }
                    if first {
                        let kind = if r.alert.show { HighlightKind::Mention } else { HighlightKind::Rule };
                        pick.color(kind, &r.alert.color);
                        if r.words_only && let Some(h) = pick.hit.as_mut() {
                            let marks = words::marks(&m.body, &r.spans(&text));
                            h.words = (!marks.is_empty()).then_some(marks);
                        }
                    }
                });
            }
        }
        let notice = match m.notice.as_ref().map(|n| n.kind) {
            Some(NoticeKind::Sub | NoticeKind::Gift) => Some(HighlightKind::Sub),
            Some(NoticeKind::Announcement) if !ignored => Some(HighlightKind::Announcement),
            Some(NoticeKind::Milestone) => Some(HighlightKind::WatchStreak),
            _ => None,
        };
        if let Some(kind) = notice
            && let Some(a) = builtin(kind)
        {
            pick.take(kind, a);
        }
        // Q10 Counts as a mention: the tab lights up, filters and search see it.
        if mentioned {
            m.set(Flag::Mention);
        }
        if pick.hit.is_some() {
            m.meta.highlight = pick.hit.map(Box::new);
        }
        pick.out
    }
}

/// The highlight so far and what every match asked for.
#[derive(Default)]
struct Pick {
    out: Outcome,
    hit: Option<Highlight>,
}

impl Pick {
    fn color(&mut self, kind: HighlightKind, color: &str) {
        if self.hit.is_none() {
            self.hit = Some(Highlight {
                kind,
                color: (!color.is_empty()).then(|| color.to_owned()),
                words: None,
            });
        }
    }

    fn take(&mut self, kind: HighlightKind, a: &Alert) {
        self.color(kind, &a.color);
        self.out.add(a);
    }

    fn mention(&mut self, a: &Alert) {
        self.take(HighlightKind::Mention, a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// V108-N07 Everywhere hides in every chat; a chat-only entry hides in that chat alone.
    #[test]
    fn hidden_user_scope() {
        use cyex_settings::schema::HiddenUser;
        let at = |id: &str, channel: &str| HiddenUser { id: id.into(), login: id.into(), channel: channel.into() };
        let h = Highlights { hidden_users: vec![at("1", ""), at("2", "chan")], ..Highlights::default() };
        let rules = Rules::new(&h);
        assert!(rules.hides_user("1", "chan") && rules.hides_user("1", "other"));
        assert!(rules.hides_user("2", "chan") && !rules.hides_user("2", "other"));
        assert!(!rules.hides_user("3", "chan"));
    }

    #[test]
    fn routes_dedup_ignoring_case() {
        let mut o = Outcome::default();
        o.add(&Alert { route: "mentions".into(), ..Alert::default() });
        o.add(&Alert { show: true, ..Alert::default() });
        o.add(&Alert { route: "MENTIONS".into(), show: true, ..Alert::default() });
        assert_eq!(o.routes, ["mentions"]);
    }
}
