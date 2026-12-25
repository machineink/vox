//! Telling each signed-in player their quests (`ToClient::Quests`): for every quest in their book,
//! the step it is on, what the step asks, its progress and a marker for the HUD. The client has no
//! quest files, so the server sends display strings and a position it worked out here: a doorway,
//! an agent of the def a step names, the world's objective, or a fixed place. A marker this world
//! cannot place is none: a doorway that is not here, and a place, agent or objective for a step
//! done in another world (only the doorway leading there is shown).
//!
//! The book changes at any time (an event, a dialogue, the directory's answer), so each player's
//! list is built again every few ticks and sent only when it differs from what they were last told
//! (kept per player id, like `Companions`). That covers the first list after the book loads, a
//! change, and a crossing, where the player joins the next world with nothing told. Guests and
//! witnesses have no book and are sent nothing.

use std::collections::BTreeMap;

use vox_core::entity::{Component, Dest, EntityId, Portal};
use vox_core::quest::{Goal, MAX_COORD, MAX_COUNT, Marker, QuestBook, QuestSet, Step};
use vox_core::wire::{MAX_QUESTS, QuestView, ToClient};

use super::dist2;
use crate::WorldState;
use crate::quests::quest_set;

/// The book is looked at once in this many agent sends (a tick each): a marker that follows an
/// agent should not make a message ten times a second.
const EVERY: u32 = 5;

/// What each player was last told of their quests, by player id. Not kept across a restart or a
/// crossing: a player who joins again is told afresh.
#[derive(Default)]
pub(crate) struct QuestSent {
    told: BTreeMap<u32, Vec<QuestView>>,
    calls: u32,
}

impl QuestSent {
    /// The player left: what they were told is forgotten.
    pub(crate) fn forget(&mut self, player: u32) {
        self.told.remove(&player);
    }
}

/// Whether the doorway is the one a step's marker names: its own name, `dungeon:<name>` for its
/// dungeon, or its destination's url.
fn portal_is(p: &Portal, name: &str) -> bool {
    p.name == name
        || match &p.to {
            Dest::Dungeon { name: d, .. } => name.strip_prefix("dungeon:") == Some(d.as_str()),
            Dest::Url { url, .. } => url == name,
            _ => false,
        }
}

/// Where a step's marker points in this world, in blocks, or none. `agents` are the live agents'
/// def ids and feet; the nearest to `from` of the def wins. An objective named by the step's goal
/// is that one (none if the world has no such objective), and a goal that names none takes the
/// first the world has. Positions past `quest::MAX_COORD` (or not finite) are none: the client
/// refuses a whole list holding one (`wire::sane_quests`).
pub(crate) fn marker_at<'a>(
    marker: &Marker,
    goal: &Goal,
    entities: &BTreeMap<EntityId, (u64, Component)>,
    agents: impl Iterator<Item = (&'a str, [f32; 3])>,
    from: [f32; 3],
) -> Option<[f32; 3]> {
    let at = match marker {
        Marker::At(a) => Some(*a),
        Marker::Portal(name) => entities.values().find_map(|(_, c)| match c {
            Component::Portal(p) if portal_is(p, name) => Some(p.at),
            _ => None,
        }),
        Marker::Agent(def) => agents
            .filter(|(d, _)| d == def)
            .map(|(_, at)| at)
            .min_by(|a, b| dist2(from, *a).total_cmp(&dist2(from, *b))),
        Marker::Objective => {
            let want = match goal {
                Goal::Objective { name } => name.as_deref(),
                _ => None,
            };
            let objectives = || {
                entities.values().filter_map(|(_, c)| match c {
                    Component::Objective(o) => Some(o),
                    _ => None,
                })
            };
            // a named goal is finished only at that objective: another one would point the wrong way
            match want {
                Some(n) => objectives().find(|o| o.name == n),
                None => objectives().next(),
            }
            .map(|o| o.at)
        }
    };
    // the comparison is false for NaN and the infinities too
    at.filter(|a| a.iter().all(|c| f64::from(*c).abs() <= MAX_COORD))
}

