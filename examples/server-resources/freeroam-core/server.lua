-- freeroam-core: Official starter freeroam Lua 5.4 resource for karma-server.
-- Demonstrates economy, SQLite inventory & garage persistence, world sync, and chat commands.

local STARTER_CASH = 5000

local function format_money(amount)
    return "$" .. tostring(math.floor(tonumber(amount) or 0))
end

on("playerJoin", function(player, is_new)
    if is_new then
        players.set_money(player.id, STARTER_CASH, 0)
        players.notify(
            player.id,
            "Welcome!",
            "You received " .. format_money(STARTER_CASH) .. " starter cash. Type /help for commands."
        )
        server.log("Granted starter cash to new player " .. player.name .. " (" .. player.uid .. ")")
    else
        local cash, bank = players.get_money(player.id)
        players.notify(
            player.id,
            "Welcome back, " .. player.name,
            "Balance: " .. format_money(cash) .. " cash | " .. format_money(bank) .. " bank"
        )
    end
    players.broadcast(player.name .. " joined the server.")
end)

on("playerLeave", function(player, reason)
    db.set("freeroam_last_seen", player.uid, {
        name = player.name,
        x = player.x,
        y = player.y,
        z = player.z,
        left_at = os.time(),
        reason = reason or "disconnect",
    })
    players.broadcast(player.name .. " left the server.")
end)

commands.register("help", "List all available server commands", function(player, _args)
    local cmds = commands.list()
    local names = {}
    for i = 1, #cmds do
        names[#names + 1] = "/" .. cmds[i].name
    end
    players.chat(player.id, "Commands: " .. table.concat(names, ", "))
end)

commands.register("tp", "Teleport to coordinates: /tp <x> <y> <z>", function(player, args)
    local x = tonumber(args[1])
    local y = tonumber(args[2])
    local z = tonumber(args[3])
    if not x or not y or not z then
        players.chat(player.id, "Usage: /tp <x> <y> <z>")
        return
    end
    players.teleport(player.id, x, y, z)
    players.notify(player.id, "Teleported", string.format("Moved to %.1f, %.1f, %.1f", x, y, z))
end)

commands.register("car", "Spawn a vehicle by hash or model name: /car <hash_or_name>", function(player, args)
    local target = args[1]
    if not target or target == "" then
        players.chat(player.id, "Usage: /car <model_hash_or_name>")
        return
    end
    vehicles.spawn(player.id, target)
    players.notify(player.id, "Vehicle Spawned", "Requested vehicle: " .. target)
end)

commands.register("weather", "Change server weather: /weather <name_or_index>", function(player, args)
    local w = args[1]
    if not w or w == "" then
        players.chat(player.id, "Usage: /weather <clear|extrasunny|clouds|overcast|rain|thunder|foggy|snow>")
        return
    end
    local ok, idx = pcall(world.set_weather, w)
    if not ok then
        players.chat(player.id, "Unknown weather '" .. w .. "'.")
        return
    end
    players.broadcast(player.name .. " changed weather to " .. w .. " (id " .. tostring(idx) .. ").")
end)

commands.register("time", "Set server clock: /time <hour> [minute]", function(player, args)
    local h = tonumber(args[1])
    local m = tonumber(args[2]) or 0
    if not h then
        players.chat(player.id, "Usage: /time <0-23> [0-59]")
        return
    end
    local sh, sm = world.set_time(math.floor(h), math.floor(m))
    players.broadcast(string.format("%s set server time to %02d:%02d.", player.name, sh, sm))
end)

commands.register("cash", "Show your current cash and bank balance", function(player, _args)
    local cash, bank = players.get_money(player.id)
    players.chat(player.id, "Cash: " .. format_money(cash) .. " | Bank: " .. format_money(bank))
end)

commands.register("pay", "Send cash to another player: /pay <player_id> <amount>", function(player, args)
    local target_id = math.floor(tonumber(args[1]) or 0)
    local amount = math.floor(tonumber(args[2]) or 0)
    if target_id <= 0 or amount <= 0 then
        players.chat(player.id, "Usage: /pay <player_id> <amount>")
        return
    end
    if target_id == player.id then
        players.chat(player.id, "You cannot pay yourself.")
        return
    end
    local target = players.get(target_id)
    if not target then
        players.chat(player.id, "Player #" .. tostring(target_id) .. " is not online.")
        return
    end
    local sender_cash = players.get_money(player.id)
    if sender_cash < amount then
        players.chat(player.id, "Insufficient cash (" .. format_money(sender_cash) .. " available).")
        return
    end
    players.give_money(player.id, -amount)
    players.give_money(target_id, amount)
    players.notify(player.id, "Payment Sent", "Paid " .. format_money(amount) .. " to " .. target.name)
    players.notify(target_id, "Payment Received", player.name .. " sent you " .. format_money(amount))
end)

commands.register("inv", "List items in your persistent inventory", function(player, _args)
    local items = inventory.list(player.uid)
    if #items == 0 then
        players.chat(player.id, "Your inventory is empty.")
        return
    end
    local parts = {}
    for i = 1, #items do
        parts[#parts + 1] = items[i].label .. " x" .. tostring(items[i].qty)
    end
    players.chat(player.id, "Inventory: " .. table.concat(parts, ", "))
end)

commands.register("giveitem", "Add an item to your inventory: /giveitem <item_id> <qty> [label]", function(player, args)
    local item_id = args[1]
    local qty = math.floor(tonumber(args[2]) or 1)
    if not item_id or item_id == "" or qty <= 0 then
        players.chat(player.id, "Usage: /giveitem <item_id> <qty> [label]")
        return
    end
    local label = args[3] or item_id
    local total = inventory.add(player.uid, item_id, label, qty, { source = "command" })
    players.chat(player.id, "Added " .. label .. " x" .. tostring(qty) .. " (total: " .. tostring(total) .. ").")
end)

commands.register("garage", "Manage owned vehicles: /garage [add <hash> [plate] | spawn <index>]", function(player, args)
    local sub = args[1] and string.lower(args[1]) or "list"
    if sub == "add" then
        local model = args[2]
        if not model or model == "" then
            players.chat(player.id, "Usage: /garage add <model_hash_or_name> [plate]")
            return
        end
        local rec = vehicles.give(player.uid, model, args[3])
        players.chat(player.id, "Saved vehicle to garage: plate " .. rec.plate .. " (uid " .. rec.veh_uid .. ").")
        return
    end
    local owned = vehicles.list(player.uid)
    if sub == "spawn" then
        local idx = math.floor(tonumber(args[2]) or 1)
        local chosen = owned[idx]
        if not chosen then
            players.chat(player.id, "No vehicle at garage slot #" .. tostring(idx) .. ".")
            return
        end
        vehicles.spawn(player.id, chosen.model_hash)
        players.notify(player.id, "Garage", "Delivered plate " .. chosen.plate)
        return
    end
    if #owned == 0 then
        players.chat(player.id, "Your garage is empty. Use /garage add <hash> [plate].")
        return
    end
    local parts = {}
    for i = 1, #owned do
        parts[#parts + 1] = string.format("#%d [%s] 0x%X", i, owned[i].plate, owned[i].model_hash)
    end
    players.chat(player.id, "Garage: " .. table.concat(parts, " | "))
end)
