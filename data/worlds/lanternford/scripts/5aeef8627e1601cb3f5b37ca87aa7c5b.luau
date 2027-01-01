-- Lanternford's greetings (tools/assets/build_city.py, triggers): a box that tells a player who
-- walks into it `ctx.params.message`, once. It remembers the last 30 players it greeted (by a hash of the name)
-- (the state holds at most 32 keys), so a newcomer hears it and a regular is left in peace.

local KEEP = 30

-- a state key must be a Luau name of at most 32 characters, so a player's is a hash of their name
local function key(player)
    local h = 5381
    for i = 1, #player.name do
        h = (h * 33 + string.byte(player.name, i)) % 2147483647
    end
    return "p" .. tostring(h)
end

function on_enter(ev, ctx)
    local p = ev.player
    if not p then
        return
    end
    local k = key(p)
    if ctx.state[k] then
        return
    end
    local n = 0
    for _ in pairs(ctx.state) do
        n += 1
    end
    if n >= KEEP then
        -- forget the one greeted longest ago
        local oldest, at = nil, math.huge
        for name, tick in pairs(ctx.state) do
            if type(tick) == "number" and tick < at then
                oldest, at = name, tick
            end
        end
        if oldest then
            ctx.state[oldest] = nil
        end
    end
    ctx.state[k] = ev.tick
    vox.notice(ctx.params.message, p.id)
end
