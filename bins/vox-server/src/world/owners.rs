//! Account triggers' owners rechecked with the directory: who runs, who is paused (moved verbatim from world.rs, G2 B5).

use super::*;

/// How often the owners of Account triggers are rechecked with the directory (scripting.md,
/// Authority). Once a minute is often enough to stop a revoked editor's triggers soon after.
pub(super) const OWNER_CHECK_EVERY: Duration = Duration::from_secs(60);
/// How long an owner may go with no answer at all before the log says so. Their triggers wait
/// until an answer comes either way; this is only the log's line for the wait.
pub(super) const OWNER_PAUSE_AFTER: Duration = Duration::from_secs(10 * 60);

/// What the directory has said about the owners of Account triggers (scripting.md, Authority;
/// B11b). An owner is in view while one of their triggers is enabled: each check sends the
/// batch of those owners, and an owner who drops out of the batches is forgotten, so one who
/// comes back starts unknown. An Account trigger runs only for an owner whose latest answer is
/// yes and no older than `OWNER_PAUSE_AFTER`; a world with no directory (local play) runs them all.
#[derive(Debug)]
pub(crate) struct OwnerChecks {
    /// whether there is a directory to ask; without one every owner runs
    pub(super) directory: bool,
    /// when the next batch is due; None until the first
    pub(super) next_at: Option<Instant>,
    /// the owners in view, by account
    pub(super) owners: std::collections::BTreeMap<u64, OwnerState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// no answer yet
    Unknown,
    /// an editor, as of this answer
    Yes(Instant),
    /// not an editor
    No,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct OwnerState {
    /// when the owner came into view: the start of the window with no answer, until a yes
    pub(super) since: Instant,
    pub(super) answer: Answer,
    /// whether the log has already said this owner is paused
    pub(super) paused: bool,
}

impl OwnerState {
    /// When the directory last spoke for this owner: its yes, or when the owner came into view with
    /// no yes since. None after a no, which is an answer and not a silence.
    pub(super) fn heard(&self) -> Option<Instant> {
        match self.answer {
            Answer::Unknown => Some(self.since),
            Answer::Yes(at) => Some(at),
            Answer::No => None,
        }
    }
}

/// Whether an owner has had no answer for `OWNER_PAUSE_AFTER` at `now`: no yes for that long, so
/// a yes that has gone stale pauses the owner's triggers as much as a first wait does.
pub(super) fn waiting_out(o: &OwnerState, now: Instant) -> bool {
    o.heard().is_some_and(|at| now.duration_since(at) >= OWNER_PAUSE_AFTER)
}

impl OwnerChecks {
    pub(super) fn new(directory: bool) -> OwnerChecks {
        OwnerChecks { directory, next_at: None, owners: std::collections::BTreeMap::new() }
    }

    /// The owners to ask now, when a batch is due at `now`: the distinct `owners` given (those of
    /// the enabled Account triggers). None when nothing is due, when there is no directory, or when
    /// no owner is in view.
    pub(super) fn due(&mut self, now: Instant, owners: impl IntoIterator<Item = u64>) -> Option<Vec<u64>> {
        if !self.directory || self.next_at.is_some_and(|at| now < at) {
            return None;
        }
        self.next_at = Some(now + OWNER_CHECK_EVERY);
        let set: std::collections::BTreeSet<u64> = owners.into_iter().collect();
        self.owners.retain(|account, _| set.contains(account));
        for account in &set {
            self.owners.entry(*account).or_insert(OwnerState { since: now, answer: Answer::Unknown, paused: false });
        }
        (!set.is_empty()).then(|| set.into_iter().collect())
    }

    /// Whether an Account trigger of `owner` may run at `now`: always with no directory, otherwise
    /// only with a yes as the latest answer that is not yet `OWNER_PAUSE_AFTER` old.
    pub(super) fn runs(&self, owner: u64, now: Instant) -> bool {
        !self.directory || self.owners.get(&owner).is_some_and(|o| matches!(o.answer, Answer::Yes(_)) && !waiting_out(o, now))
    }

    /// Whether `owner` has had no answer for `OWNER_PAUSE_AFTER` at `now`. Tests read it; the log
    /// takes its line from `newly_paused`.
    #[cfg(test)]
    pub(super) fn paused(&self, owner: u64, now: Instant) -> bool {
        self.owners.get(&owner).is_some_and(|o| waiting_out(o, now))
    }

    /// Records the directory's answer on `owner` (`editor`), if it is in view; true when it was.
    pub(super) fn answer(&mut self, owner: u64, editor: bool, now: Instant) -> bool {
        let Some(o) = self.owners.get_mut(&owner) else { return false };
        o.answer = if editor { Answer::Yes(now) } else { Answer::No };
        // a fresh answer ends a pause, so the next silence is logged again
        o.paused = false;
        true
    }

    /// The owners who have just gone `OWNER_PAUSE_AFTER` with no answer, each once.
    pub(super) fn newly_paused(&mut self, now: Instant) -> Vec<u64> {
        let mut out = Vec::new();
        for (account, o) in self.owners.iter_mut() {
            if !o.paused && waiting_out(o, now) {
                o.paused = true;
                out.push(*account);
            }
        }
        out
    }
}
