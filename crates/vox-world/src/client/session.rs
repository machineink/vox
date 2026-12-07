//! The client's connection session as pure rules: when a lost link is dialled again, how long a
//! connected client waits for the world's Ready, what a goodbye or a closed link does, and when a
//! "moved back" notice is due. No Bevy and no clock: each rule takes `now` (seconds on the
//! caller's clock) and the [`Facts`] it reads, and returns an [`Act`] that `WorldClient::apply`
//! carries out. The link, the status text, the packs and the portal trip stay with `WorldClient`.

/// The first wait before a redial after a lost link, in seconds; each next one in a row is twice
/// as long (1, 2, 4, 8, 16).
pub(super) const REDIAL_FIRST_S: f64 = 1.0;
/// Redials in a row (none of them yet at a Ready) before the client says why and stays.
pub(super) const REDIAL_MOST: u32 = 5;
/// How long a connected client waits for the world's Ready before it joins again (vox-hdn.5). The
/// world sends Ready after the join's chunks; a slow link can take a while, so this is generous.
pub(super) const NO_READY_S: f64 = 30.0;
/// A pause between two checks longer than this restarts the wait for Ready.
const NO_READY_GAP_S: f64 = 5.0;
/// The least time between two "moved back" notices. Each correction is still logged.
const CORRECT_NOTE_EVERY_S: f64 = 5.0;
/// How long after asking to respawn a correction is taken as the respawn, not a refused move.
const RESPAWN_ASK_S: f64 = 3.0;

/// Whether a world's Bye reason means the far end is done with us, so that trying again won't
/// help. The two retryable reasons are the server's: "say hello first" (`vox-server`'s
/// connection.rs, a Hello that came too late) and "the world is closing" (world.rs, a restart).
/// Every other reason is final: "you joined again from another place", a version mismatch, a full
/// world, too many witnesses, a sign-in refusal, and the refusals of joining or watching.
pub fn bye_is_final(why: &str) -> bool {
    !(why == "say hello first" || why == "the world is closing")
}

/// The connection's timers and counts. Its fields are private: the rules below are the only
/// writers, and `WorldClient` reads them through the accessors.
pub(super) struct Session {
    /// the new link's Hello (or Watch) is sent: until then only `allowed_before_hello` goes out
    /// on it (`WorldClient::may_send`). A held crossing keeps `ready` while the link connects, so
    /// this is what holds back the frame's Poses and Views. Set by `greet`, after the send.
    greeted: bool,
    /// when the next redial is due (on the caller's clock), after a retryable Bye or a link that
    /// closed; `None` when none is pending
    redial_at: Option<f64>,
    /// redials in a row since the last Ready (see [`REDIAL_MOST`])
    redials: u32,
    /// when the link said Connected and no Ready has come since; `None` while the link is down or
    /// once the world said Ready (see [`NO_READY_S`])
    connected_at: Option<f64>,
    /// when `no_ready_check` last ran: a long gap (a hidden browser tab, a stall) restarts the wait,
    /// since the Ready may be sitting unread in the link's queue
    no_ready_seen: f64,
    /// when the last "moved back" notice was due (`correction_note`)
    corrected_note_at: f64,
    /// when this client last asked to respawn (`respawn`), for `correction_note`
    respawn_asked_at: f64,
}

/// What the session reads from its caller: the client's own state, as flags.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Facts {
    /// a link is open
    pub link_up: bool,
    /// a portal trip is under way
    pub travelling: bool,
    /// the trip is a crossing whose scene holds while its link connects
    pub crossing_scene: bool,
    /// a pack load is running
    pub pack_loading: bool,
    /// the world said Ready
    pub ready: bool,
    /// the way back through a portal is kept
    pub has_back: bool,
    /// the status says the trip was refused ("Can't reach the world: ...")
    pub cant_reach: bool,
}

/// What the caller does after a rule. `drop_link` is carried out with `link_dropped`, which also
/// clears `greeted`: a link that is gone has not said Hello.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Act {
    pub drop_link: bool,
    pub clear_ready: bool,
    /// the packs' load and what waits for it (`pack_reset`); it reads the trip, so it runs before
    /// `go_back`
    pub reset_packs: bool,
    pub clear_deferred: bool,
    /// the kept way back becomes the trip (`travel`)
    pub go_back: bool,
    pub notice: Option<&'static str>,
    /// the new status text; `Some("")` clears it
    pub status: Option<String>,
}

