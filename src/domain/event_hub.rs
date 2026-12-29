//! The hub that hands every game event to its subscribers, the Python plugins among them.
//!
//! The hooks talk to the hub through the [`GameEvents`] port. Subscribers are tried by priority and,
//! within one priority, in the order in which they subscribed. Every subscriber sees every event,
//! also after another one vetoed it: a veto sticks, and no later subscriber can undo it. A changed
//! text is handed on to the next subscriber. Inside the Python subscriber the plugins keep the rules
//! of minqlx, where the last word wins.

use alloc::borrow::Cow;
use alloc::sync::Arc;
use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};

use arc_swap::ArcSwap;

use super::console_capture::ConsoleCapture;
use super::derived_events::{Derived, Deriver, GameState};
use super::game_events::{ChatScope, GameEvents, Team, TeamChoice, UserinfoDecision, VoteResult};
use super::player_death::PlayerDeath;
use super::priority::Priority;
use super::stats_events::{GameEnd, GameStart, MatchEvent, MatchReader, RoundEnd, TeamSwitch};
#[cfg(feature = "demo-recording")]
use crate::demo_capture::catalog::RecordingInfo;

/// Names a subscription so that it can be cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SubscriptionId(u64);

#[derive(Clone)]
struct Subscription {
    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "only the tests take a subscriber out again, the plugins stay until the server ends"
        )
    )]
    id: SubscriptionId,
    priority: Priority,
    subscriber: Arc<dyn GameEvents>,
}

/// Hands the events to the subscribers in the order of their priority.
#[derive(Default)]
pub(crate) struct EventHub {
    subscriptions: ArcSwap<Vec<Subscription>>,
    next_id: AtomicU64,
    deriver: Deriver,
    matches: MatchReader,
    console_capture: Arc<ConsoleCapture>,
}

impl fmt::Debug for EventHub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventHub")
            .field("subscribers", &self.subscriptions.load().len())
            .finish_non_exhaustive()
    }
}

impl EventHub {
    /// A hub that reads the game through `state` to tell what the commands and configstrings mean:
    /// a vote, a change of the team, the start of a round.
    pub(crate) fn with_state(state: Arc<dyn GameState>) -> Self {
        Self {
            deriver: Deriver::new(state),
            ..Self::default()
        }
    }

    /// Records what the console prints in the capture, as long as it catches a command.
    pub(crate) fn with_console_capture(mut self, capture: Arc<ConsoleCapture>) -> Self {
        self.console_capture = capture;
        self
    }

    /// Lets the subscriber see the events after those with a higher priority and after the
    /// subscribers of the same priority that came first.
    pub(crate) fn subscribe(
        &self,
        priority: Priority,
        subscriber: Arc<dyn GameEvents>,
    ) -> SubscriptionId {
        let id = SubscriptionId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let subscription = Subscription {
            id,
            priority,
            subscriber,
        };
        self.subscriptions.rcu(|current| {
            let mut next = Vec::clone(current);
            let position = next.partition_point(|other| other.priority <= priority);
            next.insert(position, subscription.clone());
            next
        });
        id
    }

    /// Stops the events for the subscription, `false` if there was none with that id.
    #[cfg(test)]
    pub(crate) fn unsubscribe(&self, id: SubscriptionId) -> bool {
        let mut removed = false;
        self.subscriptions.rcu(|current| {
            let next = current
                .iter()
                .filter(|other| other.id != id)
                .cloned()
                .collect::<Vec<_>>();
            removed = next.len() != current.len();
            next
        });
        removed
    }

    fn each(&self, notify: impl Fn(&dyn GameEvents)) {
        for subscription in self.subscriptions.load().iter() {
            notify(subscription.subscriber.as_ref());
        }
    }

    /// Asks every subscriber, `false` if one of them said no.
    fn every(&self, allow: impl Fn(&dyn GameEvents) -> bool) -> bool {
        let mut allowed = true;
        for subscription in self.subscriptions.load().iter() {
            allowed &= allow(subscription.subscriber.as_ref());
        }
        allowed
    }

    /// Hands an event that follows from a command or a configstring to the subscribers. The
    /// answer says whether one of them vetoed it, which only the events that can be vetoed do, or
    /// changed the command.
    fn announce(&self, derived: &Derived) -> Announcement {
        match derived {
            Derived::VoteCalled {
                client_id,
                vote,
                args,
            } => Announcement::from(
                self.every(|subscriber| subscriber.vote_called(*client_id, vote, args)),
            ),
            Derived::Vote { client_id, yes } => {
                Announcement::from(self.every(|subscriber| subscriber.vote(*client_id, *yes)))
            }
            Derived::TeamSwitchAttempt {
                client_id,
                current,
                target,
            } => {
                Announcement::from(self.every(|subscriber| {
                    subscriber.team_switch_attempt(*client_id, *current, *target)
                }))
            }
            Derived::Userinfo {
                client_id,
                changed,
                all,
            } => match self.userinfo_decision(*client_id, changed) {
                UserinfoDecision::Keep => Announcement::Went,
                UserinfoDecision::Drop => Announcement::Vetoed,
                UserinfoDecision::Update(updates) => {
                    Announcement::Rewritten(userinfo_command(all, &updates))
                }
            },
            Derived::VoteStarted { caller, vote, args } => {
                self.each(|subscriber| subscriber.vote_started(*caller, vote, args));
                Announcement::Went
            }
            Derived::VoteEnded(result) => {
                self.each(|subscriber| subscriber.vote_ended(result));
                Announcement::Went
            }
            Derived::GameCountdown => {
                self.each(|subscriber| subscriber.game_countdown());
                Announcement::Went
            }
            Derived::RoundCountdown { round } => {
                self.each(|subscriber| subscriber.round_countdown(*round));
                Announcement::Went
            }
            Derived::RoundStart { round } => {
                self.each(|subscriber| subscriber.round_start(*round));
                Announcement::Went
            }
            Derived::Map { mapname, factory } => {
                self.each(|subscriber| subscriber.map(mapname, factory));
                Announcement::Went
            }
        }
    }

