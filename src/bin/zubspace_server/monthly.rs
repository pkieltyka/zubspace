//! Persistent monthly stores: players' points and each ship's bounty records.
//!
//! Both are opt-in (`persistent_points`, `bounty_records`) and kept together
//! in `stats_file`, a small JSON document stamped with its UTC month. A store
//! from an earlier month is cleared, so everything starts again at the start of
//! each month whether the server was running across midnight or not.
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::state::{PlayerStats, ServerState};

/// Records kept per ship; `?bounty <ship>` shows them all.
pub(crate) const BOUNTY_RECORDS_PER_SHIP: usize = 10;
/// A change is written this long after it happens, so bursts share one write.
const SAVE_DELAY: Duration = Duration::from_secs(2);
const FILE_VERSION: u64 = 1;

pub(crate) const SHIP_NAMES: [&str; 8] = [
    "Warbird",
    "Javelin",
    "Spider",
    "Leviathan",
    "Terrier",
    "Weasel",
    "Lancaster",
    "Shark",
];

/// A UTC calendar month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Period {
    pub(crate) year: i32,
    pub(crate) month: u32,
}

impl Period {
    pub(crate) fn of(time: SystemTime) -> Self {
        let seconds = time
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs() as i64)
            .unwrap_or(0);
        let (year, month, _) = civil_from_days(seconds.div_euclid(86_400));
        Self { year, month }
    }

    fn label(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }

    fn parse(text: &str) -> Option<Self> {
        let (year, month) = text.split_once('-')?;
        let year = year.parse().ok()?;
        let month = month.parse().ok()?;
        (1..=12).contains(&month).then_some(Self { year, month })
    }

    pub(crate) fn month_name(self) -> &'static str {
        [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ][(self.month.clamp(1, 12) - 1) as usize]
    }
}

/// Days since 1970-01-01 to a proleptic Gregorian (year, month, day).
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BountyRecord {
    pub(crate) identity: String,
    pub(crate) name: String,
    pub(crate) bounty: u16,
}

#[derive(Debug, Default)]
pub(crate) struct MonthlyStore {
    pub(crate) period: Period,
    /// Highest first; one entry per identity per ship.
    pub(crate) bounty_records: [Vec<BountyRecord>; 8],
    /// Lowercased name to the identity that claimed it this month.
    pub(crate) name_claims: HashMap<String, String>,
    dirty_since: Option<Instant>,
}

impl MonthlyStore {
    pub(crate) fn mark_dirty(&mut self, now: Instant) {
        self.dirty_since.get_or_insert(now);
    }

    /// Note a live bounty. Returns true when it set a new record for the
    /// ship (first place), which the caller may announce.
    pub(crate) fn note_bounty(
        &mut self,
        ship: u8,
        identity: &str,
        name: &str,
        bounty: u16,
        now: Instant,
    ) -> bool {
        let Some(records) = self.bounty_records.get_mut(usize::from(ship)) else {
            return false;
        };
        if bounty == 0 {
            return false;
        }
        if let Some(existing) = records
            .iter_mut()
            .find(|record| record.identity == identity)
        {
            if existing.bounty >= bounty {
                return false;
            }
            existing.bounty = bounty;
            existing.name = name.to_string();
        } else {
            if records.len() >= BOUNTY_RECORDS_PER_SHIP
                && records.last().is_some_and(|last| last.bounty >= bounty)
            {
                return false;
            }
            records.push(BountyRecord {
                identity: identity.to_string(),
                name: name.to_string(),
                bounty,
            });
        }
        // Stable: an equal bounty reached later stays below the earlier one.
        records.sort_by(|a, b| b.bounty.cmp(&a.bounty));
        records.truncate(BOUNTY_RECORDS_PER_SHIP);
        let top = records
            .first()
            .is_some_and(|top| top.identity == identity && top.bounty == bounty);
        self.mark_dirty(now);
        top
    }

