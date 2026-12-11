//! Continuum arena-settings packet builder for checked-in Subgame INI profiles.
//!
//! The field order and bit widths follow the reference game's `ArenaSettings`, ASSS
//! `clientset.def`, and SubspaceServer `S2C_ClientSettings.cs`. Keeping the
//! source INI beside each bundled zone makes the values auditable instead of
//! copying another zone's packet or transcribing a second, easily-divergent
//! Rust table.

use std::collections::BTreeMap;

use crate::objectives::{
    FlagDropBehavior, FlagPolicy, FlagProfileSettings, FlagRewardSplit, FlagWinMode,
    MAX_SERVER_FLAGS, ObjectiveSpawnArea, ObjectiveTeamLimits, PowerballPolicy,
    PowerballProfileSettings, ServerFlagProfile, ServerObjectiveProfile, ServerPowerballProfile,
};
use crate::wire::{put_i16, put_i32, put_u16, put_u32};

use super::{
    ARENA_SETTINGS, CONTINUUM_ARENA_SETTINGS_SIZE, CONTINUUM_BYTE_SETTINGS_OFFSET,
    CONTINUUM_GLOBAL_INTS_OFFSET, CONTINUUM_PRIZE_WEIGHT_COUNT, CONTINUUM_PRIZE_WEIGHTS_OFFSET,
    CONTINUUM_SHIP_SETTINGS_OFFSET, CONTINUUM_SHIP_SETTINGS_SIZE, CONTINUUM_SHORT_SETTINGS_OFFSET,
    CONTINUUM_SPAWN_SETTINGS_OFFSET,
};

const SHIP_SECTIONS: [&str; 8] = [
    "warbird",
    "javelin",
    "spider",
    "leviathan",
    "terrier",
    "weasel",
    "lancaster",
    "shark",
];

#[derive(Debug)]
struct IniSettings {
    values: BTreeMap<(String, String), i64>,
}

impl IniSettings {
    fn parse(text: &str) -> Result<Self, String> {
        let mut section = String::new();
        let mut values = BTreeMap::new();
        for raw_line in text.lines() {
            let line = raw_line
                .split_once(';')
                .map_or(raw_line, |(value, _)| value)
                .trim();
            if line.is_empty() || line.starts_with("#include") {
                continue;
            }
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|value| value.strip_suffix(']'))
            {
                section = normalize(name);
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().parse::<i64>().map_err(|error| {
                format!("invalid numeric arena setting {section}:{key}={value}: {error}")
            })?;
            values.insert((section.clone(), normalize(key)), value);
        }
        Ok(Self { values })
    }

    fn optional(&self, section: &str, key: &str) -> Option<i64> {
        self.values
            .get(&(normalize(section), normalize(key)))
            .copied()
    }

    /// True when the INI authors any key under `section` besides `except`.
    fn authors_any_besides(&self, section: &str, except: &[&str]) -> bool {
        let section = normalize(section);
        self.values.keys().any(|(key_section, key)| {
            *key_section == section && !except.iter().any(|name| normalize(name) == *key)
        })
    }

    fn required(&self, section: &str, key: &str) -> Result<i64, String> {
        self.values
            .get(&(normalize(section), normalize(key)))
            .copied()
            .ok_or_else(|| format!("missing arena setting {section}:{key}"))
    }

    fn ship_required(&self, section: &str, key: &str) -> Result<i64, String> {
        self.values
            .get(&(normalize(section), normalize(key)))
            .or_else(|| self.values.get(&("allships".into(), normalize(key))))
            .or_else(|| self.values.get(&("all".into(), normalize(key))))
            .copied()
            .ok_or_else(|| format!("missing arena ship setting {section}:{key}"))
    }

    fn required_range(&self, section: &str, key: &str, min: i64, max: i64) -> Result<i64, String> {
        let value = self.required(section, key)?;
        if !(min..=max).contains(&value) {
            return Err(format!(
                "arena setting {section}:{key} must be between {min} and {max}, got {value}"
            ));
        }
        Ok(value)
    }

    fn ship_required_range(
        &self,
        section: &str,
        key: &str,
        min: i64,
        max: i64,
    ) -> Result<i64, String> {
        let value = self.ship_required(section, key)?;
        if !(min..=max).contains(&value) {
            return Err(format!(
                "arena ship setting {section}:{key} must be between {min} and {max}, got {value}"
            ));
        }
        Ok(value)
    }
}