    /// Asks every subscriber about the change of the userinfo: one that drops it wins, otherwise
    /// the updates of all of them are put together, a later one over an earlier one.
    fn userinfo_decision(&self, client_id: i32, changed: &[(String, String)]) -> UserinfoDecision {
        let mut updates: Option<Vec<(String, String)>> = None;
        let mut dropped = false;
        for subscription in self.subscriptions.load().iter() {
            match subscription.subscriber.userinfo(client_id, changed) {
                UserinfoDecision::Keep => (),
                UserinfoDecision::Drop => dropped = true,
                UserinfoDecision::Update(more) => {
                    let merged = updates.get_or_insert_with(Vec::new);
                    merge_pairs(merged, &more);
                }
            }
        }
        match (dropped, updates) {
            (true, _) => UserinfoDecision::Drop,
            (false, Some(updates)) => UserinfoDecision::Update(updates),
            (false, None) => UserinfoDecision::Keep,
        }
    }

    /// Hands a text through the subscribers. `call` answers `None` for a veto, `Some(None)` for the
    /// text unchanged and `Some(Some(text))` for a new text.
    fn chain<'a>(
        &self,
        original: &'a str,
        call: impl Fn(&dyn GameEvents, &str) -> Option<Option<String>>,
    ) -> Option<Cow<'a, str>> {
        let mut changed: Option<String> = None;
        let mut vetoed = false;
        for subscription in self.subscriptions.load().iter() {
            let text = changed.as_deref().unwrap_or(original);
            match call(subscription.subscriber.as_ref(), text) {
                None => vetoed = true,
                Some(Some(new_text)) => changed = Some(new_text),
                Some(None) => (),
            }
        }
        if vetoed {
            None
        } else {
            Some(changed.map_or(Cow::Borrowed(original), Cow::Owned))
        }
    }
}

/// What the subscribers made of an event that follows from a command or a configstring.
enum Announcement {
    /// The event went on.
    Went,
    /// A subscriber vetoed the event.
    Vetoed,
    /// The event went on with this command instead of the original.
    Rewritten(String),
}

impl From<bool> for Announcement {
    fn from(allowed: bool) -> Self {
        if allowed { Self::Went } else { Self::Vetoed }
    }
}

/// Sets the values of `updates` in `pairs`, a key that is there keeps its place.
fn merge_pairs(pairs: &mut Vec<(String, String)>, updates: &[(String, String)]) {
    for (key, value) in updates {
        match pairs.iter_mut().find(|(name, _)| name == key) {
            Some((_, old)) => old.clone_from(value),
            None => pairs.push((key.clone(), value.clone())),
        }
    }
}

