//! Team play for zones whose own settings ask for teams.
//!
//! A zone plays as teams when its arena.conf sets `[Team] DesiredTeams` to 2
//! or more (17th Parallel sets 2). Every other zone stays free-for-all, each
//! player on their own frequency, exactly as before. In a team zone:
//!
//! - Joining puts a player on the smaller team (frequencies `0..teams`), and
//!   players may move to another team (`=N`). Bots are split evenly.
//! - With `[Flag] CarryFlags=0` the map's flag tiles (170) are turf flags:
//!   the server claims one for a ship's team as soon as the ship overlaps it,
//!   and ownership stays with the team through deaths. Flag ids follow the
//!   order of the flag tiles in the `.lvl` file, as the client numbers them.
//! - `[Periodic]` and `[Territory]` pay every member of each team that holds
//!   flags, every `RewardDelay` centiseconds: `flags x RewardPoints` each
//!   (a negative `RewardPoints` is also multiplied by the players in ships,
//!   as ASSS's periodic module does). `RewardMinimumPlayers` players must be
//!   in ships, and a team needs `RewardBaseFlags` flags to qualify. Players
//!   in a safe zone or spectating are not paid. The award goes to flag
//!   points, and a `0x23` reward packet tells clients what each team got.

use crate::state::ServerState;

/// Most teams a zone may ask for. Soccer goal modes and score buckets cover
/// at most eight frequencies.
pub(crate) const MAX_TEAMS: u8 = 8;
pub(crate) const TURF_FLAG_UPDATE: u8 = 0x22;
pub(crate) const FLAG_REWARD: u8 = 0x23;
const NO_OWNER: u16 = u16::MAX;
const FLAG_TILE_ID: u8 = 170;
const TILE_SIZE: f32 = 16.0;

/// One timed flag payout (`[Periodic]` or `[Territory]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlagPayout {
    /// Centiseconds between payouts.
    pub(crate) delay_ticks: u32,
    pub(crate) min_players: u32,
    pub(crate) points: i32,
    /// Flags a team must hold to be paid; at least 1.
    pub(crate) base_flags: u32,
}

/// The team rules a zone's own files ask for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ZoneTeamRules {
    /// 0 for free-for-all, otherwise the number of teams (2..=8).
    pub(crate) teams: u8,
    /// Turf flags as map tile coordinates, in `.lvl` file order. Empty unless
    /// the zone plays teams with `CarryFlags=0`.
    pub(crate) turf_flags: Vec<(u16, u16)>,
    pub(crate) periodic: Option<FlagPayout>,
    pub(crate) territory: Option<FlagPayout>,
    /// Soccer goal tiles (172) of a team zone, for bots to aim at.
    pub(crate) goal_tiles: Vec<(u16, u16)>,
    /// Per team, every tile's route distance to a goal that team scores in
    /// (`u16::MAX` where unreachable). Built once when the zone loads so a
    /// bot carrying the ball can follow it downhill around the walls. Empty
    /// unless the zone plays soccer.
    pub(crate) goal_routes: Vec<RouteMap>,
    /// Per turf flag, in `turf_flags` order, route distances to that flag
    /// over the tiles within [`TURF_ROUTE_REACH`] of it, so a bot sent to
    /// claim it can find its way past the walls around it.
    pub(crate) turf_routes: Vec<RouteMap>,
    /// Route distances to the open tile nearest the map centre, where team
    /// zones' bases connect. A bot that can't fly straight at its target
    /// follows it out of a maze. Empty unless the zone plays teams.
    pub(crate) hub_route: RouteMap,
    /// `[Spectator] HideConcealed`: spectators may not follow a cloaked or
    /// stealthed player. Applies in any zone, team or not.
    pub(crate) spectator_hide_concealed: bool,
}

impl ZoneTeamRules {
    pub(crate) fn team_play(&self) -> bool {
        self.teams >= 2
    }
}

/// Settings read from arena.conf before the map is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TeamSettings {
    pub(crate) teams: u8,
    pub(crate) carry_flags: Option<i64>,
    /// `[Soccer] Mode` when the zone has a ball (`BallCount` > 0).
    pub(crate) soccer_mode: Option<u8>,
    pub(crate) periodic: Option<FlagPayout>,
    pub(crate) territory: Option<FlagPayout>,
    pub(crate) spectator_hide_concealed: bool,
}