fn normalize(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|ch| !matches!(ch, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn build_arena_settings_packet(text: &str) -> Result<Vec<u8>, String> {
    let settings = IniSettings::parse(text)?;
    let mut data = vec![0; CONTINUUM_ARENA_SETTINGS_SIZE];

    let mut header = 3_u32;
    header |= (settings.required_range("Bullet", "ExactDamage", 0, 1)? as u32) << 8;
    header |= (settings.required_range("Spectator", "HideFlags", 0, 1)? as u32) << 9;
    header |= (settings.required_range("Spectator", "NoXRadar", 0, 1)? as u32) << 10;
    header |= (settings.required_range("Misc", "SlowFrameCheck", 0, 7)? as u32) << 11;
    header |= (settings.required_range("Misc", "DisableScreenshot", 0, 1)? as u32) << 14;
    header |= (settings.required_range("Misc", "MaxTimerDrift", 0, 7)? as u32) << 16;
    header |= (settings.required_range("Soccer", "DisableWallPass", 0, 1)? as u32) << 19;
    header |= (settings.required_range("Soccer", "DisableBallKilling", 0, 1)? as u32) << 20;
    put_u32(&mut data, 0, header);

    for (ship_index, ship) in SHIP_SECTIONS.iter().enumerate() {
        write_ship(
            &mut data,
            CONTINUUM_SHIP_SETTINGS_OFFSET + ship_index * CONTINUUM_SHIP_SETTINGS_SIZE,
            &settings,
            ship,
        )?;
    }

    let global_ints = [
        ("Bullet", "BulletDamageLevel"),
        ("Bomb", "BombDamageLevel"),
        ("Bullet", "BulletAliveTime"),
        ("Bomb", "BombAliveTime"),
        ("Misc", "DecoyAliveTime"),
        ("Misc", "SafetyLimit"),
        ("Misc", "FrequencyShift"),
        ("Team", "MaxFrequency"),
        ("Repel", "RepelSpeed"),
        ("Mine", "MineAliveTime"),
        ("Burst", "BurstDamageLevel"),
        ("Bullet", "BulletDamageUpgrade"),
        ("Flag", "FlagDropDelay"),
        ("Flag", "EnterGameFlaggingDelay"),
        ("Rocket", "RocketThrust"),
        ("Rocket", "RocketSpeed"),
        ("Shrapnel", "InactiveShrapDamage"),
        ("Wormhole", "SwitchTime"),
        ("Misc", "ActivateAppShutdownTime"),
        ("Shrapnel", "ShrapnelSpeed"),
    ];
    for (index, (section, key)) in global_ints.iter().enumerate() {
        put_i32(
            &mut data,
            CONTINUUM_GLOBAL_INTS_OFFSET + index * 4,
            settings.required_range(section, key, i32::MIN as i64, i32::MAX as i64)? as i32,
        );
    }

    for team in 0..4 {
        let x = settings.required_range("Spawn", &format!("Team{team}-X"), -512, 511)? as i32;
        let y = settings.required_range("Spawn", &format!("Team{team}-Y"), -512, 511)? as i32;
        let radius =
            settings.required_range("Spawn", &format!("Team{team}-Radius"), 0, 0x1ff)? as u32;
        let packed = (x as u32 & 0x3ff) | ((y as u32 & 0x3ff) << 10) | ((radius & 0x1ff) << 20);
        put_u32(
            &mut data,
            CONTINUUM_SPAWN_SETTINGS_OFFSET + team * 4,
            packed,
        );
    }

    let shorts = [
        ("Latency", "SendRoutePercent"),
        ("Bomb", "BombExplodeDelay"),
        ("Misc", "SendPositionDelay"),
        ("Bomb", "BombExplodePixels"),
        ("Prize", "DeathPrizeTime"),
        ("Bomb", "JitterTime"),
        ("Kill", "EnterDelay"),
        ("Prize", "EngineShutdownTime"),
        ("Bomb", "ProximityDistance"),
        ("Kill", "BountyIncreaseForKill"),
        ("Misc", "BounceFactor"),
        ("Radar", "MapZoomFactor"),
        ("Kill", "MaxBonus"),
        ("Kill", "MaxPenalty"),
        ("Kill", "RewardBase"),
        ("Repel", "RepelTime"),
        ("Repel", "RepelDistance"),
        ("Misc", "TickerDelay"),
        ("Flag", "FlaggerOnRadar"),
        ("Flag", "FlaggerKillMultiplier"),
        ("Prize", "PrizeFactor"),
        ("Prize", "PrizeDelay"),
        ("Prize", "MinimumVirtual"),
        ("Prize", "UpgradeVirtual"),
        ("Prize", "PrizeMaxExist"),
        ("Prize", "PrizeMinExist"),
        ("Prize", "PrizeNegativeFactor"),
        ("Door", "DoorDelay"),
        ("Toggle", "AntiWarpPixels"),
        ("Door", "DoorMode"),
        ("Flag", "FlagBlankDelay"),
        ("Flag", "NoDataFlagDropDelay"),
        ("Prize", "MultiPrizeCount"),
        ("Brick", "BrickTime"),
        ("Misc", "WarpRadiusLimit"),
        ("Bomb", "EBombShutdownTime"),
        ("Bomb", "EBombDamagePercent"),
        ("Radar", "RadarNeutralSize"),
        ("Misc", "WarpPointDelay"),
        ("Misc", "NearDeathLevel"),
        ("Bomb", "BBombDamagePercent"),
        ("Shrapnel", "ShrapnelDamagePercent"),
        ("Latency", "ClientSlowPacketTime"),
        ("Flag", "FlagDropResetReward"),
        ("Flag", "FlaggerFireCostPercent"),
        ("Flag", "FlaggerDamagePercent"),
        ("Flag", "FlaggerBombFireDelay"),
        ("Soccer", "PassDelay"),
        ("Soccer", "BallBlankDelay"),
        ("Latency", "S2CNoDataKickoutDelay"),
        ("Flag", "FlaggerThrustAdjustment"),
        ("Flag", "FlaggerSpeedAdjustment"),
        ("Latency", "ClientSlowPacketSampleSize"),
    ];
    for (index, (section, key)) in shorts.iter().enumerate() {
        put_i16(
            &mut data,
            CONTINUUM_SHORT_SETTINGS_OFFSET + index * 2,
            settings.required_range(section, key, i16::MIN as i64, i16::MAX as i64)? as i16,
        );
    }

    let bytes = [
        ("Shrapnel", "Random"),
        ("Soccer", "BallBounce"),
        ("Soccer", "AllowBombs"),
        ("Soccer", "AllowGuns"),
        ("Soccer", "Mode"),
        ("Team", "MaxPerTeam"),
        ("Team", "MaxPerPrivateTeam"),
        ("Mine", "TeamMaxMines"),
        ("Wormhole", "GravityBombs"),
        ("Bomb", "BombSafety"),
        ("Message", "MessageReliable"),
        ("Prize", "TakePrizeReliable"),
        ("Message", "AllowAudioMessages"),
        ("Prize", "PrizeHideCount"),
        ("Misc", "ExtraPositionData"),
        ("Misc", "SlowFrameCheck"),
        ("Flag", "CarryFlags"),
        ("Misc", "AllowSavedShips"),
        ("Radar", "RadarMode"),
        ("Misc", "VictoryMusic"),
        ("Flag", "FlaggerGunUpgrade"),
        ("Flag", "FlaggerBombUpgrade"),
        ("Soccer", "UseFlagger"),
        ("Soccer", "BallLocation"),
        ("Misc", "AntiWarpSettleDelay"),
    ];
    for (index, (section, key)) in bytes.iter().enumerate() {
        data[CONTINUUM_BYTE_SETTINGS_OFFSET + index] =
            settings.required_range(section, key, 0, u8::MAX as i64)? as u8;
    }

    // This is protocol prize-id order, as defined by ASSS clientset.def.
    let prize_weights: [&str; CONTINUUM_PRIZE_WEIGHT_COUNT] = [
        "QuickCharge",
        "Energy",
        "Rotation",
        "Stealth",
        "Cloak",
        "XRadar",
        "Warp",
        "Gun",
        "Bomb",
        "BouncingBullets",
        "Thruster",
        "TopSpeed",
        "Recharge",
        "Glue",
        "MultiFire",
        "Proximity",
        "AllWeapons",
        "Shields",
        "Shrapnel",
        "AntiWarp",
        "Repel",
        "Burst",
        "Decoy",
        "Thor",
        "MultiPrize",
        "Brick",
        "Rocket",
        "Portal",
    ];
    for (index, key) in prize_weights.iter().enumerate() {
        data[CONTINUUM_PRIZE_WEIGHTS_OFFSET + index] =
            settings.required_range("PrizeWeight", key, 0, u8::MAX as i64)? as u8;
    }

    data[0] = ARENA_SETTINGS;
    Ok(data)
}

/// Server-side `Brick:BrickSpan` is not part of Continuum's 1428-byte
/// arena-settings packet. Keep it in the same authored per-zone INI, but
/// parse it independently rather than aliasing the packet's byte slot 7
/// (`Mine:TeamMaxMines`).
pub(super) fn server_brick_span(text: &str) -> Result<u8, String> {
    let settings = IniSettings::parse(text)?;
    Ok(settings.required_range("Brick", "BrickSpan", 1, u8::MAX as i64)? as u8)
}

/// The team settings a zone authors (`crate::team_play`): `[Team]
/// DesiredTeams`, `[Flag] CarryFlags`, and the `[Periodic]` and `[Territory]`
/// payouts. `DesiredTeams` absent, 0 or 1 is free-for-all.
pub(super) fn server_team_settings(text: &str) -> Result<crate::team_play::TeamSettings, String> {
    let settings = IniSettings::parse(text)?;
    let teams = match settings.optional("Team", "DesiredTeams") {
        None | Some(0 | 1) => 0,
        Some(teams @ 2..) if teams <= i64::from(crate::team_play::MAX_TEAMS) => teams as u8,
        Some(other) => {
            return Err(format!(
                "arena setting Team:DesiredTeams must be 0..={}, got {other}",
                crate::team_play::MAX_TEAMS
            ));
        }
    };
    let payout = |section: &str| -> Result<Option<crate::team_play::FlagPayout>, String> {
        let Some(delay) = settings.optional(section, "RewardDelay") else {
            return Ok(None);
        };
        let field = |key: &str, min: i64, max: i64| -> Result<i64, String> {
            let value = settings.optional(section, key).unwrap_or(0);
            if (min..=max).contains(&value) {
                Ok(value)
            } else {
                Err(format!(
                    "arena setting {section}:{key} must be {min}..={max}, got {value}"
                ))
            }
        };
        if !(0..=i64::from(u32::MAX >> 1)).contains(&delay) {
            return Err(format!(
                "arena setting {section}:RewardDelay out of range: {delay}"
            ));
        }
        Ok(Some(crate::team_play::FlagPayout {
            delay_ticks: delay as u32,
            min_players: field("RewardMinimumPlayers", 0, 1024)? as u32,
            points: field("RewardPoints", -1_000_000, 1_000_000)? as i32,
            base_flags: field("RewardBaseFlags", 0, 1024)? as u32,
        }))
    };
    Ok(crate::team_play::TeamSettings {
        teams,
        carry_flags: settings.optional("Flag", "CarryFlags"),
        soccer_mode: (settings.optional("Soccer", "BallCount").unwrap_or(0) > 0)
            .then(|| settings.optional("Soccer", "Mode").unwrap_or(0).clamp(0, 6) as u8),
        periodic: payout("Periodic")?,
        territory: payout("Territory")?,
        spectator_hide_concealed: settings
            .optional("Spectator", "HideConcealed")
            .is_some_and(|value| value != 0),
    })
}

/// Server-only `[MaxedLoadout] BouncingBullets`: whether the maxed spawn loadout
/// (`maxed_spawn_loadout`) includes bouncing bullets. Absent means 1, the
/// standing behaviour; a zone where bouncing bullets must be earned (picked up
/// as a green) authors 0. It never enters the Continuum packet.
pub(super) fn server_maxed_loadout_bouncing(text: &str) -> Result<bool, String> {
    let settings = IniSettings::parse(text)?;
    match settings.optional("MaxedLoadout", "BouncingBullets") {
        None | Some(1) => Ok(true),
        Some(0) => Ok(false),
        Some(other) => Err(format!(
            "arena setting MaxedLoadout:BouncingBullets must be 0 or 1, got {other}"
        )),
    }
}

/// Server-only `[Buy]` section: what `?buy` sells. Absent means no `?buy`.
/// `Cooldown` (seconds, default 60) applies to each item. Each item is on sale
/// when its `<Item>Price` (points) is authored; `<Item>Bounty` is the bounty
/// needed (default 0), `<Item>Cooldown` overrides the cooldown,
/// `<Item>ExtraShips` lists ship digits that may buy it although their own
/// settings give them none (`12` = Warbird and Javelin), and `<Item>Limit` is
/// how many of a counted item such a ship may carry (default 1).
pub(super) fn server_buy_rules(
    text: &str,
) -> Result<Option<crate::server_commands::BuyRules>, String> {
    use crate::server_commands::{BuyItem, BuyTerms, ship_digits_mask};
    let settings = IniSettings::parse(text)?;
    if !settings.authors_any_besides("Buy", &[]) {
        return Ok(None);
    }
    let in_range = |key: String, value: i64, max: i64| {
        if (0..=max).contains(&value) {
            Ok(value)
        } else {
            Err(format!(
                "arena setting Buy:{key} must be 0..={max}, got {value}"
            ))
        }
    };
    let cooldown = in_range(
        "Cooldown".into(),
        settings.optional("Buy", "Cooldown").unwrap_or(60),
        86_400,
    )?;
    let mut items = Vec::new();
    for item in BuyItem::ALL {
        let name = item.key();
        let key = |suffix: &str| format!("{name}{suffix}");
        let Some(price) = settings.optional("Buy", &key("Price")) else {
            for suffix in ["Bounty", "Cooldown", "ExtraShips", "Limit"] {
                if settings.optional("Buy", &key(suffix)).is_some() {
                    return Err(format!(
                        "arena setting Buy:{} needs Buy:{}",
                        key(suffix),
                        key("Price")
                    ));
                }
            }
            continue;
        };
        let price = in_range(key("Price"), price, i64::from(u32::MAX))?;
        let bounty = in_range(
            key("Bounty"),
            settings.optional("Buy", &key("Bounty")).unwrap_or(0),
            i64::from(u16::MAX),
        )?;
        let item_cooldown = in_range(
            key("Cooldown"),
            settings
                .optional("Buy", &key("Cooldown"))
                .unwrap_or(cooldown),
            86_400,
        )?;
        let extra_ships = match settings.optional("Buy", &key("ExtraShips")) {
            Some(value) => ship_digits_mask(value)
                .map_err(|err| format!("arena setting Buy:{}: {err}", key("ExtraShips")))?,
            None => 0,
        };
        let limit = in_range(
            key("Limit"),
            settings.optional("Buy", &key("Limit")).unwrap_or(1),
            255,
        )?;
        items.push(BuyTerms {
            item,
            price: price as u32,
            min_bounty: bounty as u16,
            extra_ships,
            limit: (limit as u8).max(1),
            cooldown: std::time::Duration::from_secs(item_cooldown as u64),
        });
    }
    Ok(Some(crate::server_commands::BuyRules { items }))
}

/// Server-only `[DamageLoss]` section: item loss on damage, replacing the
/// reference game's `DamageFactor` roll. Absent keeps that roll.
/// `EnergyPercent` (1..=100, default 50) is the energy below which a hit may
/// cost an item, `MaxChance` (per mille, default 100) the chance at zero
/// energy, and `Bounce`, `MultiFire`, `Proximity` and `Shrapnel` (0 or 1)
/// which items can be lost.
pub(super) fn server_damage_loss_rules(
    text: &str,
) -> Result<Option<crate::damage_loss::DamageLossRules>, String> {
    use crate::damage_loss::{DamageLossRules, LossItem};
    let settings = IniSettings::parse(text)?;
    if !settings.authors_any_besides("DamageLoss", &[]) {
        return Ok(None);
    }
    let energy_percent = settings
        .optional("DamageLoss", "EnergyPercent")
        .unwrap_or(50);
    if !(1..=100).contains(&energy_percent) {
        return Err(format!(
            "arena setting DamageLoss:EnergyPercent must be 1..=100, got {energy_percent}"
        ));
    }
    let max_chance = settings.optional("DamageLoss", "MaxChance").unwrap_or(100);
    if !(0..=1000).contains(&max_chance) {
        return Err(format!(
            "arena setting DamageLoss:MaxChance must be 0..=1000, got {max_chance}"
        ));
    }
    let mut items = Vec::new();
    for item in LossItem::ALL {
        match settings.optional("DamageLoss", item.key()) {
            None | Some(0) => {}
            Some(1) => items.push(item),
            Some(other) => {
                return Err(format!(
                    "arena setting DamageLoss:{} must be 0 or 1, got {other}",
                    item.key()
                ));
            }
        }
    }
    Ok(Some(DamageLossRules {
        energy_percent: energy_percent as u8,
        max_chance_per_mille: max_chance as u16,
        items,
    }))
}

/// Server-only `[Objective]` section: the authoritative objectives a zone runs.
/// Continuum's 1428-byte arena-settings packet carries no objective spawn
/// geometry, so these keys live in the same authored per-zone INI but never
/// enter the packet, exactly like `Brick:BrickSpan`. A zone without the section
/// keeps the disabled profile, so authored map flag tiles alone can never start
/// an objective game. An authored section that states `Flags = 0` is the
/// documented off-switch and also keeps the disabled profile: the section stays
/// loadable and its remaining rules stay inert.
///
/// Every key is required once `Flags` is positive: the enabled engine consumes
/// these values as gameplay rules, so they must be auditable in the INI rather
/// than defaulted in Rust. A section that authors objective rules without ever
/// stating `Flags` is rejected instead of silently disabling, because that INI
/// reads as an objective game while running none.
/// Per-ship soccer values from the zone's settings packet, in the packet's
/// own units: `SoccerBallProximity` (pixels), `SoccerBallSpeed` (pixels per
/// 10 s, as weapon speeds), `SoccerBallFriction` (per-tick friction step) and
/// `SoccerThrowTime` (centiseconds before a carried ball is thrown).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SoccerShipSettings {
    pub(crate) proximity: [u16; 8],
    pub(crate) speed: [u16; 8],
    pub(crate) friction: [u16; 8],
    pub(crate) throw_time: [u16; 8],
}

/// The zone's objectives: carry flags from the server-only `[Objective]`
/// section, and soccer from `[Soccer]` in zones that play teams.
pub(super) fn server_objective_profile(
    text: &str,
    flag_collision_radii: [u16; 8],
    soccer_ships: SoccerShipSettings,
) -> Result<ServerObjectiveProfile, String> {
    let flags = server_flag_objective_profile(text, flag_collision_radii)?.flags;
    let powerballs = server_soccer_profile(&IniSettings::parse(text)?, soccer_ships)?;
    Ok(ServerObjectiveProfile { flags, powerballs })
}

/// Soccer for a team zone (`[Team] DesiredTeams` of 2 or more) whose
/// `[Soccer] BallCount` is positive. Free-for-all zones never play soccer.
///
/// - `Mode`, `CapturePoints`, `WinBy`, `PassDelay`, `Reward` and `SendTime`
///   keep their Continuum meanings; a negative `Reward` is a flat award per
///   goal to each member of the scoring team.
/// - `DisableWallPass=1` stops pickups through walls.
/// - The ball spawns within `SpawnRadius` tiles of `SpawnX`,`SpawnY`
///   (ASSS's keys; 512, 512 and 20 when absent) and respawns there at once
///   after a goal, as ASSS does with its default `GoalDelay` of 0.
fn server_soccer_profile(
    settings: &IniSettings,
    ships: SoccerShipSettings,
) -> Result<ServerPowerballProfile, String> {
    let teams = settings.optional("Team", "DesiredTeams").unwrap_or(0);
    let balls = settings.optional("Soccer", "BallCount").unwrap_or(0);
    if teams < 2 || balls <= 0 {
        return Ok(ServerPowerballProfile::Disabled);
    }
    let count = u8::try_from(balls).map_err(|_| format!("Soccer:BallCount {balls} too large"))?;
    let tile = |key: &str, default: i64| -> Result<u16, String> {
        let value = settings.optional("Soccer", key).unwrap_or(default);
        u16::try_from(value)
            .ok()
            .filter(|&value| value < 1024)
            .ok_or_else(|| format!("arena setting Soccer:{key} must be 0..=1023, got {value}"))
    };
    let spawn = ObjectiveSpawnArea {
        x: tile("SpawnX", 512)?,
        y: tile("SpawnY", 512)?,
        radius: tile("SpawnRadius", 20)?,
    };
    let signed = |key: &str| -> Result<i32, String> {
        let value = settings.optional("Soccer", key).unwrap_or(0);
        i32::try_from(value).map_err(|_| format!("arena setting Soccer:{key} out of range"))
    };
    let clamp_i16 = |value: u16| value.min(i16::MAX as u16) as i16;
    ServerPowerballProfile::validate(
        count,
        Some(PowerballProfileSettings {
            spawns: vec![spawn],
            send_cadence_ticks: settings
                .optional("Soccer", "SendTime")
                .unwrap_or(100)
                .clamp(25, 500) as u16,
            goal_delay_ticks: settings.optional("Soccer", "GoalDelay").unwrap_or(0).max(0) as u32,
            reward: signed("Reward")?,
            win_by: settings.optional("Soccer", "WinBy").unwrap_or(0).max(0) as u32,
            team_limits: ObjectiveTeamLimits::default(),
            policy: PowerballPolicy {
                pickup_radius_pixels: ships.proximity.map(|radius| radius.max(1)),
                pass_delay_ticks: settings.optional("Soccer", "PassDelay").unwrap_or(0).max(0)
                    as u32,
                carry_timeout_ticks: ships.throw_time.map(u32::from),
                throw_speed: ships.speed.map(clamp_i16),
                friction_delta: ships.friction.map(clamp_i16),
                require_line_of_sight: settings.optional("Soccer", "DisableWallPass") == Some(1),
                bounce: settings.optional("Soccer", "BallBounce").unwrap_or(1) != 0,
                soccer_mode: settings.optional("Soccer", "Mode").unwrap_or(0).clamp(0, 6) as u8,
                capture_points: signed("CapturePoints")?,
                death_scores_goal: settings.optional("Soccer", "AllowGoalByDeath") == Some(1),
                killer_ignore_pass_delay_ticks: 0,
                new_game_delay_ticks: 0,
            },
        }),
    )
    .map_err(|error| format!("Soccer profile is invalid: {error}"))
}

fn server_flag_objective_profile(
    text: &str,
    flag_collision_radii: [u16; 8],
) -> Result<ServerObjectiveProfile, String> {
    let settings = IniSettings::parse(text)?;
    let flag_count = match settings.optional("Objective", "Flags") {
        Some(count) if count > 0 => count,
        Some(_) => return Ok(ServerObjectiveProfile::disabled()),
        None => {
            if settings.authors_any_besides("Objective", &["Flags"]) {
                return Err(
                    "an [Objective] section must state Objective:Flags alongside its rules"
                        .to_string(),
                );
            }
            return Ok(ServerObjectiveProfile::disabled());
        }
    };
    let flag_settings = FlagProfileSettings {
        spawn: ObjectiveSpawnArea {
            x: settings.required_tile("Objective", "FlagSpawnX")?,
            y: settings.required_tile("Objective", "FlagSpawnY")?,
            radius: settings.required_tile("Objective", "FlagSpawnRadius")?,
        },
        // 0 means "no carry-expiry rule", which the engine honours by never
        // timing a carried flag out (`step_objective_deadlines`).
        carry_timeout_ticks: settings.required_ticks("Objective", "FlagCarryTimeoutTicks")?,
        reset_delay_ticks: settings.required_ticks("Objective", "FlagResetDelayTicks")?,
        reward: settings.required_range(
            "Objective",
            "FlagReward",
            i64::from(i32::MIN),
            i64::from(i32::MAX),
        )? as i32,
        team_limits: ObjectiveTeamLimits {
            min_players: settings.required_capacity("Objective", "FlagMinPlayers")?,
            min_teams: settings.required_capacity("Objective", "FlagMinTeams")?,
            max_players_per_team: settings
                .required_capacity("Objective", "FlagMaxPlayersPerTeam")?,
        },
        policy: FlagPolicy {
            // The reference game's pickup is hull-against-flag-box, so the radii come from
            // this zone's own per-ship settings rather than a second table.
            collision_radius_pixels: flag_collision_radii,
            // The reference game's `CarryFlags` 0 means "no per-player limit"; the engine
            // models that as the whole-flag capacity.
            carry_limit: match settings.optional("Flag", "CarryFlags").unwrap_or(0) {
                0 => MAX_SERVER_FLAGS,
                limit => u16::try_from(limit)
                    .map_err(|_| format!("Flag:CarryFlags = {limit} does not fit u16"))?,
            },
            win_mode: match settings.required_range("Objective", "FlagWinMode", 0, 1)? {
                0 => FlagWinMode::CarryAll,
                _ => FlagWinMode::OwnAllDropped,
            },
            win_delay_ticks: settings.required_ticks("Objective", "FlagWinDelayTicks")?,
            reward_split: match settings.required_range("Objective", "FlagRewardSplit", 0, 1)? {
                0 => FlagRewardSplit::FullPerPlayer,
                _ => FlagRewardSplit::SplitAmongTeam,
            },
            drop_radius_tiles: settings.required_tile("Objective", "FlagDropRadiusTiles")?,
            requested_drop: settings.required_drop_behavior("Objective", "FlagRequestedDrop")?,
            safe_drop: settings.required_drop_behavior("Objective", "FlagSafeDrop")?,
            timeout_drop: settings.required_drop_behavior("Objective", "FlagTimeoutDrop")?,
            death_drop: settings.required_drop_behavior("Objective", "FlagDeathDrop")?,
            friendly_kill_drop: settings
                .required_drop_behavior("Objective", "FlagFriendlyKillDrop")?,
            transfer_overflow_drop: settings
                .required_drop_behavior("Objective", "FlagTransferOverflowDrop")?,
            ship_or_frequency_drop: settings
                .required_drop_behavior("Objective", "FlagShipOrFrequencyDrop")?,
            disconnect_drop: settings.required_drop_behavior("Objective", "FlagDisconnectDrop")?,
            transfer_on_enemy_kill: settings
                .required_bool("Objective", "FlagTransferOnEnemyKill")?,
            transfer_on_friendly_kill: settings
                .required_bool("Objective", "FlagTransferOnFriendlyKill")?,
        },
    };
    let flags = ServerFlagProfile::validate(
        u16::try_from(flag_count)
            .map_err(|_| format!("Objective:Flags = {flag_count} does not fit u16"))?,
        Some(flag_settings),
    )
    .map_err(|error| format!("Objective profile is invalid: {error}"))?;
    Ok(ServerObjectiveProfile {
        flags,
        // Powerballs stay disabled until `[Objective]` can derive them from
        // the zone's authored `[Soccer]` values.
        powerballs: crate::objectives::ServerPowerballProfile::Disabled,
    })
}

impl IniSettings {
    fn required_tile(&self, section: &str, key: &str) -> Result<u16, String> {
        self.required_integer_in(section, key, 1_024)
    }

    fn required_capacity(&self, section: &str, key: &str) -> Result<u16, String> {
        self.required_integer_in(section, key, crate::limits::MAX_PLAYER_CLIENTS as i64)
    }

    fn required_ticks(&self, section: &str, key: &str) -> Result<u32, String> {
        let value = self.required_range(
            section,
            key,
            0,
            i64::from(crate::objectives::MAX_WRAP_SAFE_OBJECTIVE_DELAY_TICKS),
        )?;
        u32::try_from(value)
            .map_err(|_| format!("arena setting {section}:{key} = {value} is too large"))
    }

    fn required_bool(&self, section: &str, key: &str) -> Result<bool, String> {
        Ok(self.required_range(section, key, 0, 1)? == 1)
    }

    fn required_drop_behavior(&self, section: &str, key: &str) -> Result<FlagDropBehavior, String> {
        Ok(match self.required_range(section, key, 0, 3)? {
            0 => FlagDropBehavior::NeutralAtCarrier,
            1 => FlagDropBehavior::OwnedAtCarrier,
            2 => FlagDropBehavior::NeutralAtCenter,
            _ => FlagDropBehavior::OwnedAtCenter,
        })
    }

    fn required_integer_in(&self, section: &str, key: &str, max: i64) -> Result<u16, String> {
        let value = self.required_range(section, key, 0, max)?;
        u16::try_from(value)
            .map_err(|_| format!("arena setting {section}:{key} = {value} does not fit u16"))
    }
}

fn write_ship(
    data: &mut [u8],
    offset: usize,
    settings: &IniSettings,
    ship: &str,
) -> Result<(), String> {
    let u32_fields = [(0, "SuperTime"), (4, "ShieldsTime")];
    for (field_offset, key) in u32_fields {
        put_u32(
            data,
            offset + field_offset,
            settings.ship_required_range(ship, key, 0, u32::MAX as i64)? as u32,
        );
    }

    // BombThrust is signed: a negative value pushes the ship forward when it
    // fires a bomb, as zones such as 43rd Parallel's Lancaster used.
    for (field_offset, key) in [
        (8, "Gravity"),
        (10, "GravityTopSpeed"),
        (72, "BombThrust"),
        (76, "TurretThrustPenalty"),
        (78, "TurretSpeedPenalty"),
    ] {
        put_i16(
            data,
            offset + field_offset,
            settings.ship_required_range(ship, key, i16::MIN as i64, i16::MAX as i64)? as i16,
        );
    }

    let u16_fields = [
        (12, "BulletFireEnergy"),
        (14, "MultiFireEnergy"),
        (16, "BombFireEnergy"),
        (18, "BombFireEnergyUpgrade"),
        (20, "LandmineFireEnergy"),
        (22, "LandmineFireEnergyUpgrade"),
        (24, "BulletSpeed"),
        (26, "BombSpeed"),
        (30, "MultiFireAngle"),
        (32, "CloakEnergy"),
        (34, "StealthEnergy"),
        (36, "AntiWarpEnergy"),
        (38, "XRadarEnergy"),
        (40, "MaximumRotation"),
        (42, "MaximumThrust"),
        (44, "MaximumSpeed"),
        (46, "MaximumRecharge"),
        (48, "MaximumEnergy"),
        (50, "InitialRotation"),
        (52, "InitialThrust"),
        (54, "InitialSpeed"),
        (56, "InitialRecharge"),
        (58, "InitialEnergy"),
        (60, "UpgradeRotation"),
        (62, "UpgradeThrust"),
        (64, "UpgradeSpeed"),
        (66, "UpgradeRecharge"),
        (68, "UpgradeEnergy"),
        (70, "AfterburnerEnergy"),
        (74, "BurstSpeed"),
        (80, "BulletFireDelay"),
        (82, "MultiFireDelay"),
        (84, "BombFireDelay"),
        (86, "LandmineFireDelay"),
        (88, "RocketTime"),
        (90, "InitialBounty"),
        (92, "DamageFactor"),
        (94, "PrizeShareLimit"),
        (96, "AttachBounty"),
        (98, "SoccerThrowTime"),
        (100, "SoccerBallFriction"),
        (102, "SoccerBallProximity"),
        (104, "SoccerBallSpeed"),
    ];
    for (field_offset, key) in u16_fields {
        put_u16(
            data,
            offset + field_offset,
            settings.ship_required_range(ship, key, 0, u16::MAX as i64)? as u16,
        );
    }

    // The Continuum Radius field is an eight-bit pixel count. ASSS and
    // SubspaceServer both copy the config value directly into this bitfield.
    let radius = settings.ship_required_range(ship, "Radius", 0, u8::MAX as i64)? as u16;
    let visibility = (settings.ship_required_range(ship, "SeeBombLevel", 0, 3)? as u16)
        | ((settings.ship_required_range(ship, "DisableFastShooting", 0, 1)? as u16) << 2)
        | ((radius & 0xff) << 3);
    put_u16(data, offset + 28, visibility);

    let byte_fields = [
        (106, "TurretLimit"),
        (107, "BurstShrapnel"),
        (108, "MaxMines"),
        (109, "RepelMax"),
        (110, "BurstMax"),
        (111, "DecoyMax"),
        (112, "ThorMax"),
        (113, "BrickMax"),
        (114, "RocketMax"),
        (115, "PortalMax"),
        (116, "InitialRepel"),
        (117, "InitialBurst"),
        (118, "InitialBrick"),
        (119, "InitialRocket"),
        (120, "InitialThor"),
        (121, "InitialDecoy"),
        (122, "InitialPortal"),
        (123, "BombBounceCount"),
    ];
    for (field_offset, key) in byte_fields {
        data[offset + field_offset] =
            settings.ship_required_range(ship, key, 0, u8::MAX as i64)? as u8;
    }

    let capability = (settings.ship_required_range(ship, "ShrapnelMax", 0, 0x1f)? as u32)
        | ((settings.ship_required_range(ship, "ShrapnelRate", 0, 0x1f)? as u32) << 5)
        | ((settings.ship_required_range(ship, "CloakStatus", 0, 3)? as u32) << 10)
        | ((settings.ship_required_range(ship, "StealthStatus", 0, 3)? as u32) << 12)
        | ((settings.ship_required_range(ship, "XRadarStatus", 0, 3)? as u32) << 14)
        | ((settings.ship_required_range(ship, "AntiWarpStatus", 0, 3)? as u32) << 16)
        | ((settings.ship_required_range(ship, "InitialGuns", 0, 3)? as u32) << 18)
        | ((settings.ship_required_range(ship, "MaxGuns", 0, 3)? as u32) << 20)
        | ((settings.ship_required_range(ship, "InitialBombs", 0, 3)? as u32) << 22)
        | ((settings.ship_required_range(ship, "MaxBombs", 0, 3)? as u32) << 24)
        | ((settings.ship_required_range(ship, "DoubleBarrel", 0, 1)? as u32) << 26)
        | ((settings.ship_required_range(ship, "EmpBomb", 0, 1)? as u32) << 27)
        | ((settings.ship_required_range(ship, "SeeMines", 0, 1)? as u32) << 28);
    put_u32(data, offset + 124, capability);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_strips_comments_and_normalizes_names() {
        let settings = IniSettings::parse("[Team]\nMax-Frequency = 100 ; source note\n").unwrap();
        assert_eq!(settings.required("team", "max_frequency").unwrap(), 100);
    }

    #[test]
    fn checked_in_profiles_are_complete_and_build_without_defaults() {
        // Key counts are pinned per profile so an authored edit is a deliberate
        // change; the packet size proves no builder-side default filled a gap.
        for (text, keys) in [(super::super::EXTREME_ARENA_SETTINGS_TEXT, 819)] {
            let settings = IniSettings::parse(text).unwrap();
            assert_eq!(settings.values.len(), keys);
            assert_eq!(build_arena_settings_packet(text).unwrap().len(), 1428);
        }
    }

    #[test]
    fn chaos_authored_ini_builds_the_complete_production_packet_without_defaults() {
        let authored = build_arena_settings_packet(super::super::CHAOS_ARENA_SETTINGS_TEXT)
            .expect("Chaos must remain editable through the generic disk-profile loader");
        let production = super::super::chaos::build_arena_settings_packet();
        let differences = authored
            .iter()
            .zip(&production)
            .enumerate()
            .filter_map(|(offset, (actual, expected))| {
                (actual != expected).then_some((offset, *actual, *expected))
            })
            .collect::<Vec<_>>();
        assert!(
            differences.is_empty(),
            "generic/production packet byte differences: {differences:?}"
        );
    }

    #[test]
    fn only_team_zones_with_a_ball_play_soccer() {
        let ships = SoccerShipSettings {
            proximity: [64; 8],
            speed: [2500; 8],
            friction: [12; 8],
            throw_time: [6000; 8],
        };
        let chaos = server_objective_profile(
            include_str!("../../../../assets/zones/chaos-zone/arena.conf"),
            [16; 8],
            ships,
        )
        .unwrap();
        assert!(chaos.is_disabled());
        let seventeenth = server_objective_profile(
            include_str!("../../../../assets/zones/17th-parallel/arena.conf"),
            [16; 8],
            ships,
        )
        .unwrap();
        assert_eq!(seventeenth.flags.count(), 0, "no carry-flag game");
        let ServerPowerballProfile::Enabled(soccer) = seventeenth.powerballs else {
            panic!("17th Parallel plays soccer");
        };
        assert_eq!(soccer.count(), 1);
        assert_eq!(soccer.spawns[0].x, 512);
        assert_eq!(soccer.reward, -5000);
        assert_eq!(soccer.policy.soccer_mode, 1);
        assert_eq!(soccer.policy.capture_points, 0);
        assert_eq!(soccer.policy.pass_delay_ticks, 20);
        assert_eq!(soccer.policy.pickup_radius_pixels, [64; 8]);
        assert_eq!(soccer.policy.throw_speed, [2500; 8]);
        assert_eq!(soccer.policy.friction_delta, [12; 8]);
        assert_eq!(soccer.policy.carry_timeout_ticks, [6000; 8]);
        assert!(!soccer.policy.require_line_of_sight);
        // The operator opt-in still gates carry flags but not team-zone soccer.
        let gated = crate::objectives::gated_objective_profile(
            false,
            Some(&ServerObjectiveProfile {
                flags: chaos.flags.clone(),
                powerballs: ServerPowerballProfile::Enabled(soccer),
            }),
        );
        assert_eq!(gated.powerballs.count(), 1);
        assert_eq!(gated.flags.count(), 0);
    }

    #[test]
    fn only_17th_parallel_plays_teams_with_turf_payouts() {
        let chaos = server_team_settings(include_str!(
            "../../../../assets/zones/chaos-zone/arena.conf"
        ))
        .unwrap();
        assert_eq!(chaos.teams, 0);
        let extreme = server_team_settings(super::super::EXTREME_ARENA_SETTINGS_TEXT).unwrap();
        assert_eq!(extreme.teams, 0);
        let seventeenth = server_team_settings(include_str!(
            "../../../../assets/zones/17th-parallel/arena.conf"
        ))
        .unwrap();
        assert_eq!(seventeenth.teams, 2);
        assert_eq!(seventeenth.carry_flags, Some(0));
        let territory = seventeenth.territory.unwrap();
        assert_eq!((territory.delay_ticks, territory.min_players), (6000, 2));
        assert_eq!(territory.base_flags, 1);
        let periodic = seventeenth.periodic.unwrap();
        assert_eq!((periodic.delay_ticks, periodic.points), (6000, 43));
        assert!(server_team_settings("[Team]\nDesiredTeams=9\n").is_err());
    }

    #[test]
    fn only_17th_parallel_hides_concealed_players_from_spectators() {
        let rules = |text: &str| {
            server_team_settings(text)
                .unwrap()
                .into_rules(vec![], vec![], &[])
                .spectator_hide_concealed
        };
        assert!(!rules(include_str!(
            "../../../../assets/zones/chaos-zone/arena.conf"
        )));
        assert!(!rules(super::super::EXTREME_ARENA_SETTINGS_TEXT));
        assert!(rules(include_str!(
            "../../../../assets/zones/17th-parallel/arena.conf"
        )));
        // A free-for-all zone can set it too.
        assert!(rules("[Spectator]\nHideConcealed=1\n"));
    }

    #[test]
    fn server_brick_span_is_independent_from_packet_team_max_mines() {
        assert_eq!(
            server_brick_span("[Brick]\nBrickSpan=10\n[Mine]\nTeamMaxMines=231\n").unwrap(),
            10
        );
    }

    #[test]
    fn authored_zero_flag_count_is_the_documented_objective_off_switch() {
        // The arena INI documents `Flags = 0` as "runs no objectives". That
        // has to stay a loadable zone: an off switch that instead fails the
        // profile makes the embedded zone panic at boot.
        let text = "[Objective]\nFlags=0\nFlagSpawnX=512\nFlagSpawnY=512\nFlagWinMode=1\n";
        assert!(
            server_objective_profile(text, [16; 8], SoccerShipSettings::default())
                .expect("Flags=0 must disable objectives, not fail the zone")
                .is_disabled()
        );
    }

    #[test]
    fn objective_rules_without_a_flag_count_are_rejected_not_silently_disabled() {
        let error = server_objective_profile(
            "[Objective]\nFlagSpawnY=512\nFlagWinMode=1\n",
            [16; 8],
            SoccerShipSettings::default(),
        )
        .expect_err("an authored [Objective] section must state Objective:Flags");
        assert!(
            error.contains("must state Objective:Flags"),
            "unexpected rejection: {error}"
        );
    }

    #[test]
    fn absent_objective_section_keeps_the_disabled_profile() {
        assert!(
            server_objective_profile(
                "[Team]\nMaxPlayers=32\n",
                [16; 8],
                SoccerShipSettings::default()
            )
            .expect("a zone without the section is valid")
            .is_disabled()
        );
    }

    #[test]
    fn ship_radius_uses_the_full_raw_wire_byte() {
        let text = super::super::EXTREME_ARENA_SETTINGS_TEXT.replacen("Radius=0", "Radius=255", 1);
        let packet = build_arena_settings_packet(&text).unwrap();
        let visibility = u16::from_le_bytes(
            packet[CONTINUUM_SHIP_SETTINGS_OFFSET + 28..CONTINUUM_SHIP_SETTINGS_OFFSET + 30]
                .try_into()
                .unwrap(),
        );

        assert_eq!((visibility >> 3) & 0xff, 255);
    }

    #[test]
    fn maxed_loadout_keeps_bouncing_bullets_unless_a_zone_opts_out() {
        assert!(server_maxed_loadout_bouncing(super::super::EXTREME_ARENA_SETTINGS_TEXT).unwrap());
        assert!(
            server_maxed_loadout_bouncing(include_str!(
                "../../../../assets/zones/chaos-zone/arena.conf"
            ))
            .unwrap()
        );
        assert!(
            !server_maxed_loadout_bouncing(include_str!(
                "../../../../assets/zones/17th-parallel/arena.conf"
            ))
            .unwrap(),
            "17th Parallel earns bouncing bullets as greens"
        );
        assert!(server_maxed_loadout_bouncing("[MaxedLoadout]\nBouncingBullets=1\n").unwrap());
        assert!(server_maxed_loadout_bouncing("[MaxedLoadout]\nBouncingBullets=2\n").is_err());
    }

    #[test]
    fn buying_and_damage_loss_are_opt_in_and_on_for_17th_parallel() {
        use crate::damage_loss::LossItem;
        use crate::server_commands::BuyItem;
        let chaos = include_str!("../../../../assets/zones/chaos-zone/arena.conf");
        let parallel = include_str!("../../../../assets/zones/17th-parallel/arena.conf");
        assert_eq!(server_buy_rules(chaos).unwrap(), None);
        assert_eq!(server_damage_loss_rules(chaos).unwrap(), None);
        let buy = server_buy_rules(parallel)
            .unwrap()
            .expect("17th sells items");
        assert_eq!(buy.items.len(), BuyItem::ALL.len());
        let bounce = buy.terms(BuyItem::Bounce).unwrap();
        assert_eq!((bounce.price, bounce.min_bounty), (8000, 80));
        assert_eq!(bounce.cooldown, std::time::Duration::from_secs(60));
        assert_eq!(buy.terms(BuyItem::Rocket).unwrap().extra_ships, 0xff);
        assert_eq!(buy.terms(BuyItem::Brick).unwrap().extra_ships, 0b11);
        assert_eq!(buy.terms(BuyItem::XRadar).unwrap().extra_ships, 0b1010);
        assert_eq!(buy.terms(BuyItem::Thor).unwrap().extra_ships, 0);
        let loss = server_damage_loss_rules(parallel)
            .unwrap()
            .expect("17th loses items");
        assert_eq!((loss.energy_percent, loss.max_chance_per_mille), (50, 100));
        assert_eq!(loss.items, LossItem::ALL.to_vec());
        assert!(server_buy_rules("[Buy]\nRocketBounty=5\n").is_err());
        assert!(server_buy_rules("[Buy]\nRocketPrice=5\nRocketExtraShips=9\n").is_err());
        assert!(server_damage_loss_rules("[DamageLoss]\nEnergyPercent=0\n").is_err());
        assert!(server_damage_loss_rules("[DamageLoss]\nBounce=2\n").is_err());
    }

    #[test]
    fn negative_bomb_thrust_is_a_signed_forward_push() {
        let bomb_thrust = |packet: &[u8]| {
            i16::from_le_bytes(
                packet[CONTINUUM_SHIP_SETTINGS_OFFSET + 72..CONTINUUM_SHIP_SETTINGS_OFFSET + 74]
                    .try_into()
                    .unwrap(),
            )
        };
        let base = super::super::EXTREME_ARENA_SETTINGS_TEXT;
        let start = base
            .find("BombThrust=")
            .expect("Warbird authors BombThrust");
        let end = start + base[start..].find('\n').unwrap();
        let with = |value: &str| format!("{}BombThrust={value}{}", &base[..start], &base[end..]);

        assert_eq!(
            bomb_thrust(&build_arena_settings_packet(&with("-1500")).unwrap()),
            -1500
        );
        assert_eq!(
            bomb_thrust(&build_arena_settings_packet(&with("1200")).unwrap()),
            1200
        );
        for out_of_range in ["-32769", "32768", "40000"] {
            assert!(
                build_arena_settings_packet(&with(out_of_range)).is_err(),
                "{out_of_range}"
            );
        }
    }

    #[test]
    fn packet_builder_does_not_silently_default_missing_profile_values() {
        assert!(build_arena_settings_packet("[Bullet]\nExactDamage=1\n").is_err());
    }

    #[test]
    fn profile_numbers_and_brick_span_are_checked_without_lossy_wrapping() {
        assert!(IniSettings::parse("[Brick]\nBrickSpan=not-a-number\n").is_err());
        for value in ["-1", "0", "256", "999999999999999999999999"] {
            assert!(
                server_brick_span(&format!("[Brick]\nBrickSpan={value}\n")).is_err(),
                "BrickSpan={value} must fail"
            );
        }

        let byte_overflow = super::super::EXTREME_ARENA_SETTINGS_TEXT.replacen(
            "TeamMaxMines=21",
            "TeamMaxMines=256",
            1,
        );
        assert!(build_arena_settings_packet(&byte_overflow).is_err());

        let short_overflow = super::super::EXTREME_ARENA_SETTINGS_TEXT.replacen(
            "BombExplodeDelay=30",
            "BombExplodeDelay=32768",
            1,
        );
        assert!(build_arena_settings_packet(&short_overflow).is_err());

        let bit_overflow = super::super::EXTREME_ARENA_SETTINGS_TEXT.replacen(
            "SeeBombLevel=0",
            "SeeBombLevel=4",
            1,
        );
        assert!(build_arena_settings_packet(&bit_overflow).is_err());
    }
}