/// The world a step is done in, if the quest file says: a reach step's own world, otherwise the
/// world of the nearest reach step before it (the sample's boss and hand-in steps follow the ones
/// that take the player into the Crypt and back out). None when no step before it names one.
fn step_world(steps: &[Step], index: usize) -> Option<&str> {
    steps
        .get(..=index)?
        .iter()
        .rev()
        .find_map(|s| match &s.goal {
            Goal::Reach { world, .. } => Some(world.as_str()),
            _ => None,
        })
}

/// The views of a book, quests under way first and then the finished ones, at most [`MAX_QUESTS`].
/// `mark` places a step's marker. `here` is this world's name: a place, an agent or an objective is
/// only pointed at in the world the step is done in ([`step_world`], a prefix as `reach` matches),
/// since the same coordinates mean nothing in another one; a doorway is pointed at anywhere, for
/// it is the way there. A quest the quest file no longer has is left out.
pub(crate) fn quest_views(
    book: &QuestBook,
    set: &QuestSet,
    here: &str,
    mark: &dyn Fn(&Marker, &Goal) -> Option<[f32; 3]>,
) -> Vec<QuestView> {
    let mut views: Vec<QuestView> = book
        .quests
        .iter()
        .filter(|(_, s)| !s.done)
        .chain(book.quests.iter().filter(|(_, s)| s.done))
        .filter_map(|(id, state)| {
            let def = set.get(id)?;
            let step = def.steps.get(usize::from(state.step))?;
            let (have, need) = match &step.goal {
                Goal::Kill { n, .. } | Goal::Collect { n, .. } => (state.count, *n),
                Goal::Deliver { item, n, .. } => {
                    (state.held.get(item).copied().unwrap_or(0).min(*n), *n)
                }
                _ => (0, 0),
            };
            let count = |c: u32| u16::try_from(c.min(MAX_COUNT)).unwrap_or(u16::MAX);
            let need = count(need);
            Some(QuestView {
                id: def.id.clone(),
                title: def.title.clone(),
                step_id: step.id.clone(),
                step: state.step,
                steps: u8::try_from(def.steps.len()).ok()?,
                text: step.text.clone(),
                // a finished quest shows its last count as met
                have: if state.done {
                    need
                } else {
                    count(have).min(need)
                },
                need,
                done: state.done,
                marker: step
                    .marker
                    .as_ref()
                    .filter(|_| !state.done)
                    .filter(|m| {
                        matches!(m, Marker::Portal(_))
                            || step_world(&def.steps, usize::from(state.step))
                                .is_none_or(|w| here.starts_with(w))
                    })
                    .and_then(|m| mark(m, &step.goal)),
            })
        })
        .collect();
    views.truncate(MAX_QUESTS);
    views
}

impl WorldState {
    /// Each agent send: every few ticks, each signed-in player is told their quests if they changed.
    pub(crate) fn send_quests_all(&mut self) {
        self.agents.quest_sent.calls = self.agents.quest_sent.calls.wrapping_add(1);
        if !self.agents.quest_sent.calls.is_multiple_of(EVERY) {
            return;
        }
        let conns: Vec<u64> = self.players.keys().copied().collect();
        for c in conns {
            self.send_quests(c);
        }
    }