/// What `respawn` asks of the caller.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Respawn {
    /// the link (or a trip) can carry the ask: send `ToServer::Respawn`
    Ask,
    /// no link and no trip: the caller rejoins the same world (`receive` connects on its pass)
    Rejoin(Act),
}

/// Whether `receive` should dial now (`redial`), and whether it should connect at all.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Dial {
    /// a scheduled redial is due: the caller logs it and clears the status
    pub due: bool,
    /// connect: when a redial is due, or when nothing says why the link is down
    pub connect: bool,
}

impl Session {
    pub(super) fn new() -> Self {
        Self {
            greeted: false,
            redial_at: None,
            redials: 0,
            connected_at: None,
            no_ready_seen: 0.0,
            corrected_note_at: f64::NEG_INFINITY,
            respawn_asked_at: f64::NEG_INFINITY,
        }
    }

    pub(super) fn redials(&self) -> u32 {
        self.redials
    }

    /// Whether the link's Hello (or Watch) has gone out, so that anything may be sent on it.
    pub(super) fn greeted(&self) -> bool {
        self.greeted
    }

    /// The Hello (or Watch) has just gone out on the link.
    pub(super) fn greet(&mut self) {
        self.greeted = true;
    }

    #[cfg(test)]
    pub(super) fn redial_at(&self) -> Option<f64> {
        self.redial_at
    }

    #[cfg(test)]
    pub(super) fn connected_at(&self) -> Option<f64> {
        self.connected_at
    }

    #[cfg(test)]
    pub(super) fn set_respawn_asked_at(&mut self, at: f64) {
        self.respawn_asked_at = at;
    }

    /// A connect supersedes a redial that was waiting, and starts a fresh wait for Ready (none yet).
    pub(super) fn dialling(&mut self) {
        self.greeted = false;
        self.connected_at = None;
        self.redial_at = None;
    }

    /// A new trip or a travel check starts the link afresh. The redial count keeps going.
    pub(super) fn restart(&mut self) {
        self.greeted = false;
        self.connected_at = None;
    }

    /// The link is gone (dropped, closed, or refused): it has not said Hello, and there is no wait
    /// for Ready any more.
    pub(super) fn link_dropped(&mut self) {
        self.greeted = false;
        self.connected_at = None;
    }

    /// The link said Connected: the wait for the world's Ready starts at `now`.
    pub(super) fn connected(&mut self, now: f64) {
        self.connected_at = Some(now);
    }

    /// Schedules the next redial: [`REDIAL_FIRST_S`] doubled for each redial already tried in a
    /// row. After [`REDIAL_MOST`] of them nothing is scheduled and the status says why. Returns the
    /// status text.
    fn schedule_redial(&mut self, why: &str, now: f64) -> String {
        if self.redials >= REDIAL_MOST {
            self.redial_at = None;
            return format!("Lost the world: {why}");
        }
        let wait = REDIAL_FIRST_S * f64::from(1u32 << self.redials);
        self.redial_at = Some(now + wait);
        self.redials += 1;
        "Reconnecting".into()
    }

    /// The world said Ready: the link works, so the next lost link starts its redials afresh.
    pub(super) fn came_up(&mut self) {
        self.redials = 0;
        self.connected_at = None;
    }

    /// The far end's Bye (`ToClient::Bye`). A trip keeps its own rule: its status says it was
    /// refused, and `travel_check` turns it back. Otherwise the link is gone: a final reason is
    /// shown and the client stays, and a retryable one schedules a redial.
    pub(super) fn on_bye(&mut self, why: &str, now: f64, f: Facts) -> Act {
        if f.travelling {
            return Act {
                clear_ready: true,
                status: Some(format!("Can't reach the world: {why}")),
                ..Act::default()
            };
        }
        self.connected_at = None;
        // what that socket said and the load it started are of no use to the next one
        let status = if bye_is_final(why) {
            self.redial_at = None;
            why.to_string()
        } else {
            self.schedule_redial(why, now)
        };
        Act {
            drop_link: true,
            clear_ready: true,
            reset_packs: true,
            status: Some(status),
            ..Act::default()
        }
    }