/// The `userinfo` command with everything the new userinfo says, with the updates put in.
fn userinfo_command(all: &[(String, String)], updates: &[(String, String)]) -> String {
    let mut pairs = all.to_vec();
    merge_pairs(&mut pairs, updates);
    let values = pairs
        .iter()
        .flat_map(|(key, value)| [r"\", key.as_str(), r"\", value.as_str()])
        .collect::<String>();
    format!(r#"userinfo "{values}""#)
}

/// The message of a `say` or `say_team` command.
fn chat_of(command: &str) -> Option<(ChatScope, &str)> {
    let (verb, rest) = command.split_once(' ')?;
    let scope = if verb.eq_ignore_ascii_case("say") {
        ChatScope::Everybody
    } else if verb.eq_ignore_ascii_case("say_team") {
        ChatScope::Team
    } else {
        return None;
    };
    let message = rest.trim_start_matches(' ').trim_end();
    let message = message.strip_prefix('"').unwrap_or(message);
    let message = message.strip_suffix('"').unwrap_or(message);
    (!message.is_empty()).then_some((scope, message))
}

/// The `say` or `say_team` command that carries `message`.
fn chat_command(scope: ChatScope, message: &str) -> String {
    let verb = match scope {
        ChatScope::Everybody => "say",
        ChatScope::Team => "say_team",
    };
    format!(r#"{verb} "{message}""#)
}

/// Tells the new text apart from the old one by what it says, not by where it lives.
fn changed_text(answer: Cow<'_, str>, text: &str) -> Option<String> {
    (answer.as_ref() != text).then(|| answer.into_owned())
}

impl GameEvents for EventHub {
    fn rcon(&self, command: &str) {
        self.each(|subscriber| subscriber.rcon(command));
    }

    fn client_command<'a>(&self, client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
        let mut result = self.chain(command, |subscriber, text| {
            subscriber
                .client_command(client_id, text)
                .map(|answer| changed_text(answer, text))
        })?;
        if let Some((scope, message)) = chat_of(&result) {
            let quoted = message.contains('"');
            let message = message.replace('"', "'");
            if !self.every(|subscriber| subscriber.chat(client_id, scope, &message)) {
                return None;
            }
            if quoted {
                result = Cow::Owned(chat_command(scope, &message));
            }
        }
        match self
            .deriver
            .on_client_command(client_id, &result)
            .map(|derived| self.announce(&derived))
        {
            Some(Announcement::Vetoed) => None,
            Some(Announcement::Rewritten(command)) => Some(Cow::Owned(command)),
            Some(Announcement::Went) | None => Some(result),
        }
    }

    fn server_command<'a>(&self, client_id: Option<i32>, command: &'a str) -> Option<Cow<'a, str>> {
        let result = self.chain(command, |subscriber, text| {
            subscriber
                .server_command(client_id, text)
                .map(|answer| changed_text(answer, text))
        })?;
        if let Some(derived) = self.deriver.on_server_command(&result) {
            self.announce(&derived);
        }
        Some(result)
    }

    fn client_loaded(&self, client_id: i32) {
        self.each(|subscriber| subscriber.client_loaded(client_id));
    }

    fn set_configstring<'a>(&self, index: u32, value: &'a str) -> Option<Cow<'a, str>> {
        let result = self.chain(value, |subscriber, text| {
            subscriber
                .set_configstring(index, text)
                .map(|answer| changed_text(answer, text))
        })?;
        if let Some(derived) = self.deriver.on_configstring(index, &result) {
            self.announce(&derived);
        }
        Some(result)
    }

    fn client_disconnect(&self, client_id: i32, reason: &str) {
        self.each(|subscriber| subscriber.client_disconnect(client_id, reason));
    }

    fn console_print<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
        let printed = self.chain(text, |subscriber, current| {
            subscriber
                .console_print(current)
                .map(|answer| changed_text(answer, current))
        })?;
        self.console_capture.record(&printed);
        Some(printed)
    }

    fn new_game(&self, restart: bool) {
        if let Some(derived) = self.deriver.on_new_game(restart) {
            self.announce(&derived);
        }
        self.each(|subscriber| subscriber.new_game(restart));
    }

    fn frame(&self) {
        self.each(|subscriber| subscriber.frame());
    }

    fn client_connect(&self, client_id: i32, is_bot: bool) -> Option<String> {
        self.subscriptions
            .load()
            .iter()
            .fold(None, |refusal, subscription| {
                let answer = subscription.subscriber.client_connect(client_id, is_bot);
                refusal.or(answer)
            })
    }

    fn client_spawn(&self, client_id: i32) {
        self.each(|subscriber| subscriber.client_spawn(client_id));
    }

    fn kamikaze_use(&self, client_id: i32) {
        self.each(|subscriber| subscriber.kamikaze_use(client_id));
    }

    fn weapon_fired(&self, client_id: i32, weapon: i32) {
        self.each(|subscriber| subscriber.weapon_fired(client_id, weapon));
    }

    fn objective(&self, client_id: i32, kind: &str, count: i32) {
        self.each(|subscriber| subscriber.objective(client_id, kind, count));
    }

    fn medal(&self, client_id: i32, medal: &str, total: i32) {
        self.each(|subscriber| subscriber.medal(client_id, medal, total));
    }

    fn flag_status(&self, team: i32, status: i32, carrier_id: Option<i32>) {
        self.each(|subscriber| subscriber.flag_status(team, status, carrier_id));
    }

    fn cvar_changed(&self, name: &str, old_value: &str, new_value: &str) {
        self.each(|subscriber| subscriber.cvar_changed(name, old_value, new_value));
    }

    fn item_pickup(&self, client_id: i32, entity_id: i32, classname: &str) {
        self.each(|subscriber| subscriber.item_pickup(client_id, entity_id, classname));
    }

    fn item_touch(&self, client_id: i32, entity_id: i32, classname: &str) -> bool {
        self.every(|subscriber| subscriber.item_touch(client_id, entity_id, classname))
    }

    fn kamikaze_explode(&self, client_id: i32, is_used_on_demand: bool) {
        self.each(|subscriber| subscriber.kamikaze_explode(client_id, is_used_on_demand));
    }

    fn map_change_attempt(&self, mapname: &str, factory: Option<&str>) -> bool {
        self.every(|subscriber| subscriber.map_change_attempt(mapname, factory))
    }

    fn catalog_ready(&self) {
        self.each(|subscriber| subscriber.catalog_ready());
    }

    #[cfg(feature = "demo-recording")]
    fn demo_finished(&self, recording: &RecordingInfo) {
        self.each(|subscriber| subscriber.demo_finished(recording));
    }

    fn command(&self, caller_id: i32, name: &str, message: &str) {
        self.each(|subscriber| subscriber.command(caller_id, name, message));
    }

    fn damage(
        &self,
        target_client_id: i32,
        attacker_client_id: Option<i32>,
        damage: i32,
        dflags: i32,
        means_of_death: i32,
    ) {
        self.each(|subscriber| {
            subscriber.damage(
                target_client_id,
                attacker_client_id,
                damage,
                dflags,
                means_of_death,
            );
        });
    }

    fn player_death(&self, death: &PlayerDeath) {
        self.each(|subscriber| subscriber.player_death(death));
    }

    fn stats_message(&self, message: &str) {
        let Ok(stats) = serde_json::from_str::<serde_json::Value>(message) else {
            return;
        };
        if let Some(kind) = stats["TYPE"].as_str() {
            self.stats(kind, message);
        }
        if let Some(death) = PlayerDeath::from_message(message) {
            self.player_death(&death);
        }
        match self.matches.read(&stats) {
            Some(MatchEvent::Start(start)) => self.game_start(&start),
            Some(MatchEvent::RoundOver(round)) => self.round_end(&round),
            Some(MatchEvent::End(end)) => self.game_end(&end),
            Some(MatchEvent::TeamSwitch(switch)) => self.team_switch(&switch),
            None => {}
        }
    }

    fn stats(&self, kind: &str, message: &str) {
        self.each(|subscriber| subscriber.stats(kind, message));
    }

    fn game_start(&self, start: &GameStart) {
        self.each(|subscriber| subscriber.game_start(start));
    }

    fn round_end(&self, round: &RoundEnd) {
        self.each(|subscriber| subscriber.round_end(round));
    }

    fn game_end(&self, end: &GameEnd) {
        self.each(|subscriber| subscriber.game_end(end));
    }

    fn team_switch(&self, switch: &TeamSwitch) {
        self.each(|subscriber| subscriber.team_switch(switch));
    }

    fn chat(&self, client_id: i32, scope: ChatScope, message: &str) -> bool {
        self.every(|subscriber| subscriber.chat(client_id, scope, message))
    }

    fn vote_called(&self, client_id: i32, vote: &str, args: &str) -> bool {
        self.every(|subscriber| subscriber.vote_called(client_id, vote, args))
    }

    fn vote(&self, client_id: i32, yes: bool) -> bool {
        self.every(|subscriber| subscriber.vote(client_id, yes))
    }

    fn team_switch_attempt(&self, client_id: i32, current: Team, target: TeamChoice) -> bool {
        self.every(|subscriber| subscriber.team_switch_attempt(client_id, current, target))
    }

    fn userinfo(&self, client_id: i32, changed: &[(String, String)]) -> UserinfoDecision {
        self.userinfo_decision(client_id, changed)
    }

    fn vote_started(&self, caller: Option<i32>, vote: &str, args: &str) {
        self.each(|subscriber| subscriber.vote_started(caller, vote, args));
    }

    fn vote_ended(&self, result: &VoteResult) {
        self.each(|subscriber| subscriber.vote_ended(result));
    }

    fn game_countdown(&self) {
        self.each(|subscriber| subscriber.game_countdown());
    }

    fn round_countdown(&self, round: i32) {
        self.each(|subscriber| subscriber.round_countdown(round));
    }

    fn round_start(&self, round: i32) {
        self.each(|subscriber| subscriber.round_start(round));
    }

    fn map(&self, mapname: &str, factory: &str) {
        self.each(|subscriber| subscriber.map(mapname, factory));
    }
}

