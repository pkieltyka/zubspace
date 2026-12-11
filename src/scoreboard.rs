use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::{BotShip, NetworkWorld, PLAYER_BANNER_BYTES};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ScoreboardRow {
    Frequency(ScoreboardFrequencyRow),
    Player(ScoreboardEntry),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScoreboardFrequencyRow {
    pub(crate) frequency: Option<u16>,
    pub(crate) players: usize,
    pub(crate) kills: u32,
    pub(crate) assists: u32,
    pub(crate) deaths: u32,
    pub(crate) flag_points: u32,
    pub(crate) ball_goals: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScoreboardEntry {
    /// Authoritative network roster identity. Offline/local-only rows have no
    /// network player id.
    pub(crate) player_id: Option<u16>,
    pub(crate) name: String,
    pub(crate) frequency: Option<u16>,
    pub(crate) ship_type: usize,
    pub(crate) kills: u32,
    pub(crate) kill_points: u32,
    pub(crate) assists: u32,
    pub(crate) deaths: u32,
    pub(crate) bounty: u32,
    pub(crate) flag_goals: u32,
    pub(crate) ball_goals: u32,
    pub(crate) energy: f32,
    pub(crate) banner: Option<[u8; PLAYER_BANNER_BYTES]>,
    pub(crate) active: bool,
    pub(crate) local: bool,
    /// In spectator mode (ship 8) rather than a ship, alive or dead.
    pub(crate) spectator: bool,
    /// A bot rather than a person.
    pub(crate) bot: bool,
}

impl ScoreboardEntry {
    pub(crate) fn total_score(&self) -> u64 {
        u64::from(self.kill_points) + u64::from(self.flag_goals)
    }

    pub(crate) fn average_bounty(&self) -> f64 {
        if self.kills == 0 {
            0.0
        } else {
            f64::from(self.kill_points) / f64::from(self.kills)
        }
    }

    pub(crate) fn rating(&self) -> u32 {
        let points = i64::from(self.kill_points);
        let balance = i64::from(self.kills) - i64::from(self.deaths);
        (((points + balance * 10) * 10) / (i64::from(self.kills) + 100))
            .clamp(0, i64::from(u32::MAX)) as u32
    }

    fn compare(left: &Self, right: &Self) -> Ordering {
        right
            .kills
            .cmp(&left.kills)
            .then_with(|| left.deaths.cmp(&right.deaths))
            .then_with(|| right.local.cmp(&left.local))
            .then_with(|| left.name.cmp(&right.name))
    }
}

pub(crate) fn scoreboard_entries(
    local_player_name: &str,
    player_kills: u32,
    player_deaths: u32,
    player_bounty: u32,
    player_flag_goals: u32,
    player_ball_goals: u32,
    player_ship_type: usize,
    player_energy: f32,
    bots: &[BotShip],
    network_world: &NetworkWorld,
) -> Vec<ScoreboardEntry> {
    let mut rows = Vec::with_capacity(bots.len() + network_world.players.len() + 1);
    let local_player_name = network_world
        .viewer_player_id()
        .and_then(|player_id| network_world.players.get(&player_id))
        .map(|player| player.name.as_str())
        .unwrap_or(local_player_name);
    let local_network_stats = network_world
        .viewer_player_id()
        .and_then(|player_id| network_world.players.get(&player_id));
    rows.push(ScoreboardEntry {
        player_id: network_world.viewer_player_id(),
        name: local_player_name.to_string(),
        frequency: local_network_stats
            .map(|player| player.frequency)
            .or(Some(0)),
        ship_type: player_ship_type,
        kills: local_network_stats
            .map(|player| player.wins as u32)
            .unwrap_or(player_kills),
        kill_points: local_network_stats
            .map(|player| player.kill_points)
            .unwrap_or(0),
        assists: local_network_stats
            .map(|player| player.assists)
            .unwrap_or(0),
        deaths: local_network_stats
            .map(|player| player.losses as u32)
            .unwrap_or(player_deaths),
        bounty: player_bounty,
        flag_goals: local_network_stats
            .map(|player| player.flag_points)
            .unwrap_or(player_flag_goals),
        ball_goals: player_ball_goals,
        energy: player_energy,
        banner: network_world.personal_banner,
        active: true,
        local: true,
        spectator: local_network_stats.is_some_and(|player| player.ship >= 8),
        bot: false,
    });

    for bot in bots {
        rows.push(ScoreboardEntry {
            player_id: None,
            name: format!("Bot {}", bot.id + 1),
            frequency: None,
            ship_type: bot.ship_type,
            kills: bot.kills,
            kill_points: 0,
            assists: 0,
            deaths: bot.deaths,
            bounty: bot.bounty,
            flag_goals: bot.flag_goals,
            ball_goals: bot.ball_goals,
            energy: bot.energy,
            banner: None,
            active: bot.respawn_timer <= 0.0,
            local: false,
            spectator: false,
            bot: true,
        });
    }

    for player in network_world.players.values() {
        if Some(player.player_id) == network_world.viewer_player_id() {
            continue;
        }
        rows.push(ScoreboardEntry {
            player_id: Some(player.player_id),
            name: player.name.clone(),
            frequency: Some(player.frequency),
            ship_type: player.ship.min(7) as usize,
            kills: player.wins as u32,
            kill_points: player.kill_points,
            assists: player.assists,
            deaths: player.losses as u32,
            bounty: player.bounty as u32,
            flag_goals: player.flag_points,
            ball_goals: 0,
            energy: player.energy.unwrap_or(0.0),
            banner: player.banner,
            active: player.ship < 8 && player.position.is_some(),
            local: false,
            spectator: player.ship >= 8,
            bot: crate::is_server_bot_id(player.player_id),
        });
    }

    rows.sort_by(ScoreboardEntry::compare);
    rows
}

pub(crate) fn scoreboard_rows(
    local_player_name: &str,
    player_kills: u32,
    player_deaths: u32,
    player_bounty: u32,
    player_flag_goals: u32,
    player_ball_goals: u32,
    player_ship_type: usize,
    player_energy: f32,
    bots: &[BotShip],
    network_world: &NetworkWorld,
) -> Vec<ScoreboardRow> {
    let entries = scoreboard_entries(
        local_player_name,
        player_kills,
        player_deaths,
        player_bounty,
        player_flag_goals,
        player_ball_goals,
        player_ship_type,
        player_energy,
        bots,
        network_world,
    );
    grouped_scoreboard_rows(entries, &network_world.soccer_scores)
}

fn grouped_scoreboard_rows(
    entries: Vec<ScoreboardEntry>,
    soccer_scores: &BTreeMap<u16, u32>,
) -> Vec<ScoreboardRow> {
    let mut groups: BTreeMap<Option<u16>, Vec<ScoreboardEntry>> = BTreeMap::new();
    for entry in entries {
        groups.entry(entry.frequency).or_default().push(entry);
    }

    let mut rows = Vec::new();
    for (frequency, mut entries) in groups {
        entries.sort_by(ScoreboardEntry::compare);
        rows.push(ScoreboardRow::Frequency(ScoreboardFrequencyRow {
            frequency,
            players: entries.len(),
            kills: entries.iter().map(|entry| entry.kills).sum(),
            assists: entries.iter().map(|entry| entry.assists).sum(),
            deaths: entries.iter().map(|entry| entry.deaths).sum(),
            flag_points: entries.iter().map(|entry| entry.flag_goals).sum(),
            ball_goals: frequency
                .and_then(|frequency| soccer_scores.get(&frequency).copied())
                .unwrap_or_else(|| entries.iter().map(|entry| entry.ball_goals).sum()),
        }));
        rows.extend(entries.into_iter().map(ScoreboardRow::Player));
    }
    rows
}

/// One line of the player list: a team's header or a player.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PlayerListLine {
    /// The header above a team, as the reference game's Team Sort draws it:
    /// the team's frequency (`None` for the spectators' group) and how many
    /// players it lists.
    Team {
        frequency: Option<u16>,
        players: usize,
    },
    Player(ScoreboardEntry),
}

impl PlayerListLine {
    pub(crate) fn player_id(&self) -> Option<u16> {
        match self {
            Self::Player(entry) => entry.player_id,
            Self::Team { .. } => None,
        }
    }

    pub(crate) fn entry(&self) -> Option<&ScoreboardEntry> {
        match self {
            Self::Player(entry) => Some(entry),
            Self::Team { .. } => None,
        }
    }
}

/// Lays out the player list. When players share a frequency (team play), it
/// groups them under team headers as the reference game's Team Sort does: the
/// viewer's own team first, then the other teams by frequency, then the
/// spectators. Each group keeps the order of `entries`. When no two players
/// share a frequency (free-for-all), the list stays a flat list of players.
pub(crate) fn player_list_lines(entries: Vec<ScoreboardEntry>) -> Vec<PlayerListLine> {
    let mut team_sizes: BTreeMap<u16, usize> = BTreeMap::new();
    for frequency in entries
        .iter()
        .filter(|entry| !entry.spectator)
        .filter_map(|entry| entry.frequency)
    {
        *team_sizes.entry(frequency).or_default() += 1;
    }
    if !team_sizes.values().any(|&players| players > 1) {
        return entries.into_iter().map(PlayerListLine::Player).collect();
    }
    let own_team = entries
        .iter()
        .find(|entry| entry.local && !entry.spectator)
        .and_then(|entry| entry.frequency);
    // Sort key: own team, other teams by frequency, players with no
    // frequency (offline bots), then spectators.
    let group = |entry: &ScoreboardEntry| -> (u8, u16) {
        match (entry.spectator, entry.frequency) {
            (true, _) => (3, 0),
            (false, Some(frequency)) if Some(frequency) == own_team => (0, frequency),
            (false, Some(frequency)) => (1, frequency),
            (false, None) => (2, 0),
        }
    };
    let mut entries = entries;
    entries.sort_by_key(|entry| group(entry));
    let mut lines = Vec::with_capacity(entries.len() + team_sizes.len() + 1);
    let mut start = 0;
    while start < entries.len() {
        let key = group(&entries[start]);
        let end = entries[start..]
            .iter()
            .position(|entry| group(entry) != key)
            .map_or(entries.len(), |offset| start + offset);
        lines.push(PlayerListLine::Team {
            frequency: if entries[start].spectator {
                None
            } else {
                entries[start].frequency
            },
            players: end - start,
        });
        lines.extend(
            entries[start..end]
                .iter()
                .cloned()
                .map(PlayerListLine::Player),
        );
        start = end;
    }
    lines
}

/// Current playing roster only; score ties resolve to the lowest player ID.
/// Death/respawn does not remove a player from contention, but spectating or
/// leaving the arena does. Sum in u64 to preserve the full wire score range.
pub(crate) fn arena_score_leader(
    players: impl IntoIterator<Item = (u16, u8, u32, u32)>,
) -> Option<u16> {
    players
        .into_iter()
        .filter(|(_, ship, _, _)| *ship < 8)
        .max_by(|a, b| {
            (u64::from(a.2) + u64::from(a.3))
                .cmp(&(u64::from(b.2) + u64::from(b.3)))
                .then_with(|| b.0.cmp(&a.0))
        })
        .map(|player| player.0)
}

#[cfg(test)]
mod leader_tests {
    use super::arena_score_leader;

    #[test]
    fn leader_uses_current_playing_roster_scores_including_bots() {
        let roster = [(1, 0, 100, 0), (768, 4, 90, 30), (2, 8, 9999, 9999)];
        assert_eq!(arena_score_leader(roster), Some(768));
        assert_eq!(
            arena_score_leader([roster[0], roster[2]]),
            Some(1),
            "leaving promotes the next player"
        );
        assert_eq!(
            arena_score_leader([(1, 0, 130, 0), roster[1]]),
            Some(1),
            "score updates transfer the badge"
        );
        assert_eq!(
            arena_score_leader([(1, 8, 130, 0), roster[1]]),
            Some(768),
            "spectators cannot lead"
        );
        assert_eq!(arena_score_leader([]), None);
        assert_eq!(arena_score_leader([roster[2]]), None);
    }

    #[test]
    fn leader_ties_ignore_roster_order_and_handle_full_score_range() {
        assert_eq!(arena_score_leader([(8, 0, 0, 0), (2, 7, 0, 0)]), Some(2));
        assert_eq!(arena_score_leader([(2, 7, 0, 0), (8, 0, 0, 0)]), Some(2));
        assert_eq!(
            arena_score_leader([(2, 0, u32::MAX, 0), (8, 0, u32::MAX, 1)]),
            Some(8)
        );
    }
}

#[cfg(test)]
mod player_list_line_tests {
    use super::{PlayerListLine, ScoreboardEntry, player_list_lines};

    fn entry(name: &str, frequency: u16, local: bool, spectator: bool) -> ScoreboardEntry {
        ScoreboardEntry {
            player_id: Some(frequency * 100 + name.len() as u16),
            name: name.into(),
            frequency: Some(frequency),
            ship_type: 0,
            kills: 0,
            kill_points: 0,
            assists: 0,
            deaths: 0,
            bounty: 0,
            flag_goals: 0,
            ball_goals: 0,
            energy: 0.0,
            banner: None,
            active: !spectator,
            local,
            spectator,
            bot: false,
        }
    }

    fn describe(lines: &[PlayerListLine]) -> Vec<String> {
        lines
            .iter()
            .map(|line| match line {
                PlayerListLine::Team { frequency, players } => {
                    format!(
                        "{}:{players}",
                        frequency.map_or("spec".into(), |f| f.to_string())
                    )
                }
                PlayerListLine::Player(entry) => entry.name.clone(),
            })
            .collect()
    }

    #[test]
    fn teams_are_grouped_own_team_first_then_by_frequency_then_spectators() {
        let lines = player_list_lines(vec![
            entry("me", 1, true, false),
            entry("ann", 0, false, false),
            entry("bob", 1, false, false),
            entry("cat", 0, false, true),
            entry("dan", 0, false, false),
        ]);
        assert_eq!(
            describe(&lines),
            ["1:2", "me", "bob", "0:2", "ann", "dan", "spec:1", "cat"]
        );
        assert_eq!(lines[0].player_id(), None);
        assert!(lines[1].entry().is_some_and(|entry| entry.local));
    }

    #[test]
    fn a_spectating_viewer_sits_with_the_spectators() {
        let lines = player_list_lines(vec![
            entry("me", 1, true, true),
            entry("ann", 0, false, false),
            entry("bob", 1, false, false),
            entry("dan", 0, false, false),
        ]);
        assert_eq!(
            describe(&lines),
            ["0:2", "ann", "dan", "1:1", "bob", "spec:1", "me"]
        );
    }

    #[test]
    fn free_for_all_stays_a_flat_list() {
        let lines = player_list_lines(vec![
            entry("me", 1, true, false),
            entry("ann", 2, false, false),
            entry("cat", 3, false, true),
            entry("bob", 3, false, false),
        ]);
        assert_eq!(describe(&lines), ["me", "ann", "cat", "bob"]);
    }
}

#[cfg(test)]
mod bot_id_tests {
    #[test]
    fn server_bots_are_known_by_their_player_ids() {
        assert!(!crate::is_server_bot_id(0));
        assert!(!crate::is_server_bot_id(767));
        assert!(crate::is_server_bot_id(768));
        assert!(crate::is_server_bot_id(1023));
        assert!(!crate::is_server_bot_id(crate::INVALID_PLAYER_ID));
    }
}