    /// The link ended after the far end's goodbye. The Bye before it has normally dropped the link
    /// already, so this acts only on a link still up.
    pub(super) fn link_closed(&mut self, now: f64, f: Facts) -> Act {
        if !f.link_up {
            return Act::default();
        }
        self.connected_at = None;
        let mut a = Act {
            drop_link: true,
            clear_ready: !f.crossing_scene,
            ..Act::default()
        };
        if f.travelling {
            // as a drop during a crossing: `travel_check` turns back on "Reconnecting"
            if !f.cant_reach {
                a.status = Some("Reconnecting".into());
            }
        } else {
            a.reset_packs = true;
            a.status = Some(self.schedule_redial("the connection closed", now));
        }
        a
    }

    /// A connected link that has had no Ready for [`NO_READY_S`] (and no pack load running, which
    /// has its own time) is dropped and joined again, through the same redial cap as a lost link.
    /// Its input is off until Ready, so it would otherwise stay frozen. A trip is `travel_check`'s:
    /// it turns the trip back.
    pub(super) fn no_ready_check(&mut self, now: f64, f: Facts) -> Act {
        let gap = now - self.no_ready_seen;
        self.no_ready_seen = now;
        let Some(mut t) = self.connected_at else {
            return Act::default();
        };
        if gap > NO_READY_GAP_S {
            t = now;
            self.connected_at = Some(now);
        }
        if !f.link_up || f.ready || now - t <= NO_READY_S || f.pack_loading || f.travelling {
            return Act::default();
        }
        self.connected_at = None;
        let mut a = Act {
            drop_link: true,
            reset_packs: true,
            ..Act::default()
        };
        // welcomed after a portal but never ready: go back the way a refused world does, so
        // `travel_check` turns the trip round instead of losing the way back
        if f.has_back {
            a.go_back = true;
            a.status = Some("Can't reach the world: no answer".into());
            return a;
        }
        a.status = Some(self.schedule_redial("no answer", now));
        if self.redial_at.is_some() {
            a.notice = Some("The world did not answer: joining again");
        }
        a
    }

    /// A respawn ask. With no link and no trip it can't be sent: the redial is cleared and the
    /// caller rejoins the same world instead.
    pub(super) fn respawn(&mut self, now: f64, can_send: bool) -> Respawn {
        if can_send {
            self.respawn_asked_at = now;
            return Respawn::Ask;
        }
        self.redial_at = None;
        self.redials = 0;
        Respawn::Rejoin(Act {
            status: Some(String::new()),
            ..Act::default()
        })
    }

    /// Whether a "moved back" notice is due for a correction at `now`: at most one every
    /// [`CORRECT_NOTE_EVERY_S`], and not when the client has just died or asked to respawn (the
    /// health and the ask say why). Records the notice when it is due.
    pub(super) fn correction_note(&mut self, now: f64, dead: bool) -> bool {
        let asked = now - self.respawn_asked_at < RESPAWN_ASK_S;
        if !dead && !asked && now - self.corrected_note_at >= CORRECT_NOTE_EVERY_S {
            self.corrected_note_at = now;
            return true;
        }
        false
    }