#[cfg(test)]
mod event_hub_tests {
    use alloc::borrow::Cow;
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{EventHub, chat_of};
    use crate::domain::console_capture::ConsoleCapture;
    use crate::domain::game_events::memory::{GameEvent, MemoryGameEvents};
    use crate::domain::game_events::{
        ChatScope, GameEvents, Team, TeamChoice, UserinfoDecision, VoteResult,
    };
    use crate::domain::player_death::PlayerDeath;
    use crate::domain::priority::Priority;

    #[derive(Clone, Copy)]
    enum Reply {
        Keep,
        Veto,
        Replace(&'static str),
    }

    type Log = Arc<Mutex<Vec<String>>>;

    struct Probe {
        name: &'static str,
        log: Log,
        reply: Reply,
    }

    impl Probe {
        fn note(&self, what: impl AsRef<str>) {
            self.log
                .lock()
                .push(format!("{}:{}", self.name, what.as_ref()));
        }
    }

    impl GameEvents for Probe {
        fn frame(&self) {
            self.note("frame");
        }

        fn client_command<'a>(&self, _client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
            self.note(command);
            match self.reply {
                Reply::Keep => Some(Cow::Borrowed(command)),
                Reply::Veto => None,
                Reply::Replace(text) => Some(Cow::Owned(text.to_owned())),
            }
        }

        fn client_connect(&self, _client_id: i32, _is_bot: bool) -> Option<String> {
            self.note("connect");
            matches!(self.reply, Reply::Veto).then(|| self.name.to_owned())
        }

        fn item_touch(&self, _client_id: i32, _entity_id: i32, _classname: &str) -> bool {
            self.note("touch");
            !matches!(self.reply, Reply::Veto)
        }

        fn chat(&self, _client_id: i32, scope: ChatScope, message: &str) -> bool {
            self.note(format!("chat {scope:?} {message}"));
            !matches!(self.reply, Reply::Veto)
        }
    }

