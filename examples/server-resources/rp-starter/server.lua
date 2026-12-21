-- rp-starter: Official roleplay starter Lua 5.4 resource for karma-server.
-- Demonstrates periodic tick paychecks, SQLite-backed shop purchases, /me, /ooc, and admin tools.

local DEFAULT_SHOP = {
    water = { label = "Bottled Water", price = 25 },
    medkit = { label = "First Aid Kit", price = 250 },
    repairkit = { label = "Vehicle Repair Kit", price = 450 },
    radio = { label = "Handheld Radio", price = 600 },
}

local PAYCHECK_AMOUNT = 500
local PAYCHECK_INTERVAL_SECS = tonumber(db.get("rp_starter", "paycheck_interval_secs")) or 300
local tick_accum = 0

-- Seed catalog into SQLite server_kv if not already customized by the operator.
if not db.get("rp_starter", "shop_catalog") then
    db.set("rp_starter", "shop_catalog", DEFAULT_SHOP)
end

local function load_shop()
    return db.get("rp_starter", "shop_catalog") or DEFAULT_SHOP
end

local function is_admin(player)
    return player.role == "admin" or player.role == "mod"
end

on("tick", function(dt)
    tick_accum = tick_accum + (tonumber(dt) or 1)
    local interval = tonumber(db.get("rp_starter", "paycheck_interval_secs")) or PAYCHECK_INTERVAL_SECS
    if interval < 1 then
        interval = 1
    end
    if tick_accum < interval then
        return
    end
    tick_accum = 0
    local online = players.all()
    for i = 1, #online do
        local p = online[i]
        players.give_money(p.id, PAYCHECK_AMOUNT)
        players.notify(p.id, "Paycheck", "Received $" .. tostring(PAYCHECK_AMOUNT) .. " citizen stipend.")
    end
end)

commands.register("shop", "Browse items available for purchase", function(player, _args)
    local shop = load_shop()
    local rows = {}
    for id, entry in pairs(shop) do
        rows[#rows + 1] = id .. " ($" .. tostring(entry.price) .. " - " .. tostring(entry.label) .. ")"
    end
    table.sort(rows)
    players.chat(player.id, "Shop: " .. table.concat(rows, " | ") .. " — use /buy <item> [qty]")
end)

commands.register("buy", "Purchase an item from the shop: /buy <item> [qty]", function(player, args)
    local item_id = args[1] and string.lower(args[1]) or ""
    local qty = math.floor(tonumber(args[2]) or 1)
    if item_id == "" or qty <= 0 then
        players.chat(player.id, "Usage: /buy <item> [qty]")
        return
    end
    local shop = load_shop()
    local item = shop[item_id]
    if not item then
        players.chat(player.id, "Item '" .. item_id .. "' not found. Type /shop to browse.")
        return
    end
    local total_cost = math.floor(item.price) * qty
    local cash = players.get_money(player.id)
    if cash < total_cost then
        players.chat(player.id, "Not enough cash! Need $" .. tostring(total_cost) .. ", have $" .. tostring(cash) .. ".")
        return
    end
    players.give_money(player.id, -total_cost)
    local new_qty = inventory.add(player.uid, item_id, item.label, qty, { bought_price = item.price })
    players.notify(
        player.id,
        "Purchase Complete",
        "Bought " .. item.label .. " x" .. tostring(qty) .. " for $" .. tostring(total_cost) .. " (owned: " .. tostring(new_qty) .. ")"
    )
end)

commands.register("me", "Perform a roleplay action: /me <action>", function(player, args)
    if #args == 0 then
        players.chat(player.id, "Usage: /me <action>")
        return
    end
    players.broadcast("* " .. player.name .. " " .. table.concat(args, " "))
end)

commands.register("ooc", "Out-of-character global chat: /ooc <message>", function(player, args)
    if #args == 0 then
        players.chat(player.id, "Usage: /ooc <message>")
        return
    end
    players.broadcast("[OOC] " .. player.name .. ": " .. table.concat(args, " "))
end)

commands.register("kick", "Admin: kick a player: /kick <player_id> [reason]", function(player, args)
    if not is_admin(player) then
        players.chat(player.id, "Admin role required to use /kick.")
        return
    end
    local target_id = math.floor(tonumber(args[1]) or 0)
    if target_id <= 0 then
        players.chat(player.id, "Usage: /kick <player_id> [reason]")
        return
    end
    local reason_parts = {}
    for i = 2, #args do
        reason_parts[#reason_parts + 1] = args[i]
    end
    local reason = #reason_parts > 0 and table.concat(reason_parts, " ") or "Kicked by admin"
    players.kick(target_id, reason)
end)

commands.register("announce", "Admin: broadcast a server announcement toast: /announce <message>", function(player, args)
    if not is_admin(player) then
        players.chat(player.id, "Admin role required to use /announce.")
        return
    end
    if #args == 0 then
        players.chat(player.id, "Usage: /announce <message>")
        return
    end
    local msg = table.concat(args, " ")
    players.notify(0, "Announcement", msg)
    players.broadcast("[ANNOUNCE] " .. msg)
end)