    fn to_json(
        &self,
        points: Option<&HashMap<String, PlayerStats>>,
        bounty: bool,
    ) -> serde_json::Value {
        let mut document = serde_json::json!({
            "version": FILE_VERSION,
            "period": self.period.label(),
        });
        if let Some(points) = points {
            let mut identities = points.keys().collect::<Vec<_>>();
            identities.sort();
            let map = identities
                .into_iter()
                .map(|identity| {
                    let stats = points[identity];
                    (
                        identity.clone(),
                        serde_json::json!({
                            "assists": stats.assists,
                            "kill_points": stats.kill_points,
                            "flag_points": stats.flag_points,
                            "wins": stats.wins,
                            "losses": stats.losses,
                        }),
                    )
                })
                .collect::<serde_json::Map<_, _>>();
            document["points"] = serde_json::Value::Object(map);
        }
        if bounty {
            let ships = self
                .bounty_records
                .iter()
                .map(|records| {
                    serde_json::Value::Array(
                        records
                            .iter()
                            .map(|record| {
                                serde_json::json!({
                                    "identity": record.identity,
                                    "name": record.name,
                                    "bounty": record.bounty,
                                })
                            })
                            .collect(),
                    )
                })
                .collect();
            document["bounty"] = serde_json::Value::Array(ships);
        }
        let mut names = self.name_claims.iter().collect::<Vec<_>>();
        names.sort();
        document["names"] = serde_json::Value::Object(
            names
                .into_iter()
                .map(|(name, identity)| (name.clone(), serde_json::Value::from(identity.as_str())))
                .collect(),
        );
        document
    }
}

/// What a stats file held, already checked.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct LoadedStats {
    pub(crate) period: Option<Period>,
    pub(crate) points: HashMap<String, PlayerStats>,
    pub(crate) bounty_records: [Vec<BountyRecord>; 8],
    pub(crate) name_claims: HashMap<String, String>,
}

pub(crate) fn parse_stats(text: &str) -> Result<LoadedStats, String> {
    let document: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("stats file is not JSON: {error}"))?;
    let period = document
        .get("period")
        .and_then(serde_json::Value::as_str)
        .and_then(Period::parse)
        .ok_or("stats file has no valid \"period\" (YYYY-MM)")?;
    let number = |value: &serde_json::Value, key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    };
    let mut loaded = LoadedStats {
        period: Some(period),
        ..LoadedStats::default()
    };
    if let Some(points) = document
        .get("points")
        .and_then(serde_json::Value::as_object)
    {
        for (identity, stats) in points {
            loaded.points.insert(
                identity.clone(),
                PlayerStats {
                    assists: number(stats, "assists").min(u64::from(u32::MAX)) as u32,
                    kill_points: number(stats, "kill_points").min(u64::from(u32::MAX)) as u32,
                    flag_points: number(stats, "flag_points").min(u64::from(u32::MAX)) as u32,
                    wins: number(stats, "wins").min(u64::from(u16::MAX)) as u16,
                    losses: number(stats, "losses").min(u64::from(u16::MAX)) as u16,
                },
            );
        }
    }
    if let Some(ships) = document.get("bounty").and_then(serde_json::Value::as_array) {
        for (ship, records) in ships.iter().take(8).enumerate() {
            let Some(records) = records.as_array() else {
                continue;
            };
            let mut list = records
                .iter()
                .filter_map(|record| {
                    Some(BountyRecord {
                        identity: record.get("identity")?.as_str()?.to_string(),
                        name: record.get("name")?.as_str()?.to_string(),
                        bounty: number(record, "bounty").min(u64::from(u16::MAX)) as u16,
                    })
                })
                .filter(|record| record.bounty > 0)
                .collect::<Vec<_>>();
            list.sort_by(|a, b| b.bounty.cmp(&a.bounty));
            list.dedup_by(|later, earlier| later.identity == earlier.identity);
            list.truncate(BOUNTY_RECORDS_PER_SHIP);
            loaded.bounty_records[ship] = list;
        }
    }
    if let Some(names) = document.get("names").and_then(serde_json::Value::as_object) {
        for (name, identity) in names {
            if let Some(identity) = identity.as_str() {
                loaded
                    .name_claims
                    .insert(crate::identity::name_key(name), identity.to_string());
            }
        }
    }
    Ok(loaded)
}