    fn hub_with(subscribers: &[(&'static str, Priority, Reply)]) -> (EventHub, Log) {
        let hub = EventHub::default();
        let log = Log::default();
        for &(name, priority, reply) in subscribers {
            hub.subscribe(
                priority,
                Arc::new(Probe {
                    name,
                    log: Arc::clone(&log),
                    reply,
                }),
            );
        }
        (hub, log)
    }

    fn seen(log: &Log) -> Vec<String> {
        log.lock().clone()
    }

    #[test]
    fn the_subscribers_see_an_event_by_priority() {
        let (hub, log) = hub_with(&[
            ("low", Priority::Low, Reply::Keep),
            ("highest", Priority::Highest, Reply::Keep),
            ("normal", Priority::Normal, Reply::Keep),
        ]);

        hub.frame();

        assert_eq!(seen(&log), ["highest:frame", "normal:frame", "low:frame"]);
    }

    #[test]
    fn subscribers_of_one_priority_keep_the_order_of_their_subscription() {
        let (hub, log) = hub_with(&[
            ("first", Priority::Normal, Reply::Keep),
            ("second", Priority::Normal, Reply::Keep),
            ("third", Priority::Normal, Reply::Keep),
        ]);

        hub.frame();

        assert_eq!(seen(&log), ["first:frame", "second:frame", "third:frame"]);
    }

    #[test]
    fn a_cancelled_subscription_sees_no_more_events() {
        let hub = EventHub::default();
        let log = Log::default();
        let id = hub.subscribe(
            Priority::Normal,
            Arc::new(Probe {
                name: "gone",
                log: Arc::clone(&log),
                reply: Reply::Keep,
            }),
        );

        assert!(hub.unsubscribe(id));
        assert!(!hub.unsubscribe(id));
        hub.frame();

        assert!(seen(&log).is_empty());
    }

    #[test]
    fn a_hub_without_subscribers_lets_everything_go_on() {
        let hub = EventHub::default();

        assert!(matches!(
            hub.client_command(1, "say hi"),
            Some(Cow::Borrowed("say hi"))
        ));
        assert_eq!(hub.client_connect(1, false), None);
        assert!(hub.item_touch(1, 2, "item"));
        assert!(hub.map_change_attempt("campgrounds", None));
    }

    #[test]
    fn an_unchanged_text_stays_borrowed() {
        let (hub, _log) = hub_with(&[("a", Priority::Normal, Reply::Keep)]);

        assert!(matches!(
            hub.client_command(1, "tell 2 hi"),
            Some(Cow::Borrowed("tell 2 hi"))
        ));
    }

    #[test]
    fn a_new_text_goes_on_to_the_next_subscriber() {
        let (hub, log) = hub_with(&[
            ("first", Priority::High, Reply::Replace("changed")),
            ("second", Priority::Normal, Reply::Keep),
        ]);

        let result = hub.client_command(1, "original");

        assert_eq!(result.as_deref(), Some("changed"));
        assert_eq!(seen(&log), ["first:original", "second:changed"]);
    }

    #[test]
    fn a_veto_sticks_and_the_others_still_see_the_event() {
        let (hub, log) = hub_with(&[
            ("first", Priority::High, Reply::Veto),
            ("second", Priority::Normal, Reply::Replace("late")),
            ("third", Priority::Low, Reply::Keep),
        ]);

        let result = hub.client_command(1, "original");

        assert_eq!(result, None);
        assert_eq!(
            seen(&log),
            ["first:original", "second:original", "third:late"]
        );
    }

    #[test]
    fn the_first_refusal_of_a_connection_wins_and_all_are_asked() {
        let (hub, log) = hub_with(&[
            ("first", Priority::High, Reply::Veto),
            ("second", Priority::Normal, Reply::Veto),
            ("third", Priority::Low, Reply::Keep),
        ]);

        assert_eq!(hub.client_connect(3, false), Some("first".to_owned()));
        assert_eq!(
            seen(&log),
            ["first:connect", "second:connect", "third:connect"]
        );
    }

    #[test]
    fn one_no_keeps_the_item_from_being_touched() {
        let (hub, log) = hub_with(&[
            ("first", Priority::High, Reply::Veto),
            ("second", Priority::Normal, Reply::Keep),
        ]);

        assert!(!hub.item_touch(1, 2, "item"));
        assert_eq!(seen(&log), ["first:touch", "second:touch"]);
    }

    #[test]
    fn a_chat_message_is_told_to_the_subscribers() {
        let (hub, log) = hub_with(&[("a", Priority::Normal, Reply::Keep)]);

        assert!(hub.client_command(1, "say \"hello all\"").is_some());
        assert!(hub.client_command(1, "say_team \"hello team\"").is_some());
        assert!(hub.client_command(1, "tell 2 hi").is_some());

        assert_eq!(
            seen(&log),
            [
                "a:say \"hello all\"",
                "a:chat Everybody hello all",
                "a:say_team \"hello team\"",
                "a:chat Team hello team",
                "a:tell 2 hi",
            ]
        );
    }

    #[test]
    fn quotation_marks_in_a_chat_message_become_apostrophes_for_everybody() {
        let (hub, log) = hub_with(&[("a", Priority::Normal, Reply::Keep)]);

        assert_eq!(
            hub.client_command(1, r#"say "test with "quotation marks"""#),
            Some(Cow::Owned(
                r#"say "test with 'quotation marks'""#.to_owned()
            ))
        );
        assert_eq!(
            hub.client_command(1, "say_team hello team"),
            Some(Cow::Borrowed("say_team hello team"))
        );
        assert_eq!(
            seen(&log),
            [
                r#"a:say "test with "quotation marks"""#,
                "a:chat Everybody test with 'quotation marks'",
                "a:say_team hello team",
                "a:chat Team hello team",
            ]
        );
    }

    #[test]
    fn a_subscriber_can_drop_a_chat_message() {
        let (hub, _log) = hub_with(&[
            ("a", Priority::Normal, Reply::Keep),
            ("b", Priority::Low, Reply::Veto),
        ]);

        assert_eq!(hub.client_command(1, "say \"bad word\""), None);
    }

    #[test]
    fn a_vetoed_command_is_no_chat_message() {
        let (hub, log) = hub_with(&[("a", Priority::Normal, Reply::Veto)]);

        assert_eq!(hub.client_command(1, "say \"hi\""), None);
        assert_eq!(seen(&log), ["a:say \"hi\""]);
    }

    #[rstest]
    #[case("say \"hi there\"", Some((ChatScope::Everybody, "hi there")))]
    #[case("SAY hello", Some((ChatScope::Everybody, "hello")))]
    #[case("say   hello", Some((ChatScope::Everybody, "hello")))]
    #[case("say_team \"x\"\n", Some((ChatScope::Team, "x")))]
    #[case("say", None)]
    #[case("say \"\"", None)]
    #[case("tell 1 x", None)]
    #[case("sayx hi", None)]
    fn the_message_of_a_say_command_is_found(
        #[case] command: &str,
        #[case] expected: Option<(ChatScope, &str)>,
    ) {
        assert_eq!(chat_of(command), expected);
    }

    struct Silent;

    impl GameEvents for Silent {}

    #[test]
    fn a_subscriber_that_implements_nothing_lets_every_event_go_on() {
        let silent = Silent;

        silent.rcon("status");
        silent.client_loaded(1);
        silent.client_disconnect(1, "bye");
        silent.new_game(true);
        silent.frame();
        silent.client_spawn(1);
        silent.kamikaze_use(1);
        silent.weapon_fired(1, 2);
        silent.objective(1, "capture", 1);
        silent.medal(1, "accuracy", 3);
        silent.flag_status(1, 2, None);
        silent.cvar_changed("sv_fps", "40", "125");
        silent.item_pickup(1, 2, "item_armor_body");
        silent.kamikaze_explode(1, false);
        silent.catalog_ready();
        silent.command(1, "kills", "!kills");
        silent.damage(1, Some(2), 10, 0, 3);
        silent.player_death(&death());

        assert_eq!(silent.client_command(1, "kill").as_deref(), Some("kill"));
        assert_eq!(
            silent.server_command(None, "print").as_deref(),
            Some("print")
        );
        assert_eq!(
            silent.set_configstring(3, "value").as_deref(),
            Some("value")
        );
        assert_eq!(silent.console_print("text").as_deref(), Some("text"));
        assert_eq!(silent.client_connect(1, false), None);
        assert!(silent.item_touch(1, 2, "item"));
        assert!(silent.map_change_attempt("campgrounds", Some("ca")));
        assert!(silent.chat(1, ChatScope::Team, "hi"));
    }

    #[test]
    fn the_hub_hands_every_event_to_its_subscribers() {
        let hub = EventHub::default();
        let events = MemoryGameEvents::default();
        hub.subscribe(Priority::Normal, Arc::new(events.clone()));

        hub.rcon("status");
        hub.client_command(1, "kill");
        hub.server_command(Some(2), "print");
        hub.client_loaded(3);
        hub.set_configstring(4, "value");
        hub.client_disconnect(5, "bye");
        hub.console_print("text");
        hub.new_game(true);
        hub.frame();
        hub.client_connect(6, true);
        hub.client_spawn(7);
        hub.kamikaze_use(8);
        hub.weapon_fired(9, 2);
        hub.objective(10, "capture", 1);
        hub.medal(11, "accuracy", 3);
        hub.flag_status(1, 2, Some(12));
        hub.cvar_changed("sv_fps", "40", "125");
        hub.item_pickup(13, 14, "item_armor_body");
        hub.item_touch(15, 16, "item_health");
        hub.kamikaze_explode(17, true);
        hub.map_change_attempt("campgrounds", Some("ca"));
        hub.catalog_ready();
        hub.command(4, "kills", "!kills now");
        hub.damage(18, None, 20, 1, 3);
        hub.player_death(&death());
        let chat_allowed = hub.chat(19, ChatScope::Everybody, "hi");

        assert!(chat_allowed);
        assert_eq!(
            events.events(),
            [
                GameEvent::Rcon("status".to_owned()),
                GameEvent::ClientCommand {
                    client_id: 1,
                    command: "kill".to_owned()
                },
                GameEvent::ServerCommand {
                    client_id: Some(2),
                    command: "print".to_owned()
                },
                GameEvent::ClientLoaded(3),
                GameEvent::SetConfigstring {
                    index: 4,
                    value: "value".to_owned()
                },
                GameEvent::ClientDisconnect {
                    client_id: 5,
                    reason: "bye".to_owned()
                },
                GameEvent::ConsolePrint("text".to_owned()),
                GameEvent::NewGame { restart: true },
                GameEvent::Frame,
                GameEvent::ClientConnect {
                    client_id: 6,
                    is_bot: true
                },
                GameEvent::ClientSpawn(7),
                GameEvent::KamikazeUse(8),
                GameEvent::WeaponFired {
                    client_id: 9,
                    weapon: 2
                },
                GameEvent::Objective {
                    client_id: 10,
                    kind: "capture".to_owned(),
                    count: 1
                },
                GameEvent::Medal {
                    client_id: 11,
                    medal: "accuracy".to_owned(),
                    total: 3
                },
                GameEvent::FlagStatus {
                    team: 1,
                    status: 2,
                    carrier_id: Some(12)
                },
                GameEvent::CvarChanged {
                    name: "sv_fps".to_owned(),
                    old_value: "40".to_owned(),
                    new_value: "125".to_owned()
                },
                GameEvent::ItemPickup {
                    client_id: 13,
                    entity_id: 14,
                    classname: "item_armor_body".to_owned()
                },
                GameEvent::ItemTouch {
                    client_id: 15,
                    entity_id: 16,
                    classname: "item_health".to_owned()
                },
                GameEvent::KamikazeExplode {
                    client_id: 17,
                    is_used_on_demand: true
                },
                GameEvent::MapChangeAttempt {
                    mapname: "campgrounds".to_owned(),
                    factory: Some("ca".to_owned())
                },
                GameEvent::CatalogReady,
                GameEvent::Command {
                    caller_id: 4,
                    name: "kills".to_owned(),
                    message: "!kills now".to_owned()
                },
                GameEvent::Damage {
                    target_client_id: 18,
                    attacker_client_id: None,
                    damage: 20,
                    dflags: 1,
                    means_of_death: 3
                },
                GameEvent::PlayerDeath {
                    victim: "Bob".to_owned(),
                    killer: Some("Alice".to_owned()),
                    cause: "ROCKET".to_owned()
                },
            ]
        );
    }

    #[test]
    fn the_hub_hands_the_derived_events_to_its_subscribers() {
        let hub = EventHub::default();
        let events = MemoryGameEvents::default();
        hub.subscribe(Priority::Normal, Arc::new(events.clone()));

        let vote_allowed = hub.vote_called(1, "map", "campgrounds");
        let voted = hub.vote(2, true);
        let switch_allowed = hub.team_switch_attempt(3, Team::Spectator, TeamChoice::Any);
        let userinfo = hub.userinfo(4, &[("name".to_owned(), "bob".to_owned())]);
        hub.vote_started(Some(5), "kick", "bob");
        hub.vote_ended(&map_vote(true));
        hub.game_countdown();
        hub.round_countdown(2);
        hub.round_start(3);
        hub.map("campgrounds", "ca");

        assert_eq!(
            (vote_allowed, voted, switch_allowed, userinfo),
            (true, true, true, UserinfoDecision::Keep)
        );
        assert_eq!(
            events.events(),
            [
                GameEvent::VoteCalled {
                    client_id: 1,
                    vote: "map".to_owned(),
                    args: "campgrounds".to_owned()
                },
                GameEvent::Vote {
                    client_id: 2,
                    yes: true
                },
                GameEvent::TeamSwitchAttempt {
                    client_id: 3,
                    current: Team::Spectator,
                    target: TeamChoice::Any
                },
                GameEvent::Userinfo {
                    client_id: 4,
                    changed: vec![("name".to_owned(), "bob".to_owned())]
                },
                GameEvent::VoteStarted {
                    caller: Some(5),
                    vote: "kick".to_owned(),
                    args: "bob".to_owned()
                },
                GameEvent::VoteEnded(map_vote(true)),
                GameEvent::GameCountdown,
                GameEvent::RoundCountdown(2),
                GameEvent::RoundStart(3),
                GameEvent::Map {
                    mapname: "campgrounds".to_owned(),
                    factory: "ca".to_owned()
                },
            ]
        );
    }

    struct ChatBlocker;

    impl GameEvents for ChatBlocker {
        fn chat(&self, _client_id: i32, _scope: ChatScope, _message: &str) -> bool {
            false
        }
    }

    #[test]
    fn a_subscriber_that_blocks_chat_drops_a_team_message_but_not_other_commands() {
        let hub = EventHub::default();
        hub.subscribe(Priority::Normal, Arc::new(ChatBlocker));

        assert_eq!(hub.client_command(1, "say_team \"hello\""), None);
        assert_eq!(hub.client_command(1, "kill"), Some(Cow::Borrowed("kill")));
    }

    #[test]
    fn quotes_in_a_team_message_become_apostrophes() {
        let hub = EventHub::default();
        hub.subscribe(Priority::Normal, Arc::new(MemoryGameEvents::default()));

        assert_eq!(
            hub.client_command(1, "say_team \"a \"b\" c\"").as_deref(),
            Some("say_team \"a 'b' c\"")
        );
    }

    pub(super) fn map_vote(passed: bool) -> VoteResult {
        VoteResult {
            vote: "map".to_owned(),
            args: "campgrounds ca".to_owned(),
            yes_votes: 3,
            no_votes: 1,
            passed,
        }
    }

    fn death() -> PlayerDeath {
        PlayerDeath::from_message(
            r#"{"DATA":{"KILLER":{"NAME":"Alice"},"MOD":"ROCKET","VICTIM":{"NAME":"Bob"}},"TYPE":"PLAYER_DEATH"}"#,
        )
        .expect("the message should be a death")
    }

    #[test]
    fn the_server_command_and_the_configstring_and_the_console_text_follow_the_subscribers() {
        let (hub, log) = hub_with(&[("a", Priority::Normal, Reply::Keep)]);
        let swallowing = MemoryGameEvents::default()
            .swallowing_server_commands()
            .swallowing_configstrings()
            .swallowing_console_prints();
        hub.subscribe(Priority::Low, Arc::new(swallowing));

        assert_eq!(hub.server_command(None, "print"), None);
        assert_eq!(hub.set_configstring(1, "value"), None);
        assert_eq!(hub.console_print("text"), None);
        assert!(seen(&log).is_empty());
    }

    #[test]
    fn the_console_text_of_a_caught_command_is_recorded_after_the_subscribers_changed_it() {
        let capture = Arc::new(ConsoleCapture::default());
        let hub = EventHub::default().with_console_capture(Arc::clone(&capture));
        hub.subscribe(
            Priority::Normal,
            Arc::new(MemoryGameEvents::default().replacing_console_prints("changed\n")),
        );

        let (printed, caught) = capture.capture(|| hub.console_print("original\n"));

        assert_eq!(printed.as_deref(), Some("changed\n"));
        assert_eq!(caught, "changed\n");
    }

    #[test]
    fn the_console_text_that_a_subscriber_vetoed_is_not_recorded() {
        let capture = Arc::new(ConsoleCapture::default());
        let hub = EventHub::default().with_console_capture(Arc::clone(&capture));
        hub.subscribe(
            Priority::Normal,
            Arc::new(MemoryGameEvents::default().swallowing_console_prints()),
        );

        let (printed, caught) = capture.capture(|| hub.console_print("text\n"));

        assert_eq!(printed, None);
        assert_eq!(caught, "");
    }

    #[test]
    fn the_console_text_outside_of_a_caught_command_is_not_recorded() {
        let capture = Arc::new(ConsoleCapture::default());
        let hub = EventHub::default().with_console_capture(Arc::clone(&capture));

        hub.console_print("text\n");

        assert_eq!(capture.capture(|| ()).1, "");
    }

    #[test]
    fn the_debug_output_names_the_number_of_subscribers() {
        let (hub, _log) = hub_with(&[("a", Priority::Normal, Reply::Keep)]);

        assert_eq!(format!("{hub:?}"), "EventHub { subscribers: 1, .. }");
    }
}

#[cfg(test)]
mod derived_event_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::EventHub;
    use super::event_hub_tests::map_vote;
    use crate::domain::derived_events::memory::MemoryGameState;
    use crate::domain::derived_events::{
        CS_ROUND_STATUS, CS_SERVERINFO, CS_VOTE_NO, CS_VOTE_STRING, CS_VOTE_YES,
    };
    use crate::domain::game_events::memory::{GameEvent, MemoryGameEvents};
    use crate::domain::game_events::{GameEvents, Team, TeamChoice, UserinfoDecision};
    use crate::domain::priority::Priority;

    fn hub_in(state: &MemoryGameState) -> (EventHub, MemoryGameEvents) {
        let hub = EventHub::with_state(Arc::new(state.clone()));
        let events = MemoryGameEvents::default();
        hub.subscribe(Priority::Normal, Arc::new(events.clone()));
        (hub, events)
    }

    fn derived(events: &MemoryGameEvents) -> Vec<GameEvent> {
        events
            .events()
            .into_iter()
            .filter(|event| {
                !matches!(
                    event,
                    GameEvent::ClientCommand { .. }
                        | GameEvent::ServerCommand { .. }
                        | GameEvent::SetConfigstring { .. }
                        | GameEvent::NewGame { .. }
                )
            })
            .collect()
    }

    struct Rewriting(Vec<(String, String)>);

    impl GameEvents for Rewriting {
        fn userinfo(&self, _client_id: i32, _changed: &[(String, String)]) -> UserinfoDecision {
            UserinfoDecision::Update(self.0.clone())
        }
    }

    #[test]
    fn a_subscriber_can_change_the_values_of_a_userinfo_change() {
        let state = MemoryGameState::default().with_player(2, Team::Blue, r"\name\Anna\rate\100");
        let (hub, _events) = hub_in(&state);
        hub.subscribe(
            Priority::Low,
            Arc::new(Rewriting(vec![
                ("rate".into(), "25000".into()),
                ("color".into(), "5".into()),
            ])),
        );

        assert_eq!(
            hub.client_command(2, r#"userinfo "\name\Anna\rate\200""#)
                .as_deref(),
            Some(r#"userinfo "\name\Anna\rate\25000\color\5""#)
        );
    }

    #[test]
    fn a_dropped_userinfo_change_wins_over_a_changed_one() {
        let state = MemoryGameState::default().with_player(2, Team::Blue, r"\name\Anna");
        let (hub, _events) = hub_in(&state);
        hub.subscribe(
            Priority::Low,
            Arc::new(Rewriting(vec![("rate".into(), "1".into())])),
        );
        hub.subscribe(
            Priority::Lowest,
            Arc::new(MemoryGameEvents::default().vetoing_derived_events()),
        );

        assert_eq!(hub.client_command(2, r#"userinfo "\name\Berta""#), None);
    }

    #[test]
    fn a_vote_goes_from_its_call_to_its_end() {
        let state = MemoryGameState::default();
        let (hub, events) = hub_in(&state);

        assert!(
            hub.client_command(3, "callvote map campgrounds ca")
                .is_some()
        );
        state.set_configstring(CS_VOTE_STRING, "map campgrounds ca");
        state.set_configstring(CS_VOTE_YES, "3");
        state.set_configstring(CS_VOTE_NO, "1");
        assert!(
            hub.set_configstring(CS_VOTE_STRING, "map campgrounds ca")
                .is_some()
        );
        assert!(hub.client_command(4, "vote y").is_some());
        assert!(
            hub.server_command(None, "print \"Vote passed.\n\"")
                .is_some()
        );

        assert_eq!(
            derived(&events),
            [
                GameEvent::VoteCalled {
                    client_id: 3,
                    vote: "map".into(),
                    args: "campgrounds ca".into()
                },
                GameEvent::VoteStarted {
                    caller: Some(3),
                    vote: "map".into(),
                    args: "campgrounds ca".into()
                },
                GameEvent::Vote {
                    client_id: 4,
                    yes: true
                },
                GameEvent::VoteEnded(map_vote(true)),
            ]
        );
    }

    #[test]
    fn a_vetoed_vote_call_stops_the_command() {
        let state = MemoryGameState::default();
        let (hub, events) = hub_in(&state);
        hub.subscribe(
            Priority::Low,
            Arc::new(MemoryGameEvents::default().vetoing_derived_events()),
        );

        assert_eq!(hub.client_command(3, "callvote shuffle"), None);
        assert_eq!(derived(&events).len(), 1);
    }

    #[test]
    fn a_vetoed_vote_a_team_switch_and_a_userinfo_stop_their_commands() {
        let state = MemoryGameState::default()
            .with_player(2, Team::Spectator, r"\name\Anna")
            .with_configstring(CS_VOTE_STRING, "shuffle");
        let (hub, _events) = hub_in(&state);
        hub.subscribe(
            Priority::Low,
            Arc::new(MemoryGameEvents::default().vetoing_derived_events()),
        );

        assert_eq!(hub.client_command(2, "vote n"), None);
        assert_eq!(hub.client_command(2, "team red"), None);
        assert_eq!(hub.client_command(2, r#"userinfo "\name\Berta""#), None);
    }

    #[test]
    fn a_team_switch_and_a_userinfo_change_are_told() {
        let state = MemoryGameState::default().with_player(2, Team::Blue, r"\name\Anna\rate\100");
        let (hub, events) = hub_in(&state);

        assert!(hub.client_command(2, "team spectator").is_some());
        assert!(
            hub.client_command(2, r#"userinfo "\name\Anna\rate\200""#)
                .is_some()
        );

        assert_eq!(
            derived(&events),
            [
                GameEvent::TeamSwitchAttempt {
                    client_id: 2,
                    current: Team::Blue,
                    target: TeamChoice::Team(Team::Spectator)
                },
                GameEvent::Userinfo {
                    client_id: 2,
                    changed: vec![("rate".into(), "200".into())]
                },
            ]
        );
    }

    #[test]
    fn the_changes_of_the_game_state_and_the_round_are_told() {
        let state =
            MemoryGameState::default().with_configstring(CS_SERVERINFO, r"\g_gameState\PRE_GAME");
        let (hub, events) = hub_in(&state);

        hub.set_configstring(CS_SERVERINFO, r"\g_gameState\COUNT_DOWN");
        hub.set_configstring(CS_ROUND_STATUS, r"\round\1\time\10");
        hub.set_configstring(CS_ROUND_STATUS, r"\round\1");

        assert_eq!(
            derived(&events),
            [
                GameEvent::GameCountdown,
                GameEvent::RoundCountdown(1),
                GameEvent::RoundStart(1),
            ]
        );
    }

    #[test]
    fn a_swallowed_configstring_or_command_derives_nothing() {
        let state = MemoryGameState::default();
        let (hub, events) = hub_in(&state);
        hub.subscribe(
            Priority::Low,
            Arc::new(
                MemoryGameEvents::default()
                    .swallowing_configstrings()
                    .swallowing_server_commands(),
            ),
        );

        assert_eq!(hub.set_configstring(CS_ROUND_STATUS, r"\round\1"), None);
        assert_eq!(hub.server_command(None, "print \"Vote failed.\n\""), None);
        assert!(derived(&events).is_empty());
    }

    #[test]
    fn a_new_map_is_told_before_the_new_game_and_a_restart_names_no_map() {
        let state = MemoryGameState::default()
            .with_cvar("mapname", "campgrounds")
            .with_cvar("g_factory", "ca");
        let (hub, events) = hub_in(&state);

        hub.new_game(false);
        hub.new_game(true);

        assert_eq!(
            events.events(),
            [
                GameEvent::Map {
                    mapname: "campgrounds".into(),
                    factory: "ca".into()
                },
                GameEvent::NewGame { restart: false },
                GameEvent::NewGame { restart: true },
            ]
        );
    }

    #[test]
    fn without_a_game_the_hub_derives_nothing_that_needs_one() {
        let hub = EventHub::default();
        let events = MemoryGameEvents::default();
        hub.subscribe(Priority::Normal, Arc::new(events.clone()));

        hub.client_command(1, "callvote shuffle");
        hub.server_command(None, "print \"Vote failed.\n\"");
        hub.new_game(false);

        assert!(derived(&events).is_empty());
    }

    fn stats(kind: &str, data: &str) -> String {
        format!(r#"{{"DATA":{data},"TYPE":"{kind}"}}"#)
    }

    #[test]
    fn a_match_goes_from_its_start_to_its_report() {
        let (hub, events) = hub_in(&MemoryGameState::default());
        let started = stats("MATCH_STARTED", r#"{"MAP":"campgrounds","FACTORY":"ca"}"#);
        let round = stats("ROUND_OVER", r#"{"ROUND":2,"TEAM_WON":"RED"}"#);
        let report = stats(
            "MATCH_REPORT",
            r#"{"ABORTED":false,"MAP":"campgrounds","EXIT_MSG":"done"}"#,
        );

        for message in [&started, &round, &report, &report] {
            hub.stats_message(message);
        }

        let kinds = events
            .events()
            .into_iter()
            .map(|event| match event {
                GameEvent::Stats { kind, .. } => kind,
                GameEvent::GameStart(_) => "game_start".to_owned(),
                GameEvent::RoundEnd(_) => "round_end".to_owned(),
                GameEvent::GameEnd(_) => "game_end".to_owned(),
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            kinds,
            [
                "MATCH_STARTED",
                "game_start",
                "ROUND_OVER",
                "round_end",
                "MATCH_REPORT",
                "game_end",
                "MATCH_REPORT",
            ]
        );
    }

    #[test]
    fn a_death_and_a_team_switch_in_the_stats_are_told() {
        let (hub, events) = hub_in(&MemoryGameState::default());
        let death = stats(
            "PLAYER_DEATH",
            r#"{"KILLER":{"NAME":"Alice"},"MOD":"ROCKET","VICTIM":{"NAME":"Bob"}}"#,
        );
        let switch = stats(
            "PLAYER_SWITCHTEAM",
            r#"{"KILLER":{"NAME":"Anna","OLD_TEAM":"SPECTATOR","TEAM":"RED"}}"#,
        );

        hub.stats_message(&death);
        hub.stats_message(&switch);

        let recorded = events.events();
        assert!(matches!(
            recorded.as_slice(),
            [
                GameEvent::Stats { .. },
                GameEvent::PlayerDeath { .. },
                GameEvent::Stats { .. },
                GameEvent::TeamSwitch(_)
            ]
        ));
    }

    #[test]
    fn a_message_that_is_no_json_is_dropped() {
        let (hub, events) = hub_in(&MemoryGameState::default());

        hub.stats_message("not json");
        hub.stats_message(r#"{"DATA":{}}"#);

        assert!(events.events().is_empty());
    }

    #[test]
    fn a_subscriber_that_implements_nothing_lets_the_derived_events_go_on() {
        struct Silent;
        impl GameEvents for Silent {}
        let silent = Silent;

        assert!(silent.vote_called(1, "map", "ca"));
        assert!(silent.vote(1, true));
        assert!(silent.team_switch_attempt(1, Team::Free, TeamChoice::Any));
        assert_eq!(silent.userinfo(1, &[]), UserinfoDecision::Keep);
        silent.vote_started(None, "map", "ca");
        silent.vote_ended(&map_vote(true));
        silent.game_countdown();
        silent.round_countdown(1);
        silent.round_start(1);
        silent.map("campgrounds", "ca");
    }
}