    /// Whether `receive` dials now. `status_empty` is the status as it stands; when nothing says
    /// why the link is down, connecting is also right.
    pub(super) fn dial_due(&self, now: f64, status_empty: bool) -> Dial {
        let due = self.redial_at.is_some_and(|t| now >= t);
        Dial {
            due,
            connect: due || status_empty,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client with its link up, as `connect` and `Connected` leave it.
    fn up() -> Facts {
        Facts {
            link_up: true,
            ..Facts::default()
        }
    }

    /// Runs the Ready check once a second from `from` to `to` (inclusive), as the frame loop does.
    /// Returns what the last check said.
    fn tick(s: &mut Session, from: u32, to: u32, f: Facts) -> Act {
        let mut a = Act::default();
        for t in from..=to {
            a = s.no_ready_check(f64::from(t), f);
        }
        a
    }

    #[test]
    fn a_retryable_bye_drops_the_link_and_schedules_a_redial() {
        let mut s = Session::new();
        let a = s.on_bye("say hello first", 10.0, up());
        assert_eq!(
            a,
            Act {
                drop_link: true,
                clear_ready: true,
                reset_packs: true,
                status: Some("Reconnecting".into()),
                ..Act::default()
            }
        );
        assert_eq!((s.redial_at(), s.redials()), (Some(11.0), 1));
    }

    #[test]
    fn redials_double_to_16_s_and_the_sixth_in_a_row_says_why_and_stays() {
        let mut s = Session::new();
        for n in 0..REDIAL_MOST {
            let now = 100.0 + f64::from(n) * 100.0;
            s.on_bye("the world is closing", now, up());
            assert_eq!(
                s.redial_at(),
                Some(now + REDIAL_FIRST_S * f64::from(1u32 << n)),
                "redial {n}"
            );
            assert_eq!(s.redials(), n + 1);
        }
        let a = s.on_bye("the world is closing", 900.0, up());
        assert_eq!(s.redial_at(), None, "no redial after the last");
        assert_eq!(
            a.status.as_deref(),
            Some("Lost the world: the world is closing")
        );
        assert!(a.drop_link);
    }

    #[test]
    fn a_final_bye_says_why_and_does_not_redial() {
        let mut s = Session::new();
        let a = s.on_bye("you joined again from another place", 5.0, up());
        assert!(a.drop_link && a.reset_packs && a.clear_ready);
        assert_eq!((s.redial_at(), s.redials()), (None, 0));
        assert_eq!(
            a.status.as_deref(),
            Some("you joined again from another place")
        );
    }

    #[test]
    fn a_bye_during_a_trip_is_the_trips_to_turn_back() {
        let mut s = Session::new();
        let f = Facts {
            travelling: true,
            ..up()
        };
        let a = s.on_bye("say hello first", 5.0, f);
        assert_eq!(
            a,
            Act {
                clear_ready: true,
                status: Some("Can't reach the world: say hello first".into()),
                ..Act::default()
            }
        );
        assert_eq!(s.redial_at(), None);
    }

    #[test]
    fn a_ready_world_starts_the_redials_afresh() {
        let mut s = Session::new();
        for _ in 0..3 {
            s.on_bye("say hello first", 0.0, up());
        }
        assert_eq!(s.redials(), 3);
        s.connected(0.0);
        s.came_up();
        assert_eq!((s.redials(), s.connected_at()), (0, None));
        s.on_bye("say hello first", 50.0, up());
        assert_eq!(s.redial_at(), Some(51.0), "back to the first wait");
    }

    #[test]
    fn no_ready_at_29_s_does_nothing_and_at_31_s_joins_again() {
        let mut s = Session::new();
        s.connected(0.0);
        assert_eq!(tick(&mut s, 0, 29, up()), Act::default());
        assert!(s.connected_at().is_some());
        let a = s.no_ready_check(31.0, up());
        assert_eq!(
            a,
            Act {
                drop_link: true,
                reset_packs: true,
                status: Some("Reconnecting".into()),
                notice: Some("The world did not answer: joining again"),
                ..Act::default()
            }
        );
        assert_eq!(
            (s.redial_at(), s.redials(), s.connected_at()),
            (Some(32.0), 1, None)
        );
    }

    #[test]
    fn a_pack_load_a_trip_or_a_ready_world_is_not_timed_out() {
        let mut s = Session::new();
        s.connected(0.0);
        let loading = Facts {
            pack_loading: true,
            ..up()
        };
        assert_eq!(tick(&mut s, 0, 40, loading), Act::default());
        assert!(
            s.connected_at().is_some() && s.redial_at().is_none(),
            "a load has its own time"
        );
        let trip = Facts {
            travelling: true,
            ..up()
        };
        assert_eq!(tick(&mut s, 41, 80, trip), Act::default());
        assert!(
            s.connected_at().is_some() && s.redial_at().is_none(),
            "a trip is travel_check's"
        );
        let ready = Facts {
            ready: true,
            ..up()
        };
        assert_eq!(tick(&mut s, 81, 120, ready), Act::default());
        assert!(s.redial_at().is_none(), "Ready before 30 s clears the wait");
    }

    #[test]
    fn a_pause_longer_than_5_s_restarts_the_wait() {
        let mut s = Session::new();
        s.connected(0.0);
        s.no_ready_check(0.0, up());
        // a hidden tab: no pass for 40 s; the Ready may be waiting unread, so the wait starts again
        assert_eq!(s.no_ready_check(40.0, up()), Act::default());
        assert_eq!(s.connected_at(), Some(40.0));
        assert_eq!(
            tick(&mut s, 41, 70, up()),
            Act::default(),
            "30 s from the restart is not over"
        );
        assert!(s.no_ready_check(71.0, up()).drop_link);
    }

    #[test]
    fn a_welcomed_trip_that_never_says_ready_goes_back() {
        let mut s = Session::new();
        s.connected(0.0);
        let f = Facts {
            has_back: true,
            ..up()
        };
        let a = tick(&mut s, 0, 31, f);
        assert_eq!(
            a,
            Act {
                drop_link: true,
                reset_packs: true,
                go_back: true,
                status: Some("Can't reach the world: no answer".into()),
                ..Act::default()
            }
        );
        assert_eq!(s.redial_at(), None);
    }

    #[test]
    fn a_closed_link_redials_and_a_closed_link_that_is_down_changes_nothing() {
        let mut s = Session::new();
        assert_eq!(s.link_closed(10.0, Facts::default()), Act::default());
        assert_eq!(s.redial_at(), None);
        let a = s.link_closed(10.0, up());
        assert_eq!(
            a,
            Act {
                drop_link: true,
                clear_ready: true,
                reset_packs: true,
                status: Some("Reconnecting".into()),
                ..Act::default()
            }
        );
        assert_eq!((s.redial_at(), s.redials()), (Some(11.0), 1));
    }

    #[test]
    fn a_closed_link_during_a_crossing_keeps_the_scene_and_the_refusal() {
        let mut s = Session::new();
        let crossing = Facts {
            travelling: true,
            crossing_scene: true,
            ..up()
        };
        let a = s.link_closed(10.0, crossing);
        assert_eq!(
            a,
            Act {
                drop_link: true,
                status: Some("Reconnecting".into()),
                ..Act::default()
            }
        );
        let refused = Facts {
            cant_reach: true,
            ..crossing
        };
        let a = s.link_closed(10.0, refused);
        assert_eq!(
            a,
            Act {
                drop_link: true,
                ..Act::default()
            },
            "a refusal keeps its own status"
        );
        assert_eq!(s.redial_at(), None, "a trip never schedules a redial here");
    }

    #[test]
    fn a_due_redial_connects_and_otherwise_only_when_nothing_says_why() {
        let mut s = Session::new();
        s.on_bye("say hello first", 10.0, up());
        assert_eq!(
            s.dial_due(10.5, false),
            Dial {
                due: false,
                connect: false
            }
        );
        assert_eq!(
            s.dial_due(10.5, true),
            Dial {
                due: false,
                connect: true
            }
        );
        assert_eq!(
            s.dial_due(11.0, false),
            Dial {
                due: true,
                connect: true
            }
        );
    }

    #[test]
    fn a_correction_is_noted_at_most_every_5_s_and_not_when_dead_or_asked() {
        let mut s = Session::new();
        assert!(s.correction_note(100.0, false));
        assert!(!s.correction_note(102.0, false));
        assert!(!s.correction_note(104.9, false));
        assert!(s.correction_note(105.0, false));
        assert!(!s.correction_note(200.0, true), "a death says why");

        let mut asked = Session::new();
        assert_eq!(asked.respawn(200.0, true), Respawn::Ask);
        assert!(
            !asked.correction_note(201.0, false),
            "the respawn you asked for"
        );
        assert!(
            asked.correction_note(210.0, false),
            "later, a correction is a refused move again"
        );
    }

    #[test]
    fn a_respawn_with_no_link_or_trip_rejoins_and_clears_the_redial() {
        let mut s = Session::new();
        s.on_bye("say hello first", 10.0, up());
        assert_eq!(
            s.respawn(12.0, false),
            Respawn::Rejoin(Act {
                status: Some(String::new()),
                ..Act::default()
            })
        );
        assert_eq!((s.redial_at(), s.redials()), (None, 0));
    }

    #[test]
    fn a_fresh_session_is_not_greeted() {
        assert!(!Session::new().greeted());
    }

    #[test]
    fn greeting_is_cleared_by_a_dial_a_restart_or_a_dropped_link() {
        for clear in [
            Session::dialling as fn(&mut Session),
            Session::restart,
            Session::link_dropped,
        ] {
            let mut s = Session::new();
            s.greet();
            assert!(s.greeted());
            clear(&mut s);
            assert!(!s.greeted(), "each of the three clears it");
        }
    }
}
