# Scripting a world

For world owners and pack authors. Triggers make a world react: an altar that lights when the party
reaches it, a counter that tells you how often it was used. You write them in Luau. There is no
editor panel for them yet.

## What a trigger is

A trigger watches for an event and calls a function of a script. Triggers run only on the world
server. Your client never runs them, and a script can't change anything the world's own rules would
refuse. If a call asks for something it may not do, the whole call is refused and nothing it asked
for is applied.

## Where scripts live

- **A level:** the level's `world.triggers` list, and the scripts in a folder beside the level file
  named `<stem>.scripts/`. The Crypt is the example: `data/levels/dungeons/crypt.json` and
  `data/levels/dungeons/crypt.scripts/altar.luau`. A trigger names its script by file stem (`altar`),
  with letters `a` to `z`, digits and `_`. `vox-convert` turns the level into a world folder, and the
  world folder is what servers start from.
- **A content pack:** `scripts/<stem>.luau` and `triggers.json` inside the pack. The pack's
  `pack.json` must say `protocol.min` 17 or more. A pack trigger watches one prop that only that pack
  defines.

## Events

A handler is called as `function name(ev, ctx)`. `ev.kind` is one of:

- `enter` and `leave`: a player moves into or out of a box a level trigger watches.
- `use`: a player uses a prop a trigger watches.
- `state`: a watched prop's state changed.
- `signal`: something sent on a channel a level trigger watches.
- `tick`: a timer's period passed (level triggers).
- `after`: a call you asked for with `vox.after`.

A pack trigger listens to `use`, `state` or both. A level trigger watches a box, a channel or a timer.

## An example

The crate counter pack (`source/packs/crate-counter/`) has one trigger in `triggers.json`:

```json
{ "triggers": [ { "name": "count-uses", "script": "count", "fn": "on_use", "on": ["use"],
  "watch": { "prop": "<32-hex hash of the counter prop>" } } ] }
```

and `scripts/count.luau`:

```lua
function on_use(ev, ctx)
  ctx.state.uses = (ctx.state.uses or 0) + 1
  vox.notice("Opened " .. ctx.state.uses .. " times.", ev.player.id)
end
```

`ctx.state` is saved with the world, one copy for each counter. The pack's own README says how to
build it into a pack.

## Limits that matter

- **Points:** a call may use 20,000 interrupt points (function calls and loop steps; host and library
  work is charged too). Past that, the call fails.
- **Time:** all scripts together get 2 ms a tick. A call that runs out of time is put back and tried
  next tick. One that had the whole tick and still ran out counts as a failure.
- **Memory:** 8 MiB for a world's own scripts, 4 MiB for each pack that has scripts. A world uses
  scripts from at most 4 packs.
- **Actions per call:** at most 32. Of those, at most 4 each of notices, moves and doorway sends,
  and at most 512 block cells (pending `vox.after` calls count among the 32).
- **State:** `ctx.state` is a flat table of at most 32 keys, at most 4 KiB.
- **No `pcall`.** An error in a handler is a failure of that call. `string.find` takes plain text
  only, and `vox.random` replaces `math.random`.
- **Pack triggers** may set the state of their own pack's props and show notices, both within 16 m
  of the prop. They can't set blocks, move players, send on channels or end an objective.

## When a trigger is switched off

A trigger is switched off after 5 failures in 60 seconds, and at once if its script does not compile
or its top level fails. The reasons include `too many errors`, `out of memory`, `would not compile`,
`too slow`, `owner is no longer an editor`, `its script is missing` and `its prop is not only this
pack's`; a pack's trigger is also off when its script is missing from the pack or isn't a valid script. The server log names the trigger and the reason. Scripts run as `script:<trigger name>`
and never count toward a player's Authority.

## Hooks for the world's laws

A world's laws (`rules` in `world.ron`, see the [generators design](../design/world-generators.md))
can name a trigger as a law's `hook`. When that law decides a verb (`build`, `break`, `enter`,
`speak`...), the trigger is called with `ev.kind == "verb"`, `ev.player` the actor and `ev.arg` the
text `"<verb>|<zone>"`. It answers with `vox.verdict("deny", "closed for the night")` (or `allow`,
`warn`, `flag`, `fine` with a currency and an amount, `eject`), which replaces the law's own effect;
saying nothing leaves it. The call has a 3 ms CPU deadline. `vox.rules.ask(verb, player)` returns
what the laws say of a verb for a player, so a script of your own can obey them.
`vox.rules.owed(player, currency)` is what a player owes in fines of that currency, and
`vox.rules.settle(player, currency, amount)` takes that much off (a clerk's trigger that sells
a pardon, say). A world with no inventory or magic system of its own routes `trade`, `take`,
`cast` and `summon` through `vox.rules.ask` before doing them.

## More

- The host API's types: [data/scripting/vox.d.luau](../../data/scripting/vox.d.luau).
- The design and what was built: [scripting design](../design/scripting.md).