    /// Tells `conn` their quests (`ToClient::Quests`) unless that is what they were last told. A
    /// book that has not loaded is not told; an empty list is sent only after a non-empty one.
    pub(crate) fn send_quests(&mut self, conn: u64) {
        let Some(p) = self.players.get(&conn) else {
            return;
        };
        let Some(account) = p.account.filter(|_| !p.witness) else {
            return;
        };
        // a full queue keeps the old list and is looked at again later: sending would only log a loss
        if p.tx.capacity() == 0 {
            return;
        }
        let Some(book) = self.agents.quests.book(account) else {
            return;
        };
        let told = self.agents.quest_sent.told.get(&p.id);
        if book.quests.is_empty() && told.is_none() {
            return;
        }
        let from = p.at.unwrap_or([0.0; 3]);
        let entities = &self.entities.map;
        let live = &self.agents.agents;
        let mark = |m: &Marker, g: &Goal| {
            marker_at(
                m,
                g,
                entities,
                live.views()
                    .filter_map(|v| live.talk_info(v.id).map(|(def, _, at)| (def, at))),
                from,
            )
        };
        let views = quest_views(book, quest_set(), &self.cfg.name, &mark);
        if told.is_some_and(|t| *t == views) || (told.is_none() && views.is_empty()) {
            return;
        }
        let id = p.id;
        // kept only once it is queued
        if Self::send_to(&p.tx, &ToClient::Quests(views.clone())) {
            self.agents.quest_sent.told.insert(id, views);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quests::{Answer, QuestCall, Row};
    use crate::{Config, Message, PROTOCOL, mpsc};
    use serde_json::json;
    use vox_core::entity::{Axis, Objective};
    use vox_core::quest::QuestState;
    use vox_core::wire;

    const ACCOUNT: u64 = 9;
    const DOOR: [f32; 3] = [40.0, 4.0, -12.0];
    /// a world the sample chain's steps are all done in or on the way to, as far as `reach` goes
    const HERE: &str = "generated-ab12";

    fn book(step: u8) -> QuestBook {
        let mut b = QuestBook::default();
        b.quests.insert(
            "crypt_heart".into(),
            QuestState {
                step,
                ..Default::default()
            },
        );
        b
    }

    fn doorway(to: Dest, name: &str) -> (u64, Component) {
        (
            1,
            Component::Portal(Portal {
                name: name.into(),
                at: DOOR,
                axis: Axis::X,
                size: [4.0, 6.0],
                yaw: 0.0,
                level: String::new(),
                to,
                key: None,
            }),
        )
    }

    fn none(_: &Marker, _: &Goal) -> Option<[f32; 3]> {
        None
    }

    #[test]
    fn quest_view_the_sample_chain_gives_step_text_and_progress() {
        let set = quest_set();
        let steps: Vec<&str> = set
            .get("crypt_heart")
            .unwrap()
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        for (i, id) in steps.iter().enumerate() {
            let v = &quest_views(&book(i as u8), set, HERE, &none)[0];
            assert_eq!(
                (v.id.as_str(), v.title.as_str(), v.step_id.as_str()),
                ("crypt_heart", "The Crypt's Heart", *id)
            );
            assert_eq!(
                (v.step, usize::from(v.steps), v.done),
                (i as u8, steps.len(), false)
            );
            assert_eq!(v.text, set.get("crypt_heart").unwrap().steps[i].text);
        }
        // a kill step counts, a delivery shows what is held, any other step shows no count
        let v = &quest_views(&book(1), set, HERE, &none)[0];
        assert_eq!((v.have, v.need), (0, 1));
        let mut b = book(3);
        let v = &quest_views(&b, set, HERE, &none)[0];
        assert_eq!((v.have, v.need), (0, 1));
        b.quests
            .get_mut("crypt_heart")
            .unwrap()
            .held
            .insert("crypt_heart".into(), 1);
        let v = &quest_views(&b, set, HERE, &none)[0];
        assert_eq!((v.have, v.need), (1, 1));
        let v = &quest_views(&book(0), set, HERE, &none)[0];
        assert_eq!((v.have, v.need), (0, 0));
        // every view passes the receivers' check
        assert!(wire::sane_quests(&quest_views(&b, set, HERE, &none)));
    }

    #[test]
    fn quest_view_a_finished_quest_comes_after_the_ones_under_way_and_has_no_marker() {
        let set = quest_set();
        let mut b = book(3);
        let s = b.quests.get_mut("crypt_heart").unwrap();
        s.done = true;
        s.paid = true;
        let v = quest_views(&b, set, HERE, &|_, _| Some([1.0; 3]));
        assert!(v[0].done && v[0].marker.is_none() && v[0].have == v[0].need);
        assert!(quest_views(&QuestBook::default(), set, HERE, &none).is_empty());
    }

    #[test]
    fn quest_view_the_marker_sits_on_the_doorway_when_one_exists() {
        let set = quest_set();
        let mut entities = BTreeMap::new();
        let mark = |entities: &BTreeMap<EntityId, (u64, Component)>| {
            quest_views(&book(0), set, HERE, &|m, g| {
                marker_at(m, g, entities, std::iter::empty(), [0.0; 3])
            })[0]
                .marker
        };
        assert_eq!(mark(&entities), None, "no doorway here");
        entities.insert(
            EntityId(7),
            doorway(Dest::Here { arrive: [0.0; 3] }, "other"),
        );
        assert_eq!(mark(&entities), None, "a doorway that is not the one");
        entities.insert(
            EntityId(8),
            doorway(
                Dest::Dungeon {
                    name: "generated".into(),
                    arrive: [0.0; 3],
                },
                "gate",
            ),
        );
        assert_eq!(mark(&entities), Some(DOOR));
        // the step's own marker is a doorway by name too
        let by_name: BTreeMap<_, _> = [(
            EntityId(1),
            doorway(
                Dest::World {
                    world: "yard".into(),
                },
                "exit",
            ),
        )]
        .into();
        assert_eq!(
            marker_at(
                &Marker::Portal("exit".into()),
                &Goal::Talk { to: "x".into() },
                &by_name,
                std::iter::empty(),
                [0.0; 3]
            ),
            Some(DOOR)
        );
    }

    #[test]
    fn quest_view_markers_for_agents_objectives_and_places() {
        let goal = Goal::Talk {
            to: "warden".into(),
        };
        let agents = [
            ("warden", [50.0, 0.0, 0.0]),
            ("smith", [1.0, 0.0, 0.0]),
            ("warden", [10.0, 0.0, 0.0]),
        ];
        let empty = BTreeMap::new();
        // a place past the bound the client checks is none, so one far entity cannot spoil a list
        let far = [("warden", [2e6, 0.0, 0.0])];
        assert_eq!(marker_at(&Marker::Agent("warden".into()), &goal, &empty, far.iter().copied(), [0.0; 3]), None);
        // the nearest agent of the def
        assert_eq!(
            marker_at(
                &Marker::Agent("warden".into()),
                &goal,
                &empty,
                agents.iter().copied(),
                [0.0; 3]
            ),
            Some([10.0, 0.0, 0.0])
        );
        assert_eq!(
            marker_at(
                &Marker::Agent("ghost".into()),
                &goal,
                &empty,
                agents.iter().copied(),
                [0.0; 3]
            ),
            None
        );
        assert_eq!(
            marker_at(
                &Marker::At([1.0, 2.0, 3.0]),
                &goal,
                &empty,
                std::iter::empty(),
                [0.0; 3]
            ),
            Some([1.0, 2.0, 3.0])
        );
        assert_eq!(
            marker_at(
                &Marker::At([f32::NAN, 0.0, 0.0]),
                &goal,
                &empty,
                std::iter::empty(),
                [0.0; 3]
            ),
            None
        );
        let mut entities = BTreeMap::new();
        for (i, (name, x)) in [("altar", 5.0), ("throne", 9.0)].into_iter().enumerate() {
            entities.insert(
                EntityId(i as u32),
                (
                    1,
                    Component::Objective(Objective {
                        name: name.into(),
                        at: [x, 0.0, 0.0],
                        radius: 3.0,
                    }),
                ),
            );
        }
        assert_eq!(
            marker_at(
                &Marker::Objective,
                &goal,
                &entities,
                std::iter::empty(),
                [0.0; 3]
            ),
            Some([5.0, 0.0, 0.0])
        );
        let named = Goal::Objective {
            name: Some("throne".into()),
        };
        assert_eq!(
            marker_at(
                &Marker::Objective,
                &named,
                &entities,
                std::iter::empty(),
                [0.0; 3]
            ),
            Some([9.0, 0.0, 0.0])
        );
        assert_eq!(
            marker_at(
                &Marker::Objective,
                &goal,
                &empty,
                std::iter::empty(),
                [0.0; 3]
            ),
            None
        );
    }

    /// Every `ToClient::Quests` waiting in the player's queue.
    fn told(rx: &mut mpsc::Receiver<Message>) -> Vec<Vec<QuestView>> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Message::Binary(b) = m
                && let Ok(ToClient::Quests(v)) = wire::decode(&b)
            {
                out.push(v);
            }
        }
        out
    }