impl TeamSettings {
    /// `tiles` is the zone's full tile grid, used to route bots to goals.
    pub(crate) fn into_rules(
        self,
        turf_flags: Vec<(u16, u16)>,
        goal_tiles: Vec<(u16, u16)>,
        tiles: &[u8],
    ) -> ZoneTeamRules {
        if self.teams < 2 {
            return ZoneTeamRules {
                spectator_hide_concealed: self.spectator_hide_concealed,
                ..ZoneTeamRules::default()
            };
        }
        let turf = self.carry_flags == Some(0);
        let mut rules = ZoneTeamRules {
            teams: self.teams,
            turf_flags: if turf { turf_flags } else { Vec::new() },
            periodic: self.periodic.filter(|_| turf),
            territory: self.territory.filter(|_| turf),
            goal_tiles,
            goal_routes: Vec::new(),
            turf_routes: Vec::new(),
            hub_route: RouteMap::default(),
            spectator_hide_concealed: self.spectator_hide_concealed,
        };
        if let Some(hub) = nearest_roomy_tile(tiles, (512, 512)) {
            rules.hub_route = goal_route_map(tiles, &[hub]);
        }
        rules.turf_routes = rules
            .turf_flags
            .iter()
            .map(|&flag| route_map_around(tiles, flag, TURF_ROUTE_REACH))
            .collect();
        if let Some(mode) = self.soccer_mode {
            rules.goal_routes = (0..u16::from(rules.teams))
                .map(|team| {
                    let goals = scoring_goal_centers(&rules, team, mode)
                        .into_iter()
                        .map(|(x, y)| ((x / TILE_SIZE) as u16, (y / TILE_SIZE) as u16))
                        .collect::<Vec<_>>();
                    goal_route_map(tiles, &goals)
                })
                .collect();
        }
        rules
    }
}

/// Flag tiles (170) in the order the `.lvl` file lists them, which is how
/// clients number turf flags.
pub(crate) fn flag_tiles_in_file_order(tile_records: &[u8]) -> Vec<(u16, u16)> {
    tiles_in_file_order(tile_records, FLAG_TILE_ID)
}

/// Every tile with id `tile_id`, in `.lvl` file order.
pub(crate) fn tiles_in_file_order(tile_records: &[u8], tile_id: u8) -> Vec<(u16, u16)> {
    tile_records
        .chunks_exact(4)
        .filter_map(|record| {
            let packed = u32::from_le_bytes([record[0], record[1], record[2], record[3]]);
            let x = (packed & 0x0fff) as u16;
            let y = ((packed >> 12) & 0x0fff) as u16;
            ((packed >> 24) as u8 == tile_id
                && usize::from(x) < crate::zone::MAP_TILES
                && usize::from(y) < crate::zone::MAP_TILES)
                .then_some((x, y))
        })
        .collect()
}

/// Live turf ownership and payout timers for the zone being played.
#[derive(Clone, Debug, Default)]
pub(crate) struct TurfState {
    zone_id: String,
    owners: Vec<u16>,
    next_periodic: Option<u32>,
    next_territory: Option<u32>,
}

impl TurfState {
    /// Owner frequency per flag, `u16::MAX` for nobody.
    pub(crate) fn owners(&self) -> &[u16] {
        &self.owners
    }

    fn sync_zone(&mut self, zone_id: &str, rules: &ZoneTeamRules) {
        if self.zone_id != zone_id || self.owners.len() != rules.turf_flags.len() {
            *self = Self {
                zone_id: zone_id.to_string(),
                owners: vec![NO_OWNER; rules.turf_flags.len()],
                ..Self::default()
            };
        }
    }
}

/// The team a joining or newly created player should be on: the team with
/// the fewest players in ships (humans and bots), lowest frequency on a tie.
pub(crate) fn balanced_team(state: &ServerState, exclude: u16, teams: u8) -> u16 {
    let mut counts = vec![0usize; usize::from(teams.clamp(1, MAX_TEAMS))];
    let mut count = |frequency: u16| {
        if let Some(slot) = counts.get_mut(usize::from(frequency)) {
            *slot += 1;
        }
    };
    for (&id, client) in &state.clients {
        if id != exclude && client.joined && client.player.ship < 8 {
            count(client.player.frequency);
        }
    }
    for bot in &state.bots {
        if bot.player.id != exclude && bot.player.ship < 8 {
            count(bot.player.frequency);
        }
    }
    counts
        .iter()
        .enumerate()
        .min_by_key(|&(frequency, &players)| (players, frequency))
        .map_or(0, |(frequency, _)| frequency as u16)
}

/// Centres (world pixels) of the goal tiles `frequency` scores in, under the
/// zone's soccer mode.
pub(crate) fn scoring_goal_centers(
    rules: &ZoneTeamRules,
    frequency: u16,
    soccer_mode: u8,
) -> Vec<(f32, f32)> {
    rules
        .goal_tiles
        .iter()
        .map(|&(x, y)| {
            (
                f32::from(x) * TILE_SIZE + TILE_SIZE / 2.0,
                f32::from(y) * TILE_SIZE + TILE_SIZE / 2.0,
            )
        })
        .filter(|&(x, y)| {
            crate::objectives::soccer_goal_counts_world(x as u16, y as u16, frequency, soccer_mode)
        })
        .collect()
}

