//! A world's resume tokens (docs/design/crossings-and-shards.md section 5): each signed-in player
//! is sent one right after joining and every [`RESUME_EVERY`], and a player whose connection
//! dropped can come back at the place the newest one names.
//!
//! The world remembers only the newest nonce it gave each account ([`ResumeBook`]), so a token that
//! is not the newest (an old one a player kept to go back to an earlier place) is not admitted. After
//! a restart the book is empty and any live token of the account is admitted: it holds that
//! account's own place, so it does no harm. The token's own checks (mac, world, account, life) are
//! `connection::resume_of`; this is the nonce and the places it is not offered or taken.

use super::*;
use std::collections::BTreeMap;
use vox_core::resume::{self, ResumeBody};

/// How often every player is sent a fresh token, so the newest is never far behind their feet.
pub(crate) const RESUME_EVERY: Duration = Duration::from_secs(30);

/// The most accounts remembered; past it the one given a token longest ago is forgotten.
const MAX_REMEMBERED: usize = 4096;

/// The newest resume nonce given to each account.
#[derive(Default)]
pub(crate) struct ResumeBook {
    /// account to (its newest nonce, None when its tokens were revoked; the number it was given at)
    newest: HashMap<u64, (Option<u64>, u64)>,
    /// the numbers in `newest`, oldest first, to account
    order: BTreeMap<u64, u64>,
    given: u64,
}

impl ResumeBook {
    /// `nonce` is now the newest of `account`.
    pub(crate) fn issue(&mut self, account: u64, nonce: u64) {
        self.set(account, Some(nonce));
    }

    fn set(&mut self, account: u64, nonce: Option<u64>) {
        self.given += 1;
        if let Some((_, was)) = self.newest.insert(account, (nonce, self.given)) {
            self.order.remove(&was);
        }
        self.order.insert(self.given, account);
        while self.newest.len() > MAX_REMEMBERED {
            let Some((_, oldest)) = self.order.pop_first() else { break };
            self.newest.remove(&oldest);
        }
    }

    /// Is `nonce` the newest of `account`, or has the world given it none (a restart)?
    pub(crate) fn admits(&self, account: u64, nonce: u64) -> bool {
        self.newest.get(&account).is_none_or(|(newest, _)| *newest == Some(nonce))
    }

    /// Makes every token `account` holds stale, until it is given a new one. (Forgetting the nonce
    /// would admit any of them.)
    pub(crate) fn revoke(&mut self, account: u64) {
        self.set(account, None);
    }

    /// Forget `account`'s newest nonce: its token was used.
    pub(crate) fn take(&mut self, account: u64) {
        if let Some((_, was)) = self.newest.remove(&account) {
            self.order.remove(&was);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.newest.len()
    }
}

impl WorldState {
    /// The resume a join may use: not for a witness, another protocol, a world joined only by ticket
    /// or a Limbo, for the joining account, and with the newest nonce (or none given since a
    /// restart). Anything else is dropped: the player joins at the normal start.
    pub(super) fn accept_resume(&self, protocol: u32, account: Option<u64>, witness: bool, resume: Option<ResumeBody>) -> Option<ResumeBody> {
        let body = resume?;
        if witness || protocol != PROTOCOL || self.cfg.tickets_only || is_limbo(&self.applied) || account != Some(body.account) {
            return None;
        }
        self.resumes.admits(body.account, body.nonce).then_some(body)
    }

    /// Send the player on `conn` a fresh resume token, and remember its nonce as the account's
    /// newest. Nothing for a witness, a guest, a player not yet placed, a dead player (the
    /// account's newest nonce stays as it was; the death itself made its tokens stale,
    /// `health_died`), a world with no secret, a Limbo, or a world joined only by ticket.
    pub(super) fn issue_resume(&mut self, conn: u64) {
        let Some(secret) = self.cfg.world_secret.as_deref() else { return };
        if self.cfg.tickets_only || is_limbo(&self.applied) {
            return;
        }
        let Some(p) = self.players.get(&conn) else { return };
        let (Some(account), Some(at), false) = (p.account, p.at, p.witness) else { return };
        if p.dead {
            return;
        }
        let mut bytes = [0u8; 8];
        if getrandom::fill(&mut bytes).is_err() {
            return;
        }
        let nonce = u64::from_le_bytes(bytes);
        let body = ResumeBody {
            world: self.cfg.name.clone(),
            account,
            name: p.name.clone(),
            at,
            motion: Motion { velocity: p.velocity, yaw: 0.0 },
            issued: crate::connection::unix_now(),
            nonce,
        };
        let token = resume::sign(&body, secret);
        let tx = p.tx.clone();
        self.resumes.issue(account, nonce);
        let _ = Self::send_to(&tx, &ToClient::Resume { token });
    }

    /// Every [`RESUME_EVERY`]: a fresh token for each player.
    pub(super) fn resume_step(&mut self) {
        let conns: Vec<u64> = self.players.keys().copied().collect();
        for conn in conns {
            self.issue_resume(conn);
        }
    }
}
