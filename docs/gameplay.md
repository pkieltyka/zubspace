# Gameplay

Zubspace plays like SubSpace / Subspace Continuum: top-down dogfighting in
large tile maps, eight ships, guns and bombs, special items and randomly
spawning prizes ("greens"). Chaos and Extreme are free-for-all: each player
and bot has its own frequency, so everyone is hostile to everyone. 17th
Parallel plays as two teams, with turf flags and soccer
([Team zones](#team-zones-17th-parallel)).

The game server owns all game state, including movement admission, weapons,
damage, prizes, scores, spawning and bots. The browser predicts the local
ship and draws what the server reports. [Server authority](authoritative_server.md)
describes how that works; this page describes the game itself.

Behaviour follows the reference game client wherever Zubspace has not chosen
otherwise, converted to this codebase's units.

## Zones

| Zone id | Name | Map | Menu |
| --- | --- | --- | --- |
| `chaos-zone` | Chaos Zone | `bdhadar.lvl` + 14 LVZ archives | Listed; the default |
| `extreme` | Extreme | `doomsy8.lvl` + 8 LVZ archives | Unlisted; open with `?zone=extreme` or `?arena=extreme` |
| `17th-parallel` | 17th Parallel | `pub.lvl`, no LVZ | Listed |

Each zone lives in `assets/zones/<id>/`: a `zone.bundle` manifest (id, display
name, map, settings, news and LVZ files with SHA-256 pins), `arena.conf`, the
map, its LVZ archives and `news.txt`.

- Chaos and Extreme are embedded in the server binary. A server started with
  `zone_bundle_root` also loads bundle directories from disk; a bundle replaces
  the embedded zone of the same id only with `allow_zone_overrides = true` and
  `override=<id>` in its manifest. Extra directories add zones (at most 64).
  The shipped configurations load `assets/zones` this way, which is how
  17th Parallel is loaded; a server without `zone_bundle_root` does not have it.
- The main menu shows a row of zone links, when the server lists more than
  one zone. Each listed zone is one link with its player count, and the
  selected one is highlighted; clicking a zone this server plays selects it
  for Play (its link is the page with `?zone=<id>`). A zone is listed when
  its `zone.bundle` says `listed=1` (embedded Chaos is listed, embedded
  Extreme is not). An unlisted zone is still reachable with `?zone=<id>`, and
  the row then includes it.
- A server process runs one zone at a time. A join for a different zone
  switches the zone only while no human is in the game; otherwise it is
  refused with `ZUBSPACE_ARENA_BUSY`, and the menu explains why. A server
  started with zone switching disabled (`allow_zone_switching = false`)
  never switches and refuses other zones with `ZUBSPACE_ARENA_LOCKED`. When the
  selected zone is on standby, the menu says it opens once no one is playing
  the open zone.
- Zones hosted by other Zubspace instances appear as links marked ↗, from the
  server's `[[remote_zone]]` config; clicking one opens that instance. One
  whose server cannot be reached is grayed out as "(offline)" and cannot be
  clicked. See [deployment](deployment.md#zones-on-other-instances).
- The Random button beside the player name fills in a random valid name.
- The browser downloads and caches the zone files; see
  [Zone file cache](zone-file-cache.md).
- Chaos settings provenance and Zubspace's changes are in
  [Chaos Zone settings](chaos_zone_settings.md). Extreme's `arena.conf` names
  its public source in its header. 17th Parallel's `arena.conf` is converted
  from that zone's original subgame2 `pub.cfg`; its header lists what the
  conversion changed.
- `assets/zones/zone.dat` is the original Continuum zone directory listing,
  kept for reference. Nothing loads it at runtime.

## Ships

| Key (in the Esc menu) | Ship |
| --- | --- |
| 1 | Warbird |
| 2 | Javelin |
| 3 | Spider |
| 4 | Leviathan |
| 5 | Terrier |
| 6 | Weasel |
| 7 | Lancaster |
| 8 | Shark |

Ship stats, weapon levels, costs and timers come from the zone's
`arena.conf`, which the server turns into the Continuum settings packet that
both sides use. Changing ship or entering spectator mode needs full energy.

**Starting loadout.** With `maxed_spawn_loadout = true` (the default and the
shipped setting), every life starts with maximum energy, recharge, thrust,
speed and rotation, maximum gun and bomb levels, shrapnel, bouncing bullets,
multifire and proximity capability, full item counts, and every status
ability the ship allows (toggled off). Bounty starts at the ship's
`InitialBounty`: 30 in Chaos, 3 in Extreme. With the setting off, players
start from their ship's `Initial*` values plus `InitialBounty` random prizes,
as in Continuum.

A zone can leave bouncing bullets out of the maxed loadout with a server-only
section in its `arena.conf`:

```ini
[MaxedLoadout]
BouncingBullets=0
```

Players then earn them as greens (the `BouncingBullets` prize weight). Leaving
the section out, as Chaos and Extreme do, keeps them in the loadout. 17th
Parallel sets it.

**Free-for-all.** In Chaos and Extreme, players and bots get distinct
frequencies. Requests to change frequency, including the `=N` chat command,
are refused. Team zones work differently ([Team zones](#team-zones-17th-parallel)).

## Controls

Two layouts are live at the same time: arrow keys with Ctrl/X, Z/Tab and Q,
or WASD with `,` `.` `/`. Mapping is in `src/input.rs`
(`semantic_action_for_press`, `number_gameplay_action`) and
`src/gameplay/player_input.rs`.

### Flying

| Action | Keys |
| --- | --- |
| Thrust / reverse | Up or W / Down or S (held) |
| Turn | Left or A / Right or D (held) |
| Afterburner | Hold Shift while thrusting or reversing |
| Guns | Ctrl, X or `,`; hold to keep firing. X and `,` also fire while Shift is held |
| Bomb | Tab, Z or `.` |
| Mine | Shift+Tab, Shift+Z, Shift+`.`, or M |
| Repel | Q, `/`, or Shift+Ctrl |
| Burst | 1 or Shift+Delete |
| Rocket | 2 or F3 |
| Decoy | 3 or F5 |
| Brick | 4 or F4 (not in a safe zone) |
| Thor | 5 or F6 |
| Stealth | 6 or Home |
| Cloak | 7 or Shift+Home |
| X-Radar | 8 or End |
| Antiwarp | 9 or Shift+End |
| Multifire on/off | `-` or Delete |
| Place portal, or warp to it | 0 |
| Place portal | Shift+Insert |
| Warp | Insert: to your portal if one is placed, otherwise home (needs full energy) |
| Random warp | Shift+0 or Backspace (Backspace still deletes while chatting) |
| Attach / detach | F7 |
| Player list | Space shows or hides it, and it stays up while you fly. F2 switches between the full table and a narrow names-and-points view (and shows a hidden list). PgUp/PgDn page it; Shift+PgUp/PgDn show one row fewer or more |
| Full map | Hold Alt |
| Chat | Enter |
| Menu | Esc or `` ` `` (backtick, the tilde key). Backtick doesn't take the browser out of full screen, which Esc does in most browsers, and types a backtick while chatting |
| Controls guide | F1, during play or in the Esc menu (Esc closes it). It shows the keyboard diagram and, below it, every other shortcut: weapon and item aliases, the player list, the Esc menu, spectating, chat and the sound volume commands |

The numpad digits work like the number keys above them, NumLock on or off.

Each key press is recorded with the Shift and Ctrl state at the moment it went
down, so chords such as Shift+Delete work however quickly they are released.
Key repeat does not count as a new press.

### Esc menu

| Key | Action |
| --- | --- |
| Esc or `` ` `` | Resume |
| 1–8 | Change ship |
| S | Spectate |
| Q | Leave the zone |
| K | Controls guide (also F1) |
| F | Fullscreen (in Chrome and Edge this also keeps the arrow keys from the system, so Ctrl+arrow on a Mac steers and fires instead of switching desktops; Safari and Firefox can't, so Mac players there can turn off those shortcuts under System Settings → Keyboard → Keyboard Shortcuts → Mission Control) |
| T | Status display: icons, or a text column on the left |
| N | Ship names: centred above the ship, or at its lower right (a low-energy reading then takes the name's line and the name drops one line) |
| I | Zone news (any key closes it) |
| Enter | Close the menu and open chat |

The player list's two views follow the reference game's stat box. The full
table (452 pixels) shows name, score, wins, losses, rating and average bounty;
the narrow Points view shows only names and scores, 124 pixels plus 8 per digit
of the highest score (never fewer than six digits), which suits a list left on
screen while flying. Names on your frequency (your team in a team zone, and
always yourself) are yellow and everyone else's are white, as in the reference
game's stat box; in a free-for-all zone each player has their own frequency, so
only you are yellow.

When players share a frequency (team play), both views group the list by team
like the reference game's Team Sort: a dark red header with the frequency as
four digits, a dashed rule and the team's player count, your own team first,
then the other teams by frequency, then the spectators under a header with no
number. In a free-for-all zone the list stays ungrouped.

The player list's visibility, size and view and the T and N choices are saved in the
browser and apply again next time.

### Zone news

Entering a zone asks the server for its news (`0x0d`, answered with a `0x10`
file transfer) once the map is ready, and shows it in a panel, as the original
client's news window did. The panel never takes keyboard focus or blocks
play: the next key press closes it and still acts in the game (a key already
held down does not count), and the mouse wheel scrolls it. It opens by itself
only when this browser has not yet seen that exact news for the zone, so
edited news opens again and unchanged news stays out of the way; Esc menu I
always shows it. If the first-play controls guide is open, the news waits for
it to close.

The text is shown as plain text, never as markup. Bytes are read as Latin-1
(which covers ASCII), CR LF and CR become line breaks, other control
characters except tabs are dropped, and at most 64 KiB is shown. Long lines
wrap and long news scrolls. A zone's news comes from its bundle's `news.txt`,
or from the server's `news_dir` when the operator supplies one
([deployment](deployment.md#zone-news)). The server sends the news to one
connection at most once every five seconds.

### Spectating

| Action | Keys |
| --- | --- |
| Follow a player | Click their name in the player list (Space) |
| Pan the camera | Arrows or WASD; hold Shift to pan faster. Panning stops following |
| Follow next player | Ctrl, X or `,` |
| Follow previous player | Tab, Z or `.` |
| X-Radar | 8 or End (not in `HideConcealed` zones) |
| Play again | Esc, then 1–8 |

A spectator follows a player from the start: entering spectator mode picks one
at random, and the followed player's row is highlighted in the player list.
The first Ctrl or Tab press picks the nearest player; later presses step
through players in id order. When the followed player leaves the arena or
starts spectating, the camera moves to another player at random. When nobody
can be followed, the camera waits at a random open spot on the map and follows
the first player who can. Panning turns automatic following off until the
next follow.

A zone whose `arena.conf` sets `[Spectator] HideConcealed=1` (17th Parallel)
also keeps cloaked and stealthed players hidden from spectators: they cannot
be followed, from the list or with Ctrl and Tab, spectators get no X-Radar,
and a followed player who cloaks or stealths hands the camera to someone else
at random. The server refuses follow requests for them as well. The Continuum
settings packet has no room for this setting, so the client reads it from its
own copy of the zone's `arena.conf`.

### Chat

Chat messages support up to 256 characters, with up to three wrapped draft
lines visible while typing. Backspace and Delete both erase the previous
character in chat, including native key repeat. Up/Down recall the last 16 lines you
sent; Tab completes a name after `/p`.

| Input | Effect |
| --- | --- |
| `text` | Public message |
| `'text`, `//text`, `/t text`, `/team text` | Team message |
| `/p name text` (also `/pm`, `/msg`, `/private`) | Private message, by name, name prefix or player id |
| `/s N text`, `/sound N text` | Message with chat sound N (0–255) |
| `?ping`, `?lag` | Show local RTC connection diagnostics |
| `?status` | Show recharge, thruster, speed and rotation upgrade percentages and shrapnel |
| `?sound N`, `?chat N`, `?voice N`, `?music N` | Volume 0–10 (`?sound=N` also works). The browser remembers the four volumes for the next visit (`localStorage` key `zubspace.audioVolumes`) |
| `?bounty`, `?bounty ship` | This month's bounty records, where the server keeps them ([Monthly points, bounty records and buying](#monthly-points-bounty-records-and-buying)) |
| `?buy`, `?buy=item` | List or buy items, in zones that sell them |
| `?help` | List the commands the server answers |

A line that starts with `?` is a command and never goes out as chat. The
draft turns light purple as soon as its first character is `?`, and the sent
command is echoed, in purple, only to the player who typed it. The game answers
its own commands (`?ping`, `?lag`, `?status` and the volumes); every other `?`
line goes to the server, which answers only the sender with arena messages
(chat type 0, shown without a name; `src/bin/zubspace_server/server_commands.rs`).
An unknown command gets a short list of the ones that exist. The server has no
`*` commands.

### Connection diagnostics

The top-right HUD shows the selected WebRTC route's round-trip time beneath
energy, in milliseconds, sampled once a second. Missing, disconnected or stale
measurements display `-- ms`; local offline play has no ping readout. The
readout turns yellow from 150 ms and red from 300 ms. This is
transport RTT, not a measurement of server processing or presentation delay.
`?ping` reports current, average, low and high RTT over up to 60 recent samples.
`?lag` adds mean successive RTT variation. Packet loss is explicitly unavailable:
the server's probe-loss readings are not sent to the client by this protocol.
Both commands reply locally in chat without broadcasting the request.

### Developer keys

`debug=31337` in the page URL adds a text HUD and energy labels on other
ships, and makes F9 toggle the developer overlay, which includes the network
status panel and shading of hidden solid tiles (see
[Chaos hidden solid tiles](#chaos-hidden-solid-tiles)). Without it, F9 does
nothing.

## Arena score leader

The currently playing pilot with the highest total score (kill points plus flag
points) has the original gold rotating Subspace shield after their ship name. Server bots participate too, and the leader sees it on their own ship.
Spectators are excluded; tied scores go to the lowest player ID. Death and
respawn retain eligibility, while leaving or switching to spectator promotes
the next eligible player. Selection uses the full authoritative arena roster,
including players outside the camera's area of interest. The badge follows
normal name visibility, so it does not reveal a hidden cloaked opponent.
The ten 16×16 frames in `ssshield.bm2` repeat once per second.

## Weapons and items

| Weapon | Notes |
| --- | --- |
| Guns | Up to `MaxGuns` levels. Terrier fires two barrels. Multifire adds angled side shots. Bouncing bullets rebound off walls. A bullet impact burst (`explode0`) appears where any bullet strikes a ship, and where a non-bouncing bullet strikes a wall |
| Bombs | Up to `MaxBombs` levels. Proximity bombs also detonate near a target. Exploding bombs release `Shrapnel` fragments. Weasel fires EMP bombs, which pause the victim's recharge, and Lancaster bombs bounce off walls (`BombBounceCount`) |
| Mines | Bombs laid stationary, up to `MaxMines` per ship |
| Thor | A bomb that flies through walls |
| Burst | Bullets fanned in a full circle that arm when they first hit a wall |
| Decoy | A copy of your ship that drifts with your velocity and mirrors your turns |
| Repel | Pushes nearby enemy ships and weapons away |
| Rocket | A timed speed boost (`RocketThrust`, `RocketSpeed`, `RocketTime`) |
| Brick | A temporary wall (`BrickTime`) that its owner can fly through |
| Portal / Warp | Place a portal, then warp to it; without a portal, Warp returns home |

The server checks inventory, energy and cooldowns for every shot, simulates
every projectile, and applies damage, shrapnel and expiry. Lifetimes come from
the zone settings (`BulletAliveTime`, `BombAliveTime`, `MineAliveTime`,
`DecoyAliveTime` and so on), not from constants. An owner's death does not
remove their weapons; entering a safe zone, changing ship or spectating
removes that player's projectiles, mines and decoys still in play.

**Status abilities.** Stealth hides you from enemy radar; Cloak hides your ship
from enemy view; X-Radar shows cloaked and stealthed enemies; Antiwarp stops
enemies near you from warping or placing portals. Each drains energy per
second while on and switches off when energy cannot cover the cost.

**Safe zones** (tile 171) block firing and brick placement.

## Prizes

The server spawns greens while at least one human is in the game. Every
`PrizeDelay` it places up to `PrizeHideCount` new prizes on empty tiles in a
central area that grows with the player count, chosen by the `[PrizeWeight]`
table, with a `PrizeNegativeFactor` chance of a negative prize. Each lasts a
random time between `PrizeMinExist` and `PrizeMaxExist`, and the number on the
map is capped by `PrizeFactor` and the player count. A ship that dies while
moving may drop a green that lasts `DeathPrizeTime`.

Prize types: Recharge, Energy, Rotation, Stealth, Cloak, X-Radar, Warp, Guns,
Bombs, Bouncing Bullets, Thruster, Top Speed, Full Charge, Engine Shutdown,
Multifire, Proximity, Super, Shields, Shrapnel, Antiwarp, Repel, Burst, Decoy,
Thor, Multiprize, Brick, Rocket and Portal. Super lasts a random time up to
`SuperTime`; Shields last `ShieldsTime`.

## Spawning

The server chooses every spawn point:

- If the zone's `[Spawn]` section configures regions, a player spawns in region
  `frequency % configured regions`, at a random tile within its radius.
  Extreme configures one region at the map centre with a radius of 2 tiles.
- Otherwise (Chaos), players spawn at random in a central square whose size
  grows with the population, capped by `WarpRadiusLimit` (176 tiles in Chaos,
  which the formula always reaches). The radar-mode corners Continuum uses for
  team play are ignored in free-for-all.
- A candidate tile must fit the ship's hull clear of walls, wormholes and
  hostile bricks. After 100 failed tries the server tries the fallback point;
  if that is blocked, the spawn waits for the next attempt.
- Random warps (Shift+0 or Backspace) use the central square in every zone, ignoring
  `[Spawn]` regions.

After a death the server respawns the player after `EnterDelay` (hundredths
of a second) plus 1.25 s, but never sooner than 2 s; with `EnterDelay=0` the
wait is 2 s. That gives 2 s in Chaos and 3.25 s in Extreme
(`src/respawn.rs`).

Focused browser tests can pin the spawn region; see
[Test spawn regions](test-spawn-regions.md).

## Idle players move to spectator

A player who sits idle after spawning and is then killed by another player
(human or bot) is moved to spectator mode, so idle players do not keep
respawning in the arena as free kills. An idle player who is still alive keeps
their ship. This is not a general AFK timeout
(`src/bin/zubspace_server/spawn_idle.rs`).

- The clock starts with the life's first ordinary input. Movement keys, a
  change of heading or an accepted shot mark the life as active, and an active
  life is never moved, however long it later sits still. Drifting, status
  toggles, holding Shift alone and routine updates do not count.
- Once more than 120 seconds pass without activity, the next death by another
  player's hand makes the player a spectator instead of respawning them; a
  player killed earlier than that respawns as usual. Dying to one's own
  weapon does not count. The server sends a private notice (packet `0x8d`),
  the client shows "Moved to spectator: idle for over two minutes when
  killed." and the player can pick a ship again at once.
- Inactive time carries across respawns, so being killed repeatedly does not
  reset it. It restarts after an active life, a new zone or connection, or a
  ship chosen from the menu. Time spent loading does not count.
- The server logs `spawn_idle_spectator`. Bots are exempt.

## Monthly points, bounty records and buying

Four opt-in features, all on for 17th Parallel and off in Chaos and Extreme.

**Persistent points.** With `persistent_points` on (server config), players'
points, wins and losses survive server restarts. They are keyed by the
browser's player identity, the same one that restores a returning player's
score today, and are cleared at the start of each UTC month: a running server
zeroes every score at midnight UTC on the 1st and announces the new month, and
a server started in a new month starts empty.

**Bounty records.** With `bounty_records` on, the server keeps each ship's ten
highest bounties of the month, one entry per player, and announces each new
first place. `?bounty` lists every ship's record holder, marking your own
place; `?bounty terrier` (a name, a name prefix or a ship number) lists that
ship's ten. Only bounties above the ship's starting bounty count, and bots are
left out. The records clear with the points at the start
of each month.

**Names for the month.** With either feature on, a name belongs for the month
to the first player identity to join with it, whether or not that player is
online. Anyone else who tries the name (in any letter case) is turned away
with "That name belongs to another player this month." A player holds one name
at a time: joining under a new name frees the old one. Names are claimed again
each month, except that players online at the change keep theirs. There are no
passwords, so a player who clears their browser data or changes browser or
device can't use their name until the month ends.

The stores and the name claims live in one JSON file, `stats_file`, stamped with its month and
rewritten two seconds after a change (`src/bin/zubspace_server/monthly.rs`). A server stopped with
SIGINT or SIGTERM (Ctrl+C, `make stop`, `docker stop`) writes any change not yet saved before it
exits. The file's folder is created if it is missing. A relative path is taken from the folder the
server starts in. The file must outlive the server: not `/tmp`, which a reboot empties, and not a
container's own disk, which a rebuild replaces (mount a volume at `/var/lib/zubspace`). If the file
is missing at startup the server logs `monthly_stats_missing` and the month starts empty.

| Setting | Environment | Default | 17th Parallel |
| --- | --- | --- | --- |
| `stats_file` | `ZUBSPACE_SERVER_STATS_FILE` | empty (none) | `local/stats/17th-parallel.json` |
| `persistent_points` | `ZUBSPACE_SERVER_PERSISTENT_POINTS` | `false` | `true` |
| `bounty_records` | `ZUBSPACE_SERVER_BOUNTY_RECORDS` | `false` | `true` |

Either store without `stats_file` is a startup error.

**Buying.** A zone whose `arena.conf` has a server-only `[Buy]` section sells
items for points with `?buy=item` (`?buy item` also works); `?buy` alone lists
what the current ship can buy, with prices and the bounty each needs. It leaves
out items the ship cannot hold and items it already holds as many of as it
can, except held items the zone's damage can take away (those `[DamageLoss]`
lists, or any item when the zone uses the reference `DamageFactor` roll),
which stay on the list marked "you have it". Commands and their replies are
private: the line is never relayed and only the sender sees the answer.

```ini
[Buy]
Cooldown=60          ; seconds between two purchases of one item (default 60)
RocketPrice=500      ; points; an item is on sale when its Price is set
RocketBounty=20      ; bounty needed to buy it (default 0)
RocketExtraShips=12345678 ; ships that may buy it although their settings give them none
RocketLimit=1        ; how many such a ship may carry (default 1)
```

The items are `Bounce`, `MultiFire`, `Burst`, `Repel`, `Decoy`, `Thor`,
`Brick`, `Rocket`, `Portal`, `Stealth`, `Cloak`, `XRadar` and `AntiWarp`. A ship
can buy an item its own settings give it, up to its own maximum, plus any ship
listed in `ExtraShips` by number. A purchase needs a live ship, the bounty, the
points, room for the item and the item's cooldown to have passed; each player
can buy each item once per cooldown. It spends flag points (turf, soccer)
before kill points and updates the score at once. A green never lowers a count
above the ship's own maximum, so a bought rocket survives a rocket green.

17th Parallel's prices assume about 40–60 points a kill, a turf payout a
minute and about 5,000 points a soccer goal:

| Item | Points | Bounty | Ships |
| --- | --- | --- | --- |
| Bounce | 8,000 | 80 | every ship |
| MultiFire | 2,000 | 50 | every ship |
| Burst | 1,500 | 50 | Warbird, Spider |
| Repel | 1,000 | 40 | Warbird, Terrier |
| Decoy | 300 | 10 | every ship |
| Thor | 2,500 | 60 | Warbird, Leviathan |
| Brick | 800 | 30 | Shark, Warbird, Javelin |
| Rocket | 500 | 20 | every ship |
| Portal | 1,000 | 40 | Spider |
| Stealth | 1,500 | 40 | Spider, Terrier, Weasel, Shark |
| Cloak | 2,500 | 60 | Spider, Weasel, Shark |
| XRadar | 2,000 | 40 | Warbird, Terrier, Lancaster, Javelin, Leviathan |
| AntiWarp | 2,000 | 50 | Terrier |

Ships spawn with every item their settings give them, so most purchases
restock a used item or replace one lost to damage. Bouncing bullets, which
ships spawn without, and the extra ships' rockets, decoys, bricks and X-radar
are new.

**Item loss on damage.** A zone's server-only `[DamageLoss]` section replaces
the reference game's `DamageFactor` roll (`src/bin/zubspace_server/damage_loss.rs`):

```ini
[DamageLoss]
EnergyPercent=50  ; below this share of maximum energy a hit may cost an item
MaxChance=100     ; chance per hit at zero energy, per mille
Bounce=1          ; items that can be lost: Bounce, MultiFire, Proximity, Shrapnel
MultiFire=1
Proximity=1
Shrapnel=1
```

A non-lethal hit that leaves the ship below `EnergyPercent` of its maximum may
cost one listed item the player owns, chosen evenly among those they hold. The
chance is zero at the threshold and grows with the square of the shortfall:
with 17th Parallel's values it is 2.5% at a quarter of full energy and 10% at
zero. Only owned items are candidates, so a loss always takes something real
and never drains energy. Shrapnel loses one step of its shrapnel rate. The
player sees the usual "lost" notice; greens and `?buy` restore the items.

## Bots

Bots are server-side players with ordinary roster entries, lives, energy,
bounty and scores. They fight, die, respawn and collect prizes, and their
weapons go through the same projectile and damage code as players'.

**Configuration** (server config file, environment or command line):

| Setting | Environment | Default | Shipped prod/dev |
| --- | --- | --- | --- |
| `bot_count` | `ZUBSPACE_SERVER_BOT_COUNT` | 0 | 15 |
| `bot_ship_types` | `ZUBSPACE_SERVER_BOT_SHIP_TYPES` | `"1"` | `"1,4,5,7"` (Warbird, Leviathan, Terrier, Lancaster) |
| `bots_off_record` | `ZUBSPACE_SERVER_BOTS_OFF_RECORD` | `false` | `false` (the 17th Parallel instance sets `true`) |
| `bots_earn_no_points` | `ZUBSPACE_SERVER_BOTS_EARN_NO_POINTS` | `false` | `false` (the 17th Parallel instance sets `true`) |
| `bot_kills_earn_no_points` | `ZUBSPACE_SERVER_BOT_KILLS_EARN_NO_POINTS` | `false` | `false` (the 17th Parallel instance sets `true`) |
| `friendly_bomb_blasts` | `ZUBSPACE_SERVER_FRIENDLY_BOMB_BLASTS` | `false` | `false` (the 17th Parallel instance sets `true`) |

With `bots_off_record` on, a kill involving a bot, as killer or victim, changes
nobody's wins or losses: not the person's, not the bot's. Kill points, bounty,
flag transfer and the kill message are unchanged, so the W and L columns count
only kills between people.

With `bots_earn_no_points` on, bots gain no points of their own: no kill points
for their kills, and no flag points from turf payouts or soccer goals. A bot's
bounty still grows with its kills.

With `bot_kills_earn_no_points` on, killing a bot earns a person no kill points.
The killer's bounty still grows, as for any kill. With all three settings on,
as on 17th Parallel, bots neither earn nor give points or wins and losses, and
the score columns count only play between people.

Bots carry a small robot-head icon before their names, in ship labels and in the
player list, so they read as bots at a glance; a bot's Decoy carries it too, so
the icon never gives a Decoy away. Clients know bots by their player ids, which
start at 768.

Ships are assigned round-robin from `bot_ship_types`. Names come from a pool of
40, with `Bot N` as a fallback. About half the bots (chosen at random) have
X-Radar on.

A fifteen-bot roster has **3 Hard, 5 Medium and 7 Easy** pilots. Tiers are
shuffled independently of names, ship types and X-Radar, and persist through
respawns. Other roster sizes use `ceil(count / 5)` Hard and approximately
`count / 3` Medium (capped by the remaining slots), with the rest Easy. One bot
retains the existing Hard behavior.

| AI tier | Fire delay × ship setting | New-target reaction | Moving-target lead | Maximum aim drift |
| --- | --- | --- | --- | --- |
| Hard | 2× (previous behavior) | Immediate | Full intercept | None |
| Medium | 3× | 200 ms | 85% | ±3° |
| Easy | 4× | 400 ms | 65% | ±7° |

Aim drift changes smoothly over four seconds, staggered by pilot and life.
The bot steers toward its imperfect aim before firing; shots still leave its
actual facing and use ordinary shared weapon physics. All tiers have identical
ship stats, damage and energy rules for the same ship/loadout. Difficulty does
not weaken movement, collision handling or bomb self-preservation. These are
initial tuning values for playtesting, not a claim of equal win rates.

**Behaviour** (`src/bin/zubspace_server/server_tick/bots.rs`). Each tick a bot
picks one goal, in order:

1. Leave a safe zone it is in.
2. Head for a flag or ball, when objectives are enabled.
3. Chase its assigned human. Each live human is assigned at most one bot, so
   players are not mobbed. Bots approach a pilot in a safe zone but do not fire
   at them, and they cannot see a target that is both cloaked and stealthed
   unless they have X-Radar.
4. Pick up a nearby prize (within 640 px) when below 65% energy.
5. Fight another bot, if humans are present but it has none assigned.
6. Otherwise, patrol near the map centre: every six seconds the bot picks a
   point 256 px from the centre that it can reach in a straight line, flies
   there, slows down within 128 px of it and waits. With no such point it
   steers at the centre itself.

Bots fly with their ship's real turning, thrust and speed, collide with walls,
doors and bricks, and aim with the tier's lead and accuracy. They use their
tier's fire delay, never use multifire, and hold fire while no human is in the game.
After two consecutive gun volleys a bot fires a bomb instead when a two-second
forecast shows the explosion reaching the target without catching the bot,
and it keeps at least a quarter of its maximum energy after paying for it
(`server_tick/bots/tactics.rs`).

Bots respawn at a random point 96–512 px from the clear tile nearest the map
centre, never in a safe zone.

The native (non-browser) client build runs an offline sandbox with four local
bots. The browser client never simulates bots itself.

## Team zones (17th Parallel)

A zone plays as teams when its `arena.conf` sets `[Team] DesiredTeams` to 2 or
more. Only 17th Parallel does (2 teams); Chaos and Extreme leave it out and stay
free-for-all. The server code is `src/bin/zubspace_server/team_play.rs`.

**Teams.** Joining puts you on the team with fewer players in ships (frequency
0 or 1); bots alternate between the teams. You may switch with `=0` or `=1` in
chat (`ForceEvenTeams=0`). Teammates' bombs and bullets do not hurt each other,
and bots fight only the other team. `/v1/zones` reports `free_for_all: false`.
Team 0 is **Red** and team 1 **Blue**.

**Friendly bomb blasts.** With `friendly_bomb_blasts` on, as on 17th Parallel,
a bomb or mine still passes through teammates, but when it explodes on an
enemy its blast damages everyone in range, teammates included. A teammate
killed that way is a team kill: the killer gets no kill points, no bounty and
no win, and the victim takes no loss. The same goes for any kill of a
teammate, whatever the setting. Bullets and shrapnel never hurt teammates,
and an explosion against a wall damages nobody.

**Turf flags.** With `[Flag] CarryFlags=0` the map's flag tiles are turf
flags: flying over one claims it for your team at once (the server checks
authoritative positions: hull plus one pixel against the flag tile, as the
reference clients do), and it stays your team's colour, through deaths, until
the other team flies over it. 17th Parallel has 16: the original map's 12 and
one above and one below each goal. Flag ids follow the order of the flag tiles
in the `.lvl` file, as clients number them.

**Flag points.** Every `RewardDelay` (centiseconds) of `[Periodic]` and of
`[Territory]`, each member of a team holding flags who is in a ship and outside
a safe zone gets `flags held x RewardPoints` (a negative `RewardPoints` is also
multiplied by the players in ships), credited as flag points. At least
`RewardMinimumPlayers` players must be in ships, and a team needs
`RewardBaseFlags` flags. 17th Parallel pays 43 (`[Periodic]`) plus 240
(`[Territory]`) per flag every minute, so holding flags longer earns more.
Your team's payout shows as "Reward: N points".

**Soccer.** With `[Soccer] BallCount` above 0, one ball spawns within
`SpawnRadius` tiles (default 20) of `SpawnX`,`SpawnY` (default the map centre).
- **Pickup and carry:** flying over the ball picks it up. The Warp key (Insert)
  shoots it. With `AllowGuns=0` and `AllowBombs=0`, as in 17th Parallel, a
  carrier can only fly: the gun, bomb and mine keys throw the ball instead of
  firing, and so do Burst (with guns) and Repel and Thor (with bombs). Decoys
  still work. The server refuses those weapons from a carrier, human or bot.
  With either setting at 1 those keys fire as usual. A carried ball is thrown
  by itself after the ship's `SoccerThrowTime`.
- **Throw delay:** picking up the ball blocks a throw for the ship's bomb fire
  delay (`BombFireDelay`), as in the reference game. Firing during that time
  does nothing and is not queued. On 17th Parallel that is 10 seconds for the
  Weasel, whose ball throws itself at 12 seconds.
- **Name tags:** a carrier's name ends in "(Ball)", in red for an enemy and in
  team yellow for a teammate. Over your own name a countdown shows the seconds
  until the ball throws itself: grey while the pickup still blocks a throw,
  red once firing would throw it.
- **Goals:** `Mode=1` gives each team the goals on its own half. Team 0 scores
  in the east goals and team 1 in the west ones. On the radar and the full map
  your own goals are teammate yellow and the other team's are enemy grey-blue.
- **Scoring:** each goal is +1 to the scorer's team (`CapturePoints=0` counts
  goals plainly and the game never ends). A negative `Reward` pays that many flag
  points to each member of the scoring team. A goal a bot scores (by throwing
  the ball in, or dying with it in a goal) still counts for its team but pays
  nobody, and its announcement only names the team.
- **Display:** the score shows as "SCORE  Red: N  Blue: N" at the top left of
  the HUD, and drops to just below the player list while the list is open.
  The ball is a red dot on the radar and the full map, loose or carried,
  drawn over the ships so a carrier's own dot never hides it. A carried
  ball's updates include its carrier's position, refreshed about once a
  second, so the dot follows a carrier who is too far away to be sent.
- **Motion:** between the server's updates (every `SendTime`) the client
  moves a loose ball with the server's own physics, slowing by the thrower's
  `SoccerBallFriction` and bouncing off walls, closed doors and enemy bricks.

The ball spawns again at once after a goal. Per-ship pickup range, ball speed,
friction and throw time come from each ship's `SoccerBallProximity`,
`SoccerBallSpeed`, `SoccerBallFriction` and `SoccerThrowTime`.

**Bots play the ball.** The bot nearest a free ball on each team chases it; the
rest keep fighting. A bot carrying the ball follows a route map built when the
zone loads (costed to keep to the middle of corridors) to the goal its team
scores in. It shoots within 40 pixels of a goal, or from up to 320 pixels
when the throw would run straight into a goal tile past no wall or closed
door. It plans only through doors that stay open for the next half second,
since a door closing on a ship warps it away. A chaser that can't reach the
ball in a straight line, such as a ball left inside a goal's walls, follows
the route map of the goal nearest the ball, provided that goal is within
about 30 tiles of the ball along the route (a walled-in goal's route leads
to the team's other goals instead). Failing that it follows the hub route
below.

**Bots claim turf.** On each team about one bot in four (at least one), other
than the ball chaser and carrier, heads for the nearest turf flag its team
doesn't hold, each to a different flag. A bot keeps its flag until its team
holds it or the bot is needed for the ball, rather than switching whenever
another flag becomes nearer. Each flag has a route map over the
256 tiles around it, built when the zone loads (about half a megabyte each),
so these bots find their way into the mazes the flags sit in. The rest keep
fighting.

**Bots find their way out.** Team zones also build a hub route, leading from
anywhere on the map to the open floor nearest the centre. A bot whose target
is more than 480 pixels away and out of straight reach (a pilot, prize or flag
across the map) follows it until it is about twenty tiles of corridor from the
hub or nearer its target than the hub, instead of pushing against the nearest
wall. Route maps count a tile only where a ship fits: some 2x2 block of open
tiles contains it, and not where its only open blocks meet at diagonally
opposite corners, a pinch a hull can't get through. A bot steers straight at a
route waypoint only while its hull can reach it in a straight line; after
catching a corner or meeting a closed door it steers with wall avoidance,
which slides it free.

Carry-flag games (`[Objective]` with `Flags`) still need `enable_objectives`;
no shipped zone has one, and browser tests that need them use the `flag-test`
fixture zone in `tests/fixtures/zones/`.

## Audio

Sound effects are the original Continuum `.wa2` files (plain RIFF/WAVE) in
`assets/sound/`, compiled into the WASM client (`src/assets/load/sounds.rs`).
Your own sounds are not positional. Other players' and bots' sounds are: volume falls off linearly with distance from your ship (or the
spectator camera) and is silent beyond half the larger screen dimension. There
is no stereo panning (`src/spatial_audio.rs`).

| Sound files | Played for |
| --- | --- |
| `gun1`–`gun4` | Gun fire, by gun level |
| `bomb1`–`bomb4`, `ebomb1`–`ebomb4` | Bomb fire by level; EMP ships use `ebomb*`, also for mines |
| `mine1`–`mine4` | Mines, by level |
| `repel`, `decoy`, `burst`, `thor` | Those items |
| `rocket1`, `rocket2` | Rocket ignition, then a looping sustain until it ends |
| `thrust`, `rev` | Forward and reverse thrust, replayed on start, direction change and afterburner |
| `multion`, `multioff` | Multifire toggle |
| `stealth`, `cloak`, `xradar`, `antiwarp`, `off` | Status abilities on; `off` for any of them off |
| `prize` | Prize pickup |
| `explode0` | Bullet impact |
| `explode1` | Ship explosion |
| `explode2`, `ebombex` | Bomb or EMP bomb explosion |
| `bounce` | Bouncing projectiles and ships hitting walls at speed |
| `warppnt`, `warp` | Portal placement; warps |
| `wall` | Brick placement |
| `alarm` | Every 1.2 s while energy is below 25% |
| `bong1`–`bong26` | Chat sounds 1–26; LVZ `bong<N>` files override or extend them (N up to 255) |
| `victory`, `victoryl` | Chat sounds 102 (once) and 100/101 (start and stop a loop) |
| `goal` | Chat sound 104 |

`flag`, `ballbnc`, `catch` and `throw` play only in the offline sandbox.
`hum.wa2` and `arena-enter.wav` are not used, and entering a zone is silent.

## Chaos hidden solid tiles

Chaos's map uses solid tile ids that have no base-tile art, so they collide
like walls but are invisible. This is intended map geometry and matches
the reference game: base tiles are drawn only up to id 190, while 192–240 (except the
wormhole, 220) and 242–252 are solid; 241 is not solid, and bricks use 250
(`is_solid_tile` and `should_draw_base_tile` in `src/tile.rs`; the server
mirrors the solidity rule). A test,
`chaos_zone_contains_solid_tiles_without_base_art`, counts 486 cells of tile
242, 14,230 of 243 and 1,200 of 244 in `bdhadar.lvl`.

To tell this geometry from a collision bug, open the developer overlay
(`debug=31337`, then F9). It shades solid tiles that have no art in red.