const MAP_TILES: usize = 1024;

/// Whether a tile can be flown through for routing: not a wall. Doors count
/// as open, since they cycle open; the bot's own collision handles them.
fn route_passable(tiles: &[u8], x: i32, y: i32) -> bool {
    if !(0..MAP_TILES as i32).contains(&x) || !(0..MAP_TILES as i32).contains(&y) {
        return false;
    }
    let tile = tiles[y as usize * MAP_TILES + x as usize];
    (162..=169).contains(&tile) || !crate::zone::solid_tile(tile)
}

/// Whether a ship fits on a tile: some 2x2 block of passable tiles contains
/// it. A ship hull (about 14 pixels in radius) fits a two-tile gap, which is
/// how 17th Parallel's goal chambers are entered.
///
/// A pinch does not count: a tile whose only open 2x2 blocks touch it from
/// diagonally opposite corners joins two open areas at a single corner. A
/// hull clears that by a fraction of a pixel, so bots routed through it
/// stall against the walls.
fn route_roomy(tiles: &[u8], x: i32, y: i32) -> bool {
    if !route_passable(tiles, x, y) {
        return false;
    }
    let [up_left, up_right, down_left, down_right] =
        [(-1, -1), (0, -1), (-1, 0), (0, 0)].map(|(ox, oy)| {
            (0..=1).all(|dy| (0..=1).all(|dx| route_passable(tiles, x + ox + dx, y + oy + dy)))
        });
    let blocks = [up_left, up_right, down_left, down_right];
    let open = blocks.iter().filter(|&&open| open).count();
    let pinch = open == 2 && ((up_left && down_right) || (up_right && down_left));
    open > 0 && !pinch
}

/// Whether every tile within `reach` of `(x, y)` is passable.
fn route_clear_within(tiles: &[u8], x: i32, y: i32, reach: i32) -> bool {
    (-reach..=reach).all(|dy| (-reach..=reach).all(|dx| route_passable(tiles, x + dx, y + dy)))
}

/// Route distances (`u16::MAX` where unreachable) over a square of map
/// tiles: the whole map, or a window around one target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RouteMap {
    x0: i32,
    y0: i32,
    size: i32,
    distance: Vec<u16>,
}

impl RouteMap {
    /// The route distance at map tile `(x, y)`; `u16::MAX` off the window.
    pub(crate) fn at(&self, x: i32, y: i32) -> u16 {
        let (lx, ly) = (x - self.x0, y - self.y0);
        if (0..self.size).contains(&lx) && (0..self.size).contains(&ly) {
            self.distance[(ly * self.size + lx) as usize]
        } else {
            u16::MAX
        }
    }
}

/// The tile a ship fits on nearest `(x, y)`, searching outward ring by ring.
fn nearest_roomy_tile(tiles: &[u8], (x, y): (u16, u16)) -> Option<(u16, u16)> {
    if tiles.len() != MAP_TILES * MAP_TILES {
        return None;
    }
    let (x, y) = (i32::from(x), i32::from(y));
    (0..64).find_map(|ring: i32| {
        (-ring..=ring)
            .flat_map(|dy| (-ring..=ring).map(move |dx| (x + dx, y + dy)))
            .filter(|&(tx, ty)| (tx - x).abs().max((ty - y).abs()) == ring)
            .find(|&(tx, ty)| route_roomy(tiles, tx, ty))
            .map(|(tx, ty)| (tx as u16, ty as u16))
    })
}

/// How far, in tiles, a turf flag's route map reaches around it. Bots
/// farther out fly at the flag directly until they are within it. 17th
/// Parallel's flags sit in mazes whose routes wander up to about 240 tiles
/// from the flag; at this reach each map is about half a megabyte.
pub(crate) const TURF_ROUTE_REACH: i32 = 256;

/// Route costs from `goals` over the whole map; see [`route_map_in`].
pub(crate) fn goal_route_map(tiles: &[u8], goals: &[(u16, u16)]) -> RouteMap {
    route_map_in(tiles, 0, 0, MAP_TILES as i32, goals)
}

/// Route costs to `target` over the tiles within `reach` of it.
pub(crate) fn route_map_around(tiles: &[u8], target: (u16, u16), reach: i32) -> RouteMap {
    let x0 = (i32::from(target.0) - reach).max(0);
    let y0 = (i32::from(target.1) - reach).max(0);
    route_map_in(tiles, x0, y0, 2 * reach + 1, &[target])
}

