//! `vox.verdict(kind, text, amount)`: how a law's Luau hook answers (`vox_core::rules::Law::hook`,
//! step 5b of docs/design/world-generators.md). A hook is an ordinary world trigger named by the
//! law; when the law decides a verb, the world calls it with `ev.kind == "verb"`, `ev.player` the
//! actor and `ev.arg` the text `"<verb>|<zone>"`, and the last `vox.verdict` of the call says what
//! follows. A hook that says nothing leaves the law's own effect. The call runs under the
//! trigger's usual budgets and a short deadline, so a hook that loops is stopped like any script.
//!
//! `kind` is `"allow"`, `"deny"`, `"warn"`, `"flag"`, `"fine"` or `"eject"`; `text` is the reason
//! (deny, warn), the flag's name (flag) or the currency (fine); `amount` is the fine's, at most
//! [`MAX_FINE`].

use super::*;

/// The most a hook may fine in one verdict.
pub(crate) const MAX_FINE: u32 = 1_000_000;
/// The longest verdict text, in bytes.
const MAX_TEXT: usize = 64;

/// What a hook said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HookVerdict {
    pub(crate) kind: String,
    pub(crate) text: String,
    pub(crate) amount: u32,
}

const KINDS: [&str; 6] = ["allow", "deny", "warn", "flag", "fine", "eject"];

/// `vox.verdict`, made in the call's scope; the last call's verdict is kept in `call.verdict`.
pub(super) fn function<'s, 'e: 's>(
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<mlua::Function> {
    scope.create_function(
        move |_: &Lua, (kind, text, amount): (Value, Value, Value)| {
            let what = "vox.verdict";
            let kind = name_arg(&kind, what)?;
            if !KINDS.contains(&kind.as_str()) {
                return Err(refused(what, "allow, deny, warn, flag, fine or eject"));
            }
            let text = match text {
                Value::Nil => String::new(),
                v => name_arg(&v, what)?,
            };
            if text.len() > MAX_TEXT {
                return Err(refused(what, "text over 64 bytes"));
            }
            let amount = match amount {
                Value::Nil => 0,
                v => {
                    let n = real(&v, what)?;
                    if !(0.0..=f64::from(MAX_FINE)).contains(&n) {
                        return Err(refused(what, "an amount from 0 to 1000000"));
                    }
                    n as u32
                }
            };
            *call.verdict.borrow_mut() = Some(HookVerdict { kind, text, amount });
            Ok(())
        },
    )
}

/// `vox.rules.ask(verb, player)`: what the world's laws say of `verb` (`"harm"`, `"cast"`,
/// `"summon"`, `"trade"`, `"build"`, `"break"`, `"take"`, `"enter"`, `"fly"`, `"speak"`) for that
/// player where they stand: the effect (`"allow"`, `"refuse"`, `"warn"`, `"fine"`, `"flag"`,
/// `"eject"`) and a reason, so a script that makes a spell or a shop can obey the world's laws.
/// Nothing is recorded or applied: a script that goes on anyway does what it does.
pub(super) fn rules_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let ask = scope.create_function(move |_: &Lua, (verb, player): (Value, Value)| {
        let what = "vox.rules.ask";
        let verb = name_arg(&verb, what)?;
        let player = id_arg(&player, what)?;
        Ok(call
            .host
            .ask_law(&verb, player)
            .unwrap_or_else(|| ("allow".into(), String::new())))
    })?;
    t.raw_set("ask", ask)?;
    // what a player owes in a currency, from fines the laws recorded
    let owed = scope.create_function(move |_: &Lua, (player, currency): (Value, Value)| {
        let what = "vox.rules.owed";
        Ok(call
            .host
            .owed(id_arg(&player, what)?, &name_arg(&currency, what)?) as f64)
    })?;
    t.raw_set("owed", owed)?;
    // pays down a player's fine by up to `amount`; the script charges its own price (a clerk takes
    // the coins first), and the world settles at most what is owed
    let settle = scope.create_function(
        move |_: &Lua, (player, currency, amount): (Value, Value, Value)| {
            let what = "vox.rules.settle";
            let (player, currency) = (id_arg(&player, what)?, name_arg(&currency, what)?);
            let n = real(&amount, what)?;
            if !(0.0..=f64::from(MAX_FINE)).contains(&n) {
                return Err(refused(what, "an amount from 0 to 1000000"));
            }
            let mut list = call.settles.borrow_mut();
            if list.len() >= 8 {
                return Err(refused(what, "at most 8 settlements in one call"));
            }
            list.push((player, currency, n as u64));
            Ok(())
        },
    )?;
    t.raw_set("settle", settle)?;
    Ok(t)
}
