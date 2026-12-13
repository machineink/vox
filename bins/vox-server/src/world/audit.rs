//! The audit lines a witness's and an editor's actions leave (moved verbatim from world.rs, G2 B3).

use super::*;

/// One line of the audit log (witness.md section 6): `witness <name> (account <n|guest>): <what>`.
/// It goes to stderr beside the join and leave lines; under test it is also kept for the tests.
pub(super) fn audit(name: &str, account: Option<u64>, what: &str) {
    let who = account.map_or_else(|| "guest".to_string(), |a| a.to_string());
    let line = format!("witness {name} (account {who}): {what}");
    tracing::info!("{line}");
    keep_audit(line);
}

#[cfg(test)]
thread_local! {
    /// The audit lines written on this thread (each test runs on its own), taken by `audit_lines`.
    pub(super) static AUDIT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps an audit line for the tests; nothing is kept outside them.
#[cfg(test)]
pub(super) fn keep_audit(line: String) {
    AUDIT.with(|a| a.borrow_mut().push(line));
}

#[cfg(not(test))]
pub(super) fn keep_audit(_line: String) {}

/// The audit lines written on this thread since the last call, emptied.
#[cfg(test)]
pub(super) fn audit_lines() -> Vec<String> {
    AUDIT.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

/// A place in blocks, as the audit lines write it.
pub(super) fn at_text(at: [f32; 3]) -> String {
    format!("[{:.2}, {:.2}, {:.2}] blocks", at[0], at[1], at[2])
}

/// Text from the wire as an audit line takes it: control characters are stripped (a newline would
/// start a forged line), and it stops at 64 characters with `...` so one line stays one line.
pub(super) fn audit_text(s: &str) -> String {
    const CAP: usize = 64;
    let clean: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
    let mut out: String = clean.iter().take(CAP).collect();
    if clean.len() > CAP {
        out.push_str("...");
    }
    out
}

/// Writes the count of paced lines held back, if there are any, and clears it. Called before the
/// next paced line and before a witness's leave line, so a count is never lost.
pub(super) fn audit_flush(p: &mut Player) {
    let (last, more) = p.audit.unwrap_or((f64::NEG_INFINITY, 0));
    if more > 0 {
        audit(&p.name, p.account, &format!("({more} more)"));
        p.audit = Some((last, 0));
    }
}

/// A witness's teleport or crossing line, at most one a second (witness.md section 6): a line that
/// comes within a second of the last one is counted, and the count is written before the next line.
pub(super) fn audit_paced(p: &mut Player, now: f64, what: &str) {
    let (last, more) = p.audit.unwrap_or((f64::NEG_INFINITY, 0));
    if now - last < 1.0 {
        p.audit = Some((last, more + 1));
        return;
    }
    audit_flush(p);
    audit(&p.name, p.account, what);
    p.audit = Some((now, 0));
}

/// Seconds until something `dist` blocks away is reached, closing on it at `closing` blocks a
/// second; None while not closing on it at all.
pub(super) fn seconds_to(dist: f32, closing: f32) -> Option<f32> {
    (closing > 0.0).then(|| dist.max(0.0) / closing)
}

/// The closing speed a player on foot makes on a doorway or an edge: their speed towards it, and at
/// least a walk once they are moving towards it at all; 0 while standing still. `scale` is the
/// world's block size: `closing` is in its blocks a second.
pub(super) fn on_foot(closing: f32, scale: vox_core::Scale) -> f32 {
    if closing > scale.blocks(STILL_BELOW_M) { closing.max(scale.blocks(WALK_SPEED_M)) } else { 0.0 }
}