/// Route costs from `goals` over tiles a ship fits on, within the square of
/// `size` tiles from `(x0, y0)`: a step onto a tile two clear tiles from any
/// wall costs 1, one clear tile 3, and a tight tile (a two-tile gap) 8.
/// Routes therefore keep to the middle of corridors, where a bot can steer,
/// and squeeze through tight gaps such as goal entrances only when they
/// must. Diagonal steps need both side tiles open. A goal tile itself counts
/// as reachable even when its mouth is narrow.
fn route_map_in(tiles: &[u8], x0: i32, y0: i32, size: i32, goals: &[(u16, u16)]) -> RouteMap {
    let size = size
        .min(MAP_TILES as i32 - x0)
        .min(MAP_TILES as i32 - y0)
        .max(0);
    let cells = (size * size) as usize;
    let mut map = RouteMap {
        x0,
        y0,
        size,
        distance: vec![u16::MAX; cells],
    };
    if tiles.len() != MAP_TILES * MAP_TILES {
        return map;
    }
    let local = |x: i32, y: i32| -> Option<usize> {
        let (lx, ly) = (x - x0, y - y0);
        ((0..size).contains(&lx) && (0..size).contains(&ly)).then(|| (ly * size + lx) as usize)
    };
    // 0: no ship fits; otherwise the cost of stepping onto the tile.
    let mut cost = vec![0u8; cells];
    for ly in 0..size {
        for lx in 0..size {
            let (x, y) = (x0 + lx, y0 + ly);
            cost[(ly * size + lx) as usize] = if !route_roomy(tiles, x, y) {
                0
            } else if route_clear_within(tiles, x, y, 2) {
                1
            } else if route_clear_within(tiles, x, y, 1) {
                3
            } else {
                8
            };
        }
    }
    let distance = &mut map.distance;
    let mut frontier = std::collections::BinaryHeap::new();
    for &(x, y) in goals {
        if let Some(index) = local(i32::from(x), i32::from(y)) {
            if distance[index] == u16::MAX {
                distance[index] = 0;
                cost[index] = cost[index].max(1);
                frontier.push(std::cmp::Reverse((0u16, index as u32)));
            }
        }
    }
    let open = |cost: &[u8], x: i32, y: i32| local(x, y).is_some_and(|index| cost[index] > 0);
    while let Some(std::cmp::Reverse((here, index))) = frontier.pop() {
        let index = index as usize;
        if here > distance[index] {
            continue;
        }
        let (x, y) = (x0 + index as i32 % size, y0 + index as i32 / size);
        for (dx, dy) in [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let (nx, ny) = (x + dx, y + dy);
            if !open(&cost, nx, ny) {
                continue;
            }
            if dx != 0 && dy != 0 && !(open(&cost, x + dx, y) && open(&cost, x, y + dy)) {
                continue;
            }
            let Some(next) = local(nx, ny) else {
                continue;
            };
            let step = u16::from(cost[next]) + u16::from(dx != 0 && dy != 0);
            let total = here.saturating_add(step).min(u16::MAX - 1);
            if total < distance[next] {
                distance[next] = total;
                frontier.push(std::cmp::Reverse((total, next as u32)));
            }
        }
    }
    map
}

/// The next `lookahead` route points (tile centres, world pixels) from
/// `(x, y)` toward the team's goals, nearest first; `None` when the route map
/// has no way from here.
pub(crate) fn goal_route_path(
    route: &RouteMap,
    x: f32,
    y: f32,
    lookahead: usize,
) -> Option<Vec<(f32, f32)>> {
    let at = |x: i32, y: i32| route.at(x, y);
    let mut tile = (
        (x / TILE_SIZE).floor() as i32,
        (y / TILE_SIZE).floor() as i32,
    );
    // A hull pressed against a wall can sit on an unroomy tile; start from the
    // best tile around it.
    if at(tile.0, tile.1) == u16::MAX {
        tile = (-2..=2)
            .flat_map(|dy| (-2..=2).map(move |dx| (tile.0 + dx, tile.1 + dy)))
            .filter(|&(tx, ty)| at(tx, ty) != u16::MAX)
            .min_by_key(|&(tx, ty)| at(tx, ty))?;
    }
    // A tile centre, moved half a tile toward the open side where a wall
    // presses on one side only. In a two-tile gap that puts the point on the
    // gap's centre line, the only line a ship's hull fits along.
    let center = |tile: (i32, i32)| {
        let open = |x: i32, y: i32| at(x, y) != u16::MAX;
        let shift = |before: bool, after: bool| match (before, after) {
            (false, true) => TILE_SIZE / 2.0,
            (true, false) => -TILE_SIZE / 2.0,
            _ => 0.0,
        };
        (
            tile.0 as f32 * TILE_SIZE
                + TILE_SIZE / 2.0
                + shift(open(tile.0 - 1, tile.1), open(tile.0 + 1, tile.1)),
            tile.1 as f32 * TILE_SIZE
                + TILE_SIZE / 2.0
                + shift(open(tile.0, tile.1 - 1), open(tile.0, tile.1 + 1)),
        )
    };
    let mut path = vec![center(tile)];
    for _ in 0..lookahead {
        let here = at(tile.0, tile.1);
        if here == 0 {
            break;
        }
        let next = [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ]
        .into_iter()
        .map(|(dx, dy)| (tile.0 + dx, tile.1 + dy))
        .filter(|&(tx, ty)| at(tx, ty) < here)
        .min_by_key(|&(tx, ty)| at(tx, ty));
        match next {
            Some(next) => {
                tile = next;
                path.push(center(tile));
            }
            None => break,
        }
    }
    Some(path)
}