fn enabled(state: &ServerState) -> bool {
    state.config.stats_file.is_some()
        && (state.config.persistent_points || state.config.bounty_records)
}

/// Read the stats file at startup. A missing file starts empty; a file from an
/// earlier month is left for the first save to replace.
pub(crate) fn load(state: &mut ServerState, now: SystemTime) -> Result<(), String> {
    state.monthly.period = Period::of(now);
    if !enabled(state) {
        return Ok(());
    }
    let path = state.config.stats_file.clone().expect("enabled");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Expected on a first start. Anything else means the file was
            // lost (a temporary folder, a container without a volume), and
            // everyone's points start over, so say so.
            tracing::warn!(
                event = "monthly_stats_missing",
                stats_file = %path,
                period = %state.monthly.period.label(),
                "no stats file yet; this month's points, records and names start empty"
            );
            return Ok(());
        }
        Err(error) => return Err(format!("cannot read stats file {path}: {error}")),
    };
    let loaded = parse_stats(&text).map_err(|error| format!("{path}: {error}"))?;
    if loaded.period != Some(state.monthly.period) {
        tracing::info!(
            event = "monthly_stats_reset",
            stats_file = %path,
            stored_period = ?loaded.period.map(Period::label),
            period = %state.monthly.period.label(),
            "stats file is from an earlier month; starting the month empty"
        );
        state.monthly.mark_dirty(Instant::now());
        return Ok(());
    }
    if state.config.persistent_points {
        state.identity_stats = loaded.points;
    }
    if state.config.bounty_records {
        state.monthly.bounty_records = loaded.bounty_records;
    }
    state.monthly.name_claims = loaded.name_claims;
    tracing::info!(
        event = "monthly_stats_loaded",
        stats_file = %path,
        period = %state.monthly.period.label(),
        players = state.identity_stats.len(),
        "loaded persistent monthly stats"
    );
    Ok(())
}

/// With monthly stats on, a name belongs for the month to the first player
/// (browser identity) to join with it. True when someone else holds `name`.
pub(crate) fn name_claimed_by_other(state: &ServerState, name: &str, identity: &str) -> bool {
    enabled(state)
        && state
            .monthly
            .name_claims
            .get(&crate::identity::name_key(name))
            .is_some_and(|owner| owner != identity)
}

/// Record that `identity` joined as `name`. A player holds one name at a
/// time, so taking a new name frees the old one for others.
pub(crate) fn claim_name(state: &mut ServerState, name: &str, identity: &str, now: Instant) {
    if !enabled(state) {
        return;
    }
    let key = crate::identity::name_key(name);
    if state.monthly.name_claims.get(&key).map(String::as_str) == Some(identity) {
        return;
    }
    state
        .monthly
        .name_claims
        .retain(|_, owner| owner != identity);
    state.monthly.name_claims.insert(key, identity.to_string());
    state.monthly.mark_dirty(now);
}

/// Called after any change to `identity_stats`.
pub(crate) fn points_changed(state: &mut ServerState) {
    if state.config.persistent_points {
        state.monthly.mark_dirty(Instant::now());
    }
}