    fn open(
        name: &str,
        account: Option<u64>,
        witness: bool,
    ) -> (
        WorldState,
        mpsc::Receiver<QuestCall>,
        mpsc::Receiver<Message>,
    ) {
        let dir = std::env::temp_dir().join(format!("vox-quest-send-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join(format!("{name}.db"));
        let _ = std::fs::remove_file(&db);
        let mut s = WorldState::open(Config::new(
            db.to_str().unwrap(),
            vec!["grass".into(), "stone".into()],
        ))
        .unwrap();
        let (tx, calls) = mpsc::channel(crate::quests::QUESTS_QUEUED);
        s.agents.quests.attach(tx);
        let (ptx, rx) = mpsc::channel(16_384);
        s.join_as(
            1,
            ptx,
            PROTOCOL,
            "P1".into(),
            vec![],
            account,
            Some([0.5, 3.0, 0.5]),
            None,
            witness,
        );
        (s, calls, rx)
    }

    #[test]
    fn quest_view_is_sent_once_the_book_loads_and_again_only_when_it_changes() {
        let (mut s, mut calls, mut rx) = open("sent", Some(ACCOUNT), false);
        s.entities.map.insert(
            EntityId(8),
            doorway(
                Dest::Dungeon {
                    name: "generated".into(),
                    arrive: [0.0; 3],
                },
                "gate",
            ),
        );
        // the book has not loaded: nothing is told, not even an empty list
        s.send_quests(1);
        assert!(told(&mut rx).is_empty());
        let Ok(QuestCall::Load { account }) = calls.try_recv() else {
            panic!("no load")
        };
        let row = |step: u8| Row {
            quest: "crypt_heart".into(),
            state: json!({"step": step, "count": 0, "held": {}, "done": false, "paid": false}),
            version: 1,
        };
        s.quest_answer(Answer::Loaded {
            account,
            rows: Some(vec![row(0)]),
        });
        s.send_quests(1);
        let got = told(&mut rx);
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0][0].step_id.as_str(), got[0][0].marker),
            ("enter", Some(DOOR))
        );
        // the same book is not told again
        s.send_quests(1);
        assert!(told(&mut rx).is_empty());
        // a step done is
        assert!(s.agents.quests.event_for(
            ACCOUNT,
            "crypt_heart",
            vox_core::quest::QuestEvent::Reached {
                world: "generated-x".into(),
                at: [0.0; 3]
            }
        ));
        s.send_quests(1);
        let got = told(&mut rx);
        assert_eq!(
            (got.len(), got[0][0].step_id.as_str(), got[0][0].step),
            (1, "boss", 1)
        );
        // a player who left is forgotten, so one who comes back is told afresh
        let id = s.players[&1].id;
        s.agents.forget_player(id);
        s.send_quests(1);
        assert_eq!(told(&mut rx).len(), 1);
    }

    #[test]
    fn quest_view_a_named_objective_is_the_one_named_or_none() {
        let mut entities = BTreeMap::new();
        entities.insert(
            EntityId(1),
            (
                1,
                Component::Objective(Objective {
                    name: "altar".into(),
                    at: [5.0, 0.0, 0.0],
                    radius: 3.0,
                }),
            ),
        );
        let at = |name: Option<&str>| {
            let goal = Goal::Objective {
                name: name.map(str::to_string),
            };
            marker_at(
                &Marker::Objective,
                &goal,
                &entities,
                std::iter::empty(),
                [0.0; 3],
            )
        };
        assert_eq!(at(Some("altar")), Some([5.0, 0.0, 0.0]));
        assert_eq!(at(None), Some([5.0, 0.0, 0.0]));
        assert_eq!(
            at(Some("throne")),
            None,
            "the altar cannot finish a step that names the throne"
        );
    }

    #[test]
    fn quest_view_a_place_is_marked_only_in_the_world_the_step_is_done_in() {
        let set = quest_set();
        let some = |_: &Marker, _: &Goal| Some([1.0; 3]);
        let marker = |step: u8, here: &str| quest_views(&book(step), set, here, &some)[0].marker;
        // enter (a doorway), boss (the objective, after the reach into the Crypt)
        assert!(
            marker(0, "atlas-home-39-154").is_some(),
            "a doorway is the way there, from anywhere"
        );
        assert!(marker(1, "generated-ab12").is_some());
        assert_eq!(
            marker(1, "atlas-home-39-154"),
            None,
            "the Crypt's objective is not the yard's"
        );
        // exit (a doorway), return (the warden, after the reach back out)
        assert!(marker(2, "generated-ab12").is_some());
        assert!(marker(3, "atlas-home-39-154").is_some());
        assert_eq!(
            marker(3, "generated-ab12"),
            None,
            "the warden is not in the Crypt"
        );
        // a step with no reach before it is not tied to a world
        let steps = &set.get("crypt_heart").unwrap().steps;
        assert_eq!(step_world(steps, 0), Some("generated"));
        assert_eq!(step_world(steps, 1), Some("generated"));
        assert_eq!(step_world(steps, 3), Some("atlas-home"));
        assert_eq!(step_world(&steps[1..2], 0), None);
    }

    #[test]
    fn quest_view_witnesses_are_sent_nothing_even_with_a_book() {
        let (mut s, mut calls, mut rx) = open("witness", Some(ACCOUNT), false);
        let Ok(QuestCall::Load { account }) = calls.try_recv() else {
            panic!("no load")
        };
        let state = json!({"step": 0, "count": 0, "held": {}, "done": false, "paid": false});
        let row = Row {
            quest: "crypt_heart".into(),
            state,
            version: 1,
        };
        s.quest_answer(Answer::Loaded {
            account,
            rows: Some(vec![row]),
        });
        assert!(
            s.agents.quests.book(ACCOUNT).is_some(),
            "the book is loaded"
        );
        s.players.get_mut(&1).unwrap().witness = true;
        s.send_quests(1);
        assert!(told(&mut rx).is_empty());
        // the filter is what holds it back
        s.players.get_mut(&1).unwrap().witness = false;
        s.send_quests(1);
        assert_eq!(told(&mut rx).len(), 1);
    }

    #[test]
    fn quest_view_a_full_queue_keeps_the_old_list_and_is_tried_again() {
        let (mut s, mut calls, _rx) = open("full", Some(ACCOUNT), false);
        let Ok(QuestCall::Load { account }) = calls.try_recv() else {
            panic!("no load")
        };
        let state = json!({"step": 0, "count": 0, "held": {}, "done": false, "paid": false});
        let row = Row {
            quest: "crypt_heart".into(),
            state,
            version: 1,
        };
        s.quest_answer(Answer::Loaded {
            account,
            rows: Some(vec![row]),
        });
        // a queue with no room
        let (tx, mut small) = mpsc::channel(1);
        tx.try_send(Message::Binary(vec![0].into())).unwrap();
        s.players.get_mut(&1).unwrap().tx = tx;
        s.send_quests(1);
        assert!(
            s.agents.quest_sent.told.is_empty(),
            "nothing is recorded as sent"
        );
        assert!(small.try_recv().is_ok());
        s.send_quests(1);
        assert_eq!(told(&mut small).len(), 1, "sent once there is room");
    }

    #[test]
    fn quest_view_guests_and_witnesses_who_joined_so_are_sent_nothing() {
        for (account, witness) in [(None, false), (Some(ACCOUNT), true)] {
            let (mut s, _calls, mut rx) = open(
                if witness { "witness-join" } else { "guest" },
                account,
                witness,
            );
            s.send_quests_all();
            for _ in 0..EVERY {
                s.send_quests_all();
            }
            assert!(told(&mut rx).is_empty());
        }
    }
}