/// How far a carrying bot will shoot at a goal it has a clear line to.
pub(crate) const BOT_SHOT_RANGE: f32 = 320.0;

/// Whether a bot carrying the ball should shoot. In team soccer: within 40
/// pixels of a goal its team scores in, or within [`BOT_SHOT_RANGE`] when the
/// throw (`aim`, the ball's direction of travel) runs straight into such a
/// goal past no wall or closed door. Anywhere else it throws at once.
pub(crate) fn bot_should_shoot_ball(
    state: &ServerState,
    frequency: u16,
    (x, y): (f32, f32),
    aim: (f32, f32),
    door_seeds: &[u8],
) -> bool {
    const SHOOT_DISTANCE: f32 = 40.0;
    // How far the goal tile's centre may sit beside the ball's line: well
    // inside the tile, since the ball drifts and an edge tile has no
    // neighbour to catch a near miss.
    const AIM_TOLERANCE: f32 = 6.0;
    let crate::objectives::ServerPowerballProfile::Enabled(profile) =
        &state.objectives.profile().powerballs
    else {
        return true;
    };
    let map = state.zone_map();
    let rules = &map.team_rules;
    if !rules.team_play() {
        return true;
    }
    let aim_length = aim.0.hypot(aim.1);
    scoring_goal_centers(rules, frequency, profile.policy.soccer_mode)
        .iter()
        .any(|&(gx, gy)| {
            let (dx, dy) = (gx - x, gy - y);
            let distance = dx.hypot(dy);
            if distance <= SHOOT_DISTANCE {
                return true;
            }
            if distance > BOT_SHOT_RANGE || aim_length < 1.0 {
                return false;
            }
            let (ux, uy) = (aim.0 / aim_length, aim.1 / aim_length);
            let along = dx * ux + dy * uy;
            let beside = (dx * uy - dy * ux).abs();
            along > 0.0
                && beside <= AIM_TOLERANCE
                && ball_line_is_clear(map, door_seeds, (x, y), (gx, gy))
        })
}

/// Whether the ball can travel from `from` to `to` without touching a wall or
/// a closed door, sampled every 4 pixels.
pub(crate) fn ball_line_is_clear(
    map: &crate::zone::ZoneMap,
    door_seeds: &[u8],
    from: (f32, f32),
    to: (f32, f32),
) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = (dx.hypot(dy) / 4.0).ceil().max(1.0) as u32;
    (0..=steps).all(|step| {
        let t = step as f32 / steps as f32;
        let (px, py) = (from.0 + dx * t, from.1 + dy * t);
        if px < 0.0 || py < 0.0 {
            return false;
        }
        let tile = crate::zone::tile_at_world(map, px as u16, py as u16);
        !crate::zone::position_blocking_tile_for_door_seeds(tile, door_seeds)
    })
}

/// Whether a player may ask for `frequency` in the zone being played.
pub(crate) fn frequency_change_allowed(state: &ServerState, frequency: u16) -> bool {
    let rules = &state.zone_map().team_rules;
    if rules.team_play() {
        return frequency < u16::from(rules.teams);
    }
    !state.config.free_for_all
}

/// Whether the zone being played is free-for-all, for `/v1/zones`.
pub(crate) fn zone_free_for_all(state: &ServerState) -> bool {
    state.config.free_for_all && !state.zone_map().team_rules.team_play()
}

/// `0x22`: every turf flag's owner, `0xffff` for none.
pub(crate) fn turf_flag_update_packet(owners: &[u16]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(1 + owners.len() * 2);
    packet.push(TURF_FLAG_UPDATE);
    for owner in owners {
        packet.extend(owner.to_le_bytes());
    }
    packet
}