/// Clear the month's points and records, zeroing the scores of everyone
/// online and telling every player.
fn start_new_month(state: &mut ServerState, period: Period, now: Instant) {
    let previous = state.monthly.period;
    state.monthly.period = period;
    if state.config.bounty_records {
        state.monthly.bounty_records = Default::default();
    }
    let mut packets = Vec::new();
    if state.config.persistent_points {
        state.identity_stats.clear();
        for client in state.clients.values_mut() {
            client.player.assists = 0;
            client.player.kill_points = 0;
            client.player.flag_points = 0;
            client.player.wins = 0;
            client.player.losses = 0;
            if client.joined {
                packets.push(crate::roster::score_update(&client.player));
            }
        }
    }
    for client in state.clients.values_mut() {
        client.bounty_noted = None;
    }
    // Names are claimed again each month; players online keep theirs.
    state.monthly.name_claims = state
        .clients
        .values()
        .filter(|client| client.joined)
        .filter_map(|client| {
            client
                .player_identity
                .clone()
                .map(|identity| (crate::identity::name_key(&client.player.name), identity))
        })
        .collect();
    let notice = format!(
        "A new month has begun: {} {} scores{} start again.",
        period.month_name(),
        period.year,
        if state.config.bounty_records {
            " and ?bounty records"
        } else {
            ""
        }
    );
    let notice = crate::server_commands::arena_message(&notice);
    for client in state.clients.values_mut().filter(|client| client.joined) {
        for packet in &packets {
            crate::reliable::send_reliable_payload(client, packet);
        }
        crate::reliable::send_reliable_payload(client, &notice);
    }
    state.monthly.mark_dirty(now);
    tracing::info!(
        event = "monthly_stats_reset",
        previous = %previous.label(),
        period = %period.label(),
        "started a new month"
    );
}

/// Once per server tick: start a new month when the UTC month changes, note
/// bounty records and save pending changes.
pub(crate) fn maintain(state: &mut ServerState, wall: SystemTime, now: Instant) {
    if !enabled(state) {
        return;
    }
    let period = Period::of(wall);
    if period > state.monthly.period {
        start_new_month(state, period, now);
    }
    if state.config.bounty_records {
        note_live_bounties(state, now);
    }
    if state
        .monthly
        .dirty_since
        .is_some_and(|since| now.saturating_duration_since(since) >= SAVE_DELAY)
    {
        save(state);
    }
}

fn note_live_bounties(state: &mut ServerState, now: Instant) {
    let mut announcements = Vec::new();
    for client in state.clients.values_mut() {
        if !client.joined || client.player.ship >= 8 || client.server_bounty == 0 {
            continue;
        }
        let ship = client.player.ship;
        let bounty = client.server_bounty;
        // A ship's starting bounty is not an achievement.
        if bounty <= crate::arena_settings::arena_ship_initial_bounty(ship) {
            continue;
        }
        if client
            .bounty_noted
            .is_some_and(|(noted_ship, noted)| noted_ship == ship && noted >= bounty)
        {
            continue;
        }
        client.bounty_noted = Some((ship, bounty));
        let Some(identity) = client.player_identity.as_deref() else {
            continue;
        };
        let previous_top = state.monthly.bounty_records[usize::from(ship)]
            .first()
            .map(|record| (record.identity.clone(), record.bounty));
        if state
            .monthly
            .note_bounty(ship, identity, &client.player.name, bounty, now)
            && previous_top
                .as_ref()
                .is_none_or(|(holder, _)| holder != identity)
        {
            announcements.push(format!(
                "New {} bounty record: {} reached {bounty}.",
                SHIP_NAMES[usize::from(ship)],
                client.player.name
            ));
        }
    }
    if announcements.is_empty() {
        return;
    }
    let packets = announcements
        .iter()
        .map(|text| crate::server_commands::arena_message(text))
        .collect::<Vec<_>>();
    for client in state.clients.values_mut().filter(|client| client.joined) {
        for packet in &packets {
            crate::reliable::send_reliable_payload(client, packet);
        }
    }
}

/// Write any change not yet saved, as the server stops.
pub(crate) fn save_pending(state: &mut ServerState) {
    if enabled(state) && state.monthly.dirty_since.is_some() {
        save(state);
    }
}

