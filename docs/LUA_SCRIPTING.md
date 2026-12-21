# KARMA Online Lua 5.4 Scripting Guide

`karma-server` embeds a sandboxed **Lua 5.4** runtime so server owners can write freeroam utilities, economies, shops, roleplay jobs, admin tools, and custom `/` chat commands without compiling Rust or C++.

- **Zero extra install:** Lua 5.4 is compiled directly into `karma-server`.
- **Sandboxed by default:** `os.execute`, `io.popen`, and `package.loadlib` are disabled, and an instruction-count hook aborts runaway loops safely so a buggy script cannot hang the server.
- **Live reload:** Edit any `server.lua` and type `reload` in the server console (or click Reload in the Launcher **`Host`** tab) to apply changes without disconnecting players.

---

## 1. Resource Folder Layout

Every script lives in its own folder under `resources/` (configured by `resources_dir` in `server.toml`):

```text
resources/
├── freeroam-core/
│   ├── resource.toml
│   └── server.lua
└── rp-starter/
    ├── resource.toml
    └── server.lua
```

### `resource.toml` Manifest

```toml
name = "my-resource"
version = "1.0.0"
author = "YourName"
description = "Starter economy and chat commands"
entry = "server.lua"
enabled = true
```

---

## 2. Events (`on(event, fn)`)

Register callbacks for server lifecycle and player actions:

```lua
on("playerJoin", function(player)
    players.notify(player.id, "Welcome!", "Type /help to view commands.")
    players.broadcast(player.name .. " joined the server.")
end)

on("playerLeave", function(player)
    server.log(player.name .. " disconnected.")
end)

on("chatMessage", function(player, text)
    -- Return false to suppress default chat broadcast (e.g. custom RP formatting)
    return true
end)

on("command", function(player, cmd, args)
    server.log(player.name .. " ran /" .. cmd)
end)

on("playerMove", function(player, x, y, z, heading)
    -- Called on throttled position updates
end)

on("playerDeath", function(player, killer_id)
    if killer_id and killer_id > 0 then
        players.broadcast(player.name .. " was eliminated.")
    end
end)

on("vehicleEnter", function(player, model_hash, seat)
    -- Fired when a player boards a vehicle
end)

on("tick", function(dt_ms)
    -- Called periodically on the server loop
end)
```

---

## 3. Built-In Lua API Reference

### `players`

| Function | Description |
| :--- | :--- |
| `players.all()` | Returns an array of connected player tables (`id`, `uid`, `name`, `role`, `cash`, `bank`, `xp`, `level`, `x`, `y`, `z`). |
| `players.get(id)` | Returns a single player table by numeric `peer_id`, or `nil` if offline. |
| `players.notify(id, title, body)` | Displays an in-game toast notification on the target client. |
| `players.chat(id, text)` | Sends a private chat/system line to a single player. |
| `players.broadcast(text)` | Sends a chat/system line to every connected player. |
| `players.teleport(id, x, y, z)` | Teleports the target player on their client. |
| `players.get_money(id)` | Returns `(cash, bank)` balances from SQLite. |
| `players.set_money(id, cash, bank)` | Sets `(cash, bank)` in SQLite and pushes the update to the client. |
| `players.give_money(id, delta)` | Adds (or subtracts) cash in SQLite and pushes the updated balance. |
| `players.kick(id, reason)` | Disconnects the player with a reason string. |
| `players.ban(id, reason)` | Marks the player banned in SQLite and disconnects them. |

### `inventory` (SQLite-Backed)

| Function | Description |
| :--- | :--- |
| `inventory.list(uid)` | Returns all items for `player_uid` (`item_id`, `label`, `qty`, `metadata`). |
| `inventory.count(uid, item_id)` | Returns current integer quantity of `item_id` (`0` if absent). |
| `inventory.add(uid, item_id, label, qty, meta)` | Adds `qty` to the player's inventory (`meta` is optional JSON/table). |
| `inventory.remove(uid, item_id, qty)` | Removes up to `qty`; returns `true` if the player had enough, `false` otherwise. |

### `vehicles` (SQLite Garage + Live Spawning)

| Function | Description |
| :--- | :--- |
| `vehicles.list(uid)` | Lists saved garage vehicles owned by `player_uid`. |
| `vehicles.give(uid, model_hash, plate)` | Persists a new owned vehicle record in SQLite and returns its `veh_uid`. |
| `vehicles.spawn(id, model_hash, x, y, z)` | Tells player `id`'s client to spawn `model_hash` near `(x, y, z)`. |

### `world`

| Function | Description |
| :--- | :--- |
| `world.set_weather(name_or_idx)` | Syncs weather across all connected clients (e.g. `"clear"`, `"rain"`, `"fog"`, or numeric index). |
| `world.set_time(hour, minute)` | Syncs world clock (`0..23`, `0..59`) across all connected clients. |

### `commands`

```lua
commands.register("pay", "Send cash to another player: /pay <id> <amount>", function(player, args)
    local target_id = tonumber(args[1])
    local amount = math.floor(tonumber(args[2]) or 0)
    if not target_id or amount <= 0 then
        players.chat(player.id, "Usage: /pay <id> <amount>")
        return
    end
    local cash = players.get_money(player.id)
    if cash < amount then
        players.chat(player.id, "Insufficient cash.")
        return
    end
    local target = players.get(target_id)
    if not target then
        players.chat(player.id, "Player not found.")
        return
    end
    players.give_money(player.id, -amount)
    players.give_money(target_id, amount)
    players.notify(target_id, "Payment Received", player.name .. " sent you $" .. amount)
end)
```

### `db` (Custom Server Key-Value Storage) & `server`

| Function | Description |
| :--- | :--- |
| `db.get(namespace, key)` | Reads a persisted JSON value from `server_kv` (returns `nil` if missing). |
| `db.set(namespace, key, value)` | Writes a JSON-serializable string/number/boolean/table to `server_kv`. |
| `server.log(msg)` | Writes a line to the server console and `journalctl` log. |
| `server.info()` | Returns a table with `name`, `max_players`, `player_count`, and `version`. |

---

## 4. Bundled Starter Resources

Two ready-to-use resources ship in [`examples/server-resources/`](../examples/server-resources/) and inside `KARMA-Online-v4.3.2-Windows-x64.zip`:

### `freeroam-core`
- Grants `$5,000` starter cash on first join and shows a welcome toast.
- Commands: `/help`, `/tp <x> <y> <z>`, `/car <hash>`, `/weather <name>`, `/time <h> <m>`, `/cash`, `/pay <id> <amount>`, `/inv`, `/giveitem <item> <qty>`, `/garage`.
- Saves player profile and position automatically on disconnect.

### `rp-starter`
- Pays a periodic paycheck to connected players on the `tick` event.
- SQLite item shop (`/shop`, `/buy <item>`) storing purchased items in `inventory`.
- Roleplay chat commands (`/me <action>`, `/ooc <message>`) and admin tools (`/kick <id> [reason]`, `/announce <message>`).

See [**Dedicated Servers Guide**](DEDICATED_SERVERS.md) for `server.toml`, SQLite backup tips, and Linux VPS deployment.
