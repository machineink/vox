-- The host API a world's Luau scripts see: the global `vox`, and the tables a handler gets
-- (docs/design/scripting.md, "Host API" and "The definition file"). Scripts do not run this file;
-- luau-lsp and a later editor panel read it for types.
-- The server checks it against the code: the test `script_host_definition_file_matches`
-- (bins/vox-server/src/script_host.rs) fails if a function declared under `vox` is not registered,
-- or a registered one is not declared. Keep the two in step.
-- `vox` is set only while a handler runs; a kept reference fails on the next call.

-- A block cell, in whole blocks.
type Cell = { x: number, y: number, z: number }

-- A point in blocks, any finite numbers.
type Vec3 = { x: number, y: number, z: number }

-- A player as a script sees one. It has no account id.
type Player = { id: number, name: string, x: number, y: number, z: number }

-- A prop as `vox.props.get` and `vox.props.find` give it. `channel` is absent when the prop has none.
type PropInfo = {
    id: number,
    state: number,
    variant: number,
    channel: number?,
    x: number,
    y: number,
    z: number,
}

-- The event a handler is called for. Only the fields its kind has are set.
type Event = {
    kind: "enter" | "leave" | "use" | "state" | "signal" | "tick" | "after" | "verb",
    tick: number,
    player: Player?,
    prop: number?,
    state: number?,
    channel: number?,
    arg: (boolean | number | string)?,
}

-- The call's context. `trigger` and `params` are read only; `state` is saved after the call.
type Ctx = {
    trigger: string,
    params: { [string]: any },
    state: { [string]: boolean | number | string },
}

-- A trigger's handler. The script's global functions are the handlers.
type Handler = (ev: Event, ctx: Ctx) -> ()

declare vox: {
    -- Reads and edits of blocks. Edits are checked and applied after the call returns.
    blocks: {
        -- The name of the block at a cell, or nil outside the world.
        get: (x: number, y: number, z: number) -> string?,
        -- How many cells in the box hold the named block.
        count: (min: Cell, max: Cell, name: string) -> number,
        -- Sets one cell to the named block.
        set: (x: number, y: number, z: number, name: string) -> (),
        -- Sets every cell in the box to the named block.
        fill: (min: Cell, max: Cell, name: string) -> (),
    },
    players: {
        -- The players inside a box trigger.
        inside: () -> { Player },
        -- The players within r blocks of a point.
        near: (x: number, y: number, z: number, r: number) -> { Player },
        -- Moves a player to a point, as a respawn does.
        move: (player: number, x: number, y: number, z: number) -> (),
        -- Sends a player through the named portal, as walking into it does.
        send_through: (player: number, portal: string) -> (),
        -- Hurts a player by n half-hearts, 1 to 20. Does nothing in a world with damage off.
        damage: (player: number, n: number) -> (),
        -- Heals a player by n half-hearts, 1 to 20, up to full. Does nothing in a world with damage off.
        heal: (player: number, n: number) -> (),
    },
    props: {
        -- The prop with this id, or nil.
        get: (id: number) -> PropInfo?,
        -- The props on a channel, or within a radius of a point. Give near and radius together.
        find: (f: { channel: number?, near: Vec3?, radius: number? }) -> { PropInfo },
        -- Sets a prop's state, a whole number from 0 to 7.
        set_state: (id: number, state: number) -> (),
    },
    world: {
        -- The world's tick counter.
        tick: () -> number,
        -- The world's time of day, in hours from 0 to 24.
        time_of_day: () -> number,
    },
    random: {
        -- A number from 0 up to, not including, 1. Seeded for each call.
        float: () -> number,
        -- A whole number from lo to hi, both included.
        int: (lo: number, hi: number) -> number,
    },
    channel: {
        -- Sets the state of every prop on a channel, then queues signal events.
        send: (channel: number, state: number) -> (),
    },
    objective: {
        -- Marks an objective reached, once until it is reset.
        complete: (name: string?) -> (),
        -- Clears the reached objectives.
        reset: () -> (),
    },
    -- Shows a notice: to one player, or to the players inside a box trigger when no player is given.
    notice: (text: string, player: number?) -> (),
    -- Calls the global function `fn` of this script after some seconds, with ev.kind "after" and ev.arg.
    after: (seconds: number, fn: string, arg: (boolean | number | string)?) -> (),
    -- Answers a law's hook (ev.kind "verb", ev.arg "<verb>|<zone>"): what follows the verb. kind is
    -- "allow", "deny", "warn", "flag", "fine" or "eject"; text is the reason, the flag or the currency;
    -- amount is a fine's. The last call wins; a hook that says nothing leaves the law's own effect.
    verdict: (kind: string, text: string?, amount: number?) -> (),
    rules: {
        -- What the world's laws say of a verb ("harm", "cast", "summon", "trade", "build", "break", "take",
        -- "enter", "fly", "speak") for a player where they stand: the effect and a reason.
        ask: (verb: string, player: number) -> (string, string),
        -- What a player owes in a currency (fines the laws have charged them), 0 when nothing.
        owed: (player: number, currency: string) -> number,
        -- Takes up to amount of the player's fine in a currency off what they owe; a fine paid to
        -- nothing is dropped. At most 8 settles a call.
        settle: (player: number, currency: string, amount: number) -> (),
    },
    -- Writes a line to the server log.
    log: (text: string) -> (),
}