/// Write the stores now, replacing the file atomically. The file's folder is
/// created if it is missing.
pub(crate) fn save(state: &mut ServerState) {
    let Some(path) = state.config.stats_file.clone() else {
        return;
    };
    state.monthly.dirty_since = None;
    let document = state.monthly.to_json(
        state
            .config
            .persistent_points
            .then_some(&state.identity_stats),
        state.config.bounty_records,
    );
    let text = serde_json::to_string_pretty(&document).expect("stats serialize");
    let temporary = format!("{path}.tmp");
    let folder = std::path::Path::new(&path)
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    let result = folder
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&temporary, text.as_bytes()))
        .and_then(|()| std::fs::rename(&temporary, &path));
    if let Err(error) = result {
        // Try again after the next delay rather than losing the change.
        state.monthly.mark_dirty(Instant::now());
        tracing::warn!(
            event = "monthly_stats_save_failed",
            stats_file = %path,
            %error,
            "could not save persistent monthly stats"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_are_utc_months() {
        let at = |seconds: u64| Period::of(UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(
            at(0),
            Period {
                year: 1970,
                month: 1
            }
        );
        // 2026-11-30T23:59:59Z and the next second.
        assert_eq!(
            at(1_796_083_199),
            Period {
                year: 2026,
                month: 11
            }
        );
        assert_eq!(
            at(1_796_083_200),
            Period {
                year: 2026,
                month: 12
            }
        );
        // 2028-02-29 (leap day) and 2028-03-01.
        assert_eq!(
            at(1_835_395_200),
            Period {
                year: 2028,
                month: 2
            }
        );
        assert_eq!(
            at(1_835_481_600),
            Period {
                year: 2028,
                month: 3
            }
        );
        assert!(
            Period {
                year: 2027,
                month: 1
            } > Period {
                year: 2026,
                month: 12
            }
        );
    }

    #[test]
    fn bounty_records_keep_each_players_best_highest_first() {
        let now = Instant::now();
        let mut store = MonthlyStore::default();
        assert!(store.note_bounty(4, "a", "Ann", 100, now));
        assert!(!store.note_bounty(4, "b", "Bob", 90, now));
        assert!(
            !store.note_bounty(4, "a", "Ann", 95, now),
            "lower is no record"
        );
        assert!(store.note_bounty(4, "b", "Bobby", 150, now));
        let terrier = &store.bounty_records[4];
        assert_eq!(terrier.len(), 2);
        assert_eq!(
            (terrier[0].name.as_str(), terrier[0].bounty),
            ("Bobby", 150)
        );
        assert_eq!((terrier[1].name.as_str(), terrier[1].bounty), ("Ann", 100));
        assert!(store.bounty_records[0].is_empty());
        for index in 0..20 {
            store.note_bounty(0, &format!("p{index}"), "P", 10 + index, now);
        }
        assert_eq!(store.bounty_records[0].len(), BOUNTY_RECORDS_PER_SHIP);
        assert_eq!(store.bounty_records[0][0].bounty, 29);
        assert!(!store.note_bounty(0, "late", "Late", 5, now));
    }

    #[test]
    fn stats_round_trip_through_the_file_format() {
        let now = Instant::now();
        let mut store = MonthlyStore {
            period: Period {
                year: 2026,
                month: 12,
            },
            ..MonthlyStore::default()
        };
        store.note_bounty(4, "id-1", "Ann", 150, now);
        let mut points = HashMap::new();
        points.insert(
            "id-1".to_string(),
            PlayerStats {
                assists: 1,
                kill_points: 2,
                flag_points: 3,
                wins: 4,
                losses: 5,
            },
        );
        let text = serde_json::to_string(&store.to_json(Some(&points), true)).unwrap();
        let loaded = parse_stats(&text).unwrap();
        assert_eq!(loaded.period, Some(store.period));
        assert_eq!(loaded.points, points);
        assert_eq!(loaded.bounty_records, store.bounty_records);
        assert!(parse_stats("{\"period\":\"2026-13\"}").is_err());
        assert!(parse_stats("not json").is_err());
    }
}