/// `0x23`: the points each listed team's members received.
pub(crate) fn flag_reward_packet(grants: &[(u16, u16)]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(1 + grants.len() * 4);
    packet.push(FLAG_REWARD);
    for (team, points) in grants {
        packet.extend(team.to_le_bytes());
        packet.extend(points.to_le_bytes());
    }
    packet
}

/// The turf packets a joining player needs: current ownership.
pub(crate) fn turf_join_packets(state: &mut ServerState) -> Vec<Vec<u8>> {
    let map = state.zone_map();
    if map.team_rules.turf_flags.is_empty() {
        return Vec::new();
    }
    let zone_id = state.config.default_zone.clone();
    state.turf.sync_zone(&zone_id, &map.team_rules);
    vec![turf_flag_update_packet(state.turf.owners())]
}

/// A player or bot that can claim flags and be paid this tick.
#[derive(Clone, Copy, Debug)]
struct TurfPlayer {
    id: u16,
    frequency: u16,
    x: f32,
    y: f32,
    radius: f32,
    safe: bool,
    is_bot: bool,
}

fn turf_players(state: &ServerState) -> Vec<TurfPlayer> {
    let mut players = Vec::new();
    for &id in state.clients.keys() {
        let Some(player) = crate::objectives::objective_player(state, id) else {
            continue;
        };
        if !player.alive || player.ship >= 8 || player.attached {
            continue;
        }
        players.push(TurfPlayer {
            id,
            frequency: player.frequency,
            x: player.exact_position_x,
            y: player.exact_position_y,
            radius: crate::arena_settings::arena_ship_radius_pixels(player.ship),
            safe: player.safe,
            is_bot: false,
        });
    }
    for bot in &state.bots {
        if !bot.alive() || bot.player.ship >= 8 {
            continue;
        }
        players.push(TurfPlayer {
            id: bot.player.id,
            frequency: bot.player.frequency,
            x: bot.x,
            y: bot.y,
            radius: crate::arena_settings::arena_ship_radius_pixels(bot.player.ship),
            safe: crate::zone::world_position_in_safe_tile_for_map(
                state.zone_map(),
                bot.x.round().clamp(0.0, f32::from(u16::MAX)) as u16,
                bot.y.round().clamp(0.0, f32::from(u16::MAX)) as u16,
            ),
            is_bot: true,
        });
    }
    players.sort_by_key(|player| player.id);
    players
}

/// Whether a ship at `(x, y)` with `radius` overlaps the flag tile. The
/// flag's box is its tile; the ship's is its radius plus one pixel, as the
/// reference clients test.
fn touches_flag(x: f32, y: f32, radius: f32, tile: (u16, u16)) -> bool {
    let left = f32::from(tile.0) * TILE_SIZE;
    let top = f32::from(tile.1) * TILE_SIZE;
    let reach = radius + 1.0;
    x + reach > left
        && x - reach < left + TILE_SIZE
        && y + reach > top
        && y - reach < top + TILE_SIZE
}

/// Points each member of a team holding `flags` flags receives.
pub(crate) fn payout_points(payout: FlagPayout, flags: u32, players_in_ships: u32) -> i64 {
    if payout.points > 0 {
        i64::from(flags) * i64::from(payout.points)
    } else {
        i64::from(flags) * -i64::from(payout.points) * i64::from(players_in_ships)
    }
}

/// Claims and payouts for this tick. Returns the packets to broadcast,
/// reliably, to every joined player.
pub(crate) fn step_turf_for_server_tick(state: &mut ServerState, server_tick: u32) -> Vec<Vec<u8>> {
    step_turf_with_rules(state, &state.zone_map().team_rules, server_tick)
}

