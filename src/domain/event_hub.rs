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

use super::game_events::{ChatScope, GameEvents};
use super::player_death::PlayerDeath;
use super::priority::Priority;
#[cfg(feature = "demo-recording")]
use crate::demo_capture::catalog::RecordingInfo;

/// Names a subscription so that it can be cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SubscriptionId(u64);

#[derive(Clone)]
struct Subscription {
    id: SubscriptionId,
    priority: Priority,
    subscriber: Arc<dyn GameEvents>,
}

/// Hands the events to the subscribers in the order of their priority.
#[derive(Default)]
pub(crate) struct EventHub {
    subscriptions: ArcSwap<Vec<Subscription>>,
    next_id: AtomicU64,
}

impl fmt::Debug for EventHub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventHub")
            .field("subscribers", &self.subscriptions.load().len())
            .finish_non_exhaustive()
    }
}

impl EventHub {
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

/// Tells the new text apart from the old one by what it says, not by where it lives.
fn changed_text(answer: Cow<'_, str>, text: &str) -> Option<String> {
    (answer.as_ref() != text).then(|| answer.into_owned())
}

impl GameEvents for EventHub {
    fn rcon(&self, command: &str) {
        self.each(|subscriber| subscriber.rcon(command));
    }

    fn client_command<'a>(&self, client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
        let result = self.chain(command, |subscriber, text| {
            subscriber
                .client_command(client_id, text)
                .map(|answer| changed_text(answer, text))
        })?;
        if let Some((scope, message)) = chat_of(&result)
            && !self.every(|subscriber| subscriber.chat(client_id, scope, message))
        {
            return None;
        }
        Some(result)
    }

    fn server_command<'a>(&self, client_id: Option<i32>, command: &'a str) -> Option<Cow<'a, str>> {
        self.chain(command, |subscriber, text| {
            subscriber
                .server_command(client_id, text)
                .map(|answer| changed_text(answer, text))
        })
    }

    fn client_loaded(&self, client_id: i32) {
        self.each(|subscriber| subscriber.client_loaded(client_id));
    }

    fn set_configstring<'a>(&self, index: u32, value: &'a str) -> Option<Cow<'a, str>> {
        self.chain(value, |subscriber, text| {
            subscriber
                .set_configstring(index, text)
                .map(|answer| changed_text(answer, text))
        })
    }

    fn client_disconnect(&self, client_id: i32, reason: &str) {
        self.each(|subscriber| subscriber.client_disconnect(client_id, reason));
    }

    fn console_print<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
        self.chain(text, |subscriber, current| {
            subscriber
                .console_print(current)
                .map(|answer| changed_text(answer, current))
        })
    }

    fn new_game(&self, restart: bool) {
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

    fn stats_feed(&self) {
        self.each(|subscriber| subscriber.stats_feed());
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

    fn chat(&self, client_id: i32, scope: ChatScope, message: &str) -> bool {
        self.every(|subscriber| subscriber.chat(client_id, scope, message))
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
    use crate::domain::game_events::memory::{GameEvent, MemoryGameEvents};
    use crate::domain::game_events::{ChatScope, GameEvents};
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
        silent.stats_feed();
        silent.flag_status(1, 2, None);
        silent.cvar_changed("sv_fps", "40", "125");
        silent.item_pickup(1, 2, "item_armor_body");
        silent.kamikaze_explode(1, false);
        silent.catalog_ready();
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
        hub.stats_feed();
        hub.flag_status(1, 2, Some(12));
        hub.cvar_changed("sv_fps", "40", "125");
        hub.item_pickup(13, 14, "item_armor_body");
        hub.item_touch(15, 16, "item_health");
        hub.kamikaze_explode(17, true);
        hub.map_change_attempt("campgrounds", Some("ca"));
        hub.catalog_ready();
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
                GameEvent::StatsFeed,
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
    fn the_debug_output_names_the_number_of_subscribers() {
        let (hub, _log) = hub_with(&[("a", Priority::Normal, Reply::Keep)]);

        assert_eq!(format!("{hub:?}"), "EventHub { subscribers: 1, .. }");
    }
}