pub(crate) fn step_turf_with_rules(
    state: &mut ServerState,
    rules: &ZoneTeamRules,
    server_tick: u32,
) -> Vec<Vec<u8>> {
    if rules.turf_flags.is_empty() {
        return Vec::new();
    }
    let zone_id = state.config.default_zone.clone();
    state.turf.sync_zone(&zone_id, rules);
    let players = turf_players(state);
    let mut packets = Vec::new();

    // Claims: a ship takes every flag it overlaps that its team does not own.
    // Lowest player id wins when ships of two teams touch one flag at once.
    let mut changed = false;
    for (flag_id, &tile) in rules.turf_flags.iter().enumerate() {
        let claimant = players.iter().find(|player| {
            player.frequency < u16::from(rules.teams)
                && state.turf.owners[flag_id] != player.frequency
                && touches_flag(player.x, player.y, player.radius, tile)
        });
        if let Some(player) = claimant {
            state.turf.owners[flag_id] = player.frequency;
            changed = true;
            packets.push(crate::objectives::flag_claim_packet(
                flag_id as u16,
                player.id,
            ));
            tracing::info!(
                flag_id,
                player_id = player.id,
                frequency = player.frequency,
                bot = player.is_bot,
                "turf flag claimed"
            );
        }
    }
    if changed {
        packets.push(turf_flag_update_packet(state.turf.owners()));
    }

    // Payouts.
    let players_in_ships = players.len() as u32;
    let mut awards = Vec::new();
    for (payout, next) in [
        (rules.periodic, &mut state.turf.next_periodic),
        (rules.territory, &mut state.turf.next_territory),
    ] {
        let Some(payout) = payout.filter(|payout| payout.delay_ticks > 0) else {
            continue;
        };
        let due = *next.get_or_insert(server_tick.wrapping_add(payout.delay_ticks));
        if !crate::continuum::continuum_tick_reached(server_tick, due) {
            continue;
        }
        *next = Some(server_tick.wrapping_add(payout.delay_ticks));
        if players_in_ships < payout.min_players {
            continue;
        }
        let mut grants = Vec::new();
        for team in 0..u16::from(rules.teams) {
            let flags = state
                .turf
                .owners
                .iter()
                .filter(|&&owner| owner == team)
                .count() as u32;
            if flags == 0 || flags < payout.base_flags.max(1) {
                continue;
            }
            let points = payout_points(payout, flags, players_in_ships);
            grants.push((team, points.clamp(0, i64::from(u16::MAX)) as u16));
            for player in players
                .iter()
                .filter(|player| player.frequency == team && !player.safe)
            {
                awards.push(crate::objectives::ObjectiveAward {
                    player_id: player.id,
                    points,
                });
            }
        }
        if !grants.is_empty() {
            packets.push(flag_reward_packet(&grants));
        }
    }
    if !awards.is_empty() {
        let mutation = crate::objectives::ObjectiveMutation {
            awards,
            ..Default::default()
        };
        packets.extend(crate::objectives::mutation_packets(
            state,
            &mutation,
            server_tick,
            0,
        ));
    }
    packets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payouts_follow_the_asss_periodic_formula() {
        let periodic = FlagPayout {
            delay_ticks: 6000,
            min_players: 2,
            points: 43,
            base_flags: 1,
        };
        assert_eq!(payout_points(periodic, 3, 10), 129);
        let scaled = FlagPayout {
            points: -5,
            ..periodic
        };
        assert_eq!(payout_points(scaled, 3, 10), 150);
    }

    #[test]
    fn flag_touch_uses_the_ship_radius_plus_one_pixel() {
        // Tile (10, 10) spans 160..176.
        assert!(touches_flag(168.0, 168.0, 14.0, (10, 10)));
        assert!(touches_flag(176.0 + 14.0, 168.0, 14.0, (10, 10)));
        assert!(!touches_flag(176.0 + 15.0, 168.0, 14.0, (10, 10)));
        assert!(!touches_flag(168.0, 160.0 - 15.0, 14.0, (10, 10)));
    }

    #[test]
    fn free_for_all_settings_make_no_team_rules() {
        let settings = TeamSettings {
            teams: 1,
            carry_flags: Some(0),
            ..Default::default()
        };
        assert_eq!(
            settings.into_rules(vec![(1, 1)], vec![], &[]),
            ZoneTeamRules::default()
        );
        let carry = TeamSettings {
            teams: 2,
            carry_flags: Some(1),
            periodic: Some(FlagPayout::default()),
            ..Default::default()
        };
        let rules = carry.into_rules(vec![(1, 1)], vec![], &[]);
        assert!(rules.team_play());
        assert!(rules.turf_flags.is_empty() && rules.periodic.is_none());
    }

    #[test]
    fn file_order_is_kept_for_flag_ids() {
        let record = |x: u32, y: u32, id: u32| (x | (y << 12) | (id << 24)).to_le_bytes();
        let mut records = Vec::new();
        records.extend(record(900, 10, 170));
        records.extend(record(5, 5, 1));
        records.extend(record(3, 800, 170));
        assert_eq!(
            flag_tiles_in_file_order(&records),
            vec![(900, 10), (3, 800)]
        );
    }

    #[test]
    fn goal_routes_lead_around_a_wall() {
        // A wall at x = 520 from y = 0 to 540 forces the route south of it.
        let mut tiles = vec![0u8; MAP_TILES * MAP_TILES];
        for y in 0..=540 {
            tiles[y * MAP_TILES + 520] = 1;
        }
        let route = goal_route_map(&tiles, &[(530, 500)]);
        assert_eq!(route.at(530, 500), 0);
        assert_eq!(route.at(520, 500), u16::MAX, "walls are unreachable");
        // From west of the wall the first steps head south, toward its end.
        let start = (510.0 * 16.0 + 8.0, 500.0 * 16.0 + 8.0);
        let (_, wy) = *goal_route_path(&route, start.0, start.1, 6)
            .unwrap()
            .last()
            .unwrap();
        assert!(wy > start.1, "the route goes around the wall's south end");
        // Following waypoints reaches the goal.
        let mut point = start;
        for _ in 0..200 {
            point = *goal_route_path(&route, point.0, point.1, 6)
                .unwrap()
                .last()
                .unwrap();
        }
        assert_eq!(
            ((point.0 / 16.0) as usize, (point.1 / 16.0) as usize),
            (530, 500)
        );
    }

    #[test]
    fn a_route_window_leads_into_a_walled_room_and_ends_at_its_edge() {
        // A closed room around the target at (530, 500) with its only
        // opening, two tiles wide, on the south side.
        let mut tiles = vec![0u8; MAP_TILES * MAP_TILES];
        for x in 520..=540 {
            tiles[490 * MAP_TILES + x] = 1;
            if !(529..=530).contains(&x) {
                tiles[510 * MAP_TILES + x] = 1;
            }
        }
        for y in 490..=510 {
            tiles[y * MAP_TILES + 520] = 1;
            tiles[y * MAP_TILES + 540] = 1;
        }
        let route = route_map_around(&tiles, (530, 500), 40);
        assert_eq!(route.at(530, 500), 0);
        assert_eq!(route.at(520, 500), u16::MAX, "walls are unreachable");
        assert_eq!(route.at(450, 500), u16::MAX, "outside the window");
        // From west of the room, following waypoints reaches the target by
        // the south opening.
        let mut point = (505.0 * 16.0 + 8.0, 495.0 * 16.0 + 8.0);
        let mut went_south = false;
        for _ in 0..200 {
            point = *goal_route_path(&route, point.0, point.1, 6)
                .unwrap()
                .last()
                .unwrap();
            went_south |= point.1 > 510.0 * 16.0;
        }
        assert!(went_south);
        assert_eq!(
            ((point.0 / 16.0) as usize, (point.1 / 16.0) as usize),
            (530, 500)
        );
    }

    #[test]
    fn a_diagonal_pinch_is_not_roomy() {
        // Solid tiles up-right and down-left of (100, 100) leave it open
        // 2x2 blocks only up-left and down-right: a hull crossing it from
        // one to the other squeezes between two corners.
        let mut tiles = vec![0u8; MAP_TILES * MAP_TILES];
        tiles[99 * MAP_TILES + 101] = 1;
        tiles[101 * MAP_TILES + 99] = 1;
        assert!(!route_roomy(&tiles, 100, 100));
        assert!(route_roomy(&tiles, 99, 99));
        assert!(route_roomy(&tiles, 101, 101));
        // Open a third block and it is ordinary floor again.
        tiles[99 * MAP_TILES + 101] = 0;
        assert!(route_roomy(&tiles, 100, 100));
        // A tile with a single open block, like the corner of a room, still
        // counts.
        let mut corner = vec![0u8; MAP_TILES * MAP_TILES];
        for offset in 0..3 {
            corner[(99 + offset) * MAP_TILES + 101] = 1;
            corner[101 * MAP_TILES + 99 + offset] = 1;
        }
        assert!(route_roomy(&corner, 100, 100));
    }

    #[test]
    fn team_zones_route_back_to_the_open_middle() {
        let settings = TeamSettings {
            teams: 2,
            ..Default::default()
        };
        let mut tiles = vec![0u8; MAP_TILES * MAP_TILES];
        // A wall across the map with one gap; the middle is open.
        for x in 0..MAP_TILES {
            if !(600..=603).contains(&x) {
                tiles[400 * MAP_TILES + x] = 1;
            }
        }
        let rules = settings.into_rules(vec![], vec![], &tiles);
        assert_eq!(rules.hub_route.at(512, 512), 0);
        assert!(rules.hub_route.at(512, 300) != u16::MAX);
        assert!(
            rules.hub_route.at(512, 300) > rules.hub_route.at(601, 300),
            "the way out goes round by the gap"
        );
        let free_for_all = TeamSettings {
            teams: 1,
            ..Default::default()
        };
        assert_eq!(
            free_for_all
                .into_rules(vec![], vec![], &tiles)
                .hub_route
                .at(512, 512),
            u16::MAX
        );
    }

    #[test]
    fn packets_carry_owners_and_grants_little_endian() {
        assert_eq!(
            turf_flag_update_packet(&[1, NO_OWNER]),
            vec![0x22, 1, 0, 0xff, 0xff]
        );
        assert_eq!(
            flag_reward_packet(&[(1, 300)]),
            vec![0x23, 1, 0, 0x2c, 0x01]
        );
    }
}
