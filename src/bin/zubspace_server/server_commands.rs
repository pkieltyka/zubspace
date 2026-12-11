//! Server chat commands: any chat line that starts with `?`.
//!
//! A `?` line is never relayed as chat. The server answers only the sender,
//! with arena messages (chat type 0, no sender name). `?bounty` and `?buy` are
//! opt-in: `?bounty` needs `bounty_records`, `?buy` a `[Buy]` section in the
//! zone's arena.conf.
use std::time::{Duration, Instant};

use crate::monthly::{BOUNTY_RECORDS_PER_SHIP, SHIP_NAMES};
use crate::state::ServerState;

pub(crate) const CHAT_TYPE_ARENA: u8 = 0;
const CHAT_PACKET: u8 = 0x07;

pub(crate) fn is_command(message: &str) -> bool {
    message.trim_start().starts_with('?')
}

/// An arena message: chat type 0 from no player, shown without a name.
pub(crate) fn arena_message(text: &str) -> Vec<u8> {
    let text = text
        .chars()
        .take(crate::chat_limits::CHAT_MAX_CHARS)
        .collect::<String>();
    let mut packet = Vec::with_capacity(6 + text.len());
    packet.push(CHAT_PACKET);
    packet.push(CHAT_TYPE_ARENA);
    packet.push(0);
    packet.extend(0_u16.to_le_bytes());
    packet.extend(text.as_bytes());
    packet.push(0);
    packet
}

/// Run a `?` command for `sender_id` and send them the answer.
pub(crate) fn handle(state: &mut ServerState, sender_id: u16, message: &str, now: Instant) {
    let lines = run(state, sender_id, message, now);
    tracing::info!(
        event = "server_command",
        player_id = sender_id,
        command = %message.trim().chars().take(64).collect::<String>(),
        "server chat command"
    );
    if let Some(client) = state.clients.get_mut(&sender_id) {
        for line in lines {
            crate::reliable::send_reliable_payload(client, &arena_message(&line));
        }
    }
}

/// The reply lines for one command.
pub(crate) fn run(
    state: &mut ServerState,
    sender_id: u16,
    message: &str,
    now: Instant,
) -> Vec<String> {
    let rules = crate::arena_settings::arena_buy_rules();
    run_with_rules(state, sender_id, message, now, rules.as_ref())
}

/// `run` with the zone's `[Buy]` rules supplied by the caller.
pub(crate) fn run_with_rules(
    state: &mut ServerState,
    sender_id: u16,
    message: &str,
    now: Instant,
    buy_rules: Option<&BuyRules>,
) -> Vec<String> {
    let text = message.trim().trim_start_matches('?').trim();
    let (command, argument) = text
        .split_once(['=', ' '])
        .map(|(command, argument)| (command.trim(), argument.trim()))
        .unwrap_or((text, ""));
    match command.to_ascii_lowercase().as_str() {
        "bounty" if state.config.bounty_records => bounty_lines(state, sender_id, argument),
        "buy" if buy_rules.is_some() => {
            buy(state, sender_id, argument, now, buy_rules.expect("checked"))
        }
        "help" | "commands" | "" => help_lines(state, buy_rules.is_some()),
        _ => {
            let mut lines = vec![format!("Unknown command ?{command}.")];
            lines.extend(help_lines(state, buy_rules.is_some()));
            lines
        }
    }
}

fn help_lines(state: &ServerState, buying: bool) -> Vec<String> {
    let mut server = Vec::new();
    if state.config.bounty_records {
        server.push("?bounty [ship]: this month's bounty records");
    }
    if buying {
        server.push("?buy [item]: buy an item with points");
    }
    let mut lines = Vec::new();
    if !server.is_empty() {
        lines.push(format!("Server commands: {}.", server.join("; ")));
    }
    lines.push("Game commands: ?ping, ?lag, ?status, ?sound, ?music, ?chat, ?voice.".to_string());
    lines
}

fn ship_from_argument(argument: &str) -> Option<u8> {
    let argument = argument.trim().to_ascii_lowercase();
    if let Ok(number) = argument.parse::<u8>() {
        return (1..=8).contains(&number).then(|| number - 1);
    }
    if argument.len() < 2 {
        return None;
    }
    SHIP_NAMES
        .iter()
        .position(|name| name.to_ascii_lowercase().starts_with(&argument))
        .map(|index| index as u8)
}

fn bounty_lines(state: &ServerState, sender_id: u16, argument: &str) -> Vec<String> {
    let period = state.monthly.period;
    let identity = state
        .clients
        .get(&sender_id)
        .and_then(|client| client.player_identity.as_deref());
    if !argument.is_empty() {
        let Some(ship) = ship_from_argument(argument) else {
            return vec![format!(
                "No ship called {argument:?}. Use a name like terrier or a number 1-8."
            )];
        };
        let records = &state.monthly.bounty_records[usize::from(ship)];
        let mut lines = vec![format!(
            "{} bounty records, {} {} (top {BOUNTY_RECORDS_PER_SHIP}):",
            SHIP_NAMES[usize::from(ship)],
            period.month_name(),
            period.year
        )];
        if records.is_empty() {
            lines.push("  None yet this month.".to_string());
        }
        for (place, record) in records.iter().enumerate() {
            let you = if Some(record.identity.as_str()) == identity {
                "  (you)"
            } else {
                ""
            };
            lines.push(format!(
                "  {:>2}. {:>5}  {}{you}",
                place + 1,
                record.bounty,
                record.name
            ));
        }
        return lines;
    }
    let mut lines = vec![format!(
        "Bounty records, {} {} (?bounty <ship> for the top {BOUNTY_RECORDS_PER_SHIP}):",
        period.month_name(),
        period.year
    )];
    for (ship, name) in SHIP_NAMES.iter().enumerate() {
        let records = &state.monthly.bounty_records[ship];
        let line = match records.first() {
            Some(top) => {
                let yours = identity.and_then(|identity| {
                    records
                        .iter()
                        .position(|record| record.identity == identity)
                        .filter(|&place| place > 0)
                        .map(|place| (place + 1, records[place].bounty))
                });
                let you = if Some(top.identity.as_str()) == identity {
                    "  (you)".to_string()
                } else if let Some((place, bounty)) = yours {
                    format!("  (you: #{place}, {bounty})")
                } else {
                    String::new()
                };
                format!("  {name:<10} {:>5}  {}{you}", top.bounty, top.name)
            }
            None => format!("  {name:<10}     -"),
        };
        lines.push(line);
    }
    lines
}

/// Items `?buy` can sell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum BuyItem {
    Bounce,
    MultiFire,
    Burst,
    Repel,
    Decoy,
    Thor,
    Brick,
    Rocket,
    Portal,
    Stealth,
    Cloak,
    XRadar,
    AntiWarp,
}

impl BuyItem {
    pub(crate) const ALL: [Self; 13] = [
        Self::Bounce,
        Self::MultiFire,
        Self::Burst,
        Self::Repel,
        Self::Decoy,
        Self::Thor,
        Self::Brick,
        Self::Rocket,
        Self::Portal,
        Self::Stealth,
        Self::Cloak,
        Self::XRadar,
        Self::AntiWarp,
    ];

    /// The `[Buy]` key prefix and the word players type.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Bounce => "Bounce",
            Self::MultiFire => "MultiFire",
            Self::Burst => "Burst",
            Self::Repel => "Repel",
            Self::Decoy => "Decoy",
            Self::Thor => "Thor",
            Self::Brick => "Brick",
            Self::Rocket => "Rocket",
            Self::Portal => "Portal",
            Self::Stealth => "Stealth",
            Self::Cloak => "Cloak",
            Self::XRadar => "XRadar",
            Self::AntiWarp => "AntiWarp",
        }
    }

    fn display(self) -> &'static str {
        match self {
            Self::Bounce => "bouncing bullets",
            Self::MultiFire => "multifire",
            Self::Burst => "a burst",
            Self::Repel => "a repel",
            Self::Decoy => "a decoy",
            Self::Thor => "a thor",
            Self::Brick => "a brick",
            Self::Rocket => "a rocket",
            Self::Portal => "a portal",
            Self::Stealth => "stealth",
            Self::Cloak => "cloak",
            Self::XRadar => "X-radar",
            Self::AntiWarp => "antiwarp",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        let word = word
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_', ' '], "");
        let word = match word.as_str() {
            "bounce" | "bouncing" | "bouncingbullets" | "bounces" => "bounce",
            "multi" | "mf" => "multifire",
            "xradar" | "radar" | "xr" => "xradar",
            "aw" | "anti" => "antiwarp",
            "rockets" => "rocket",
            "decoys" => "decoy",
            "bricks" => "brick",
            "thors" => "thor",
            "bursts" => "burst",
            "repels" => "repel",
            "portals" => "portal",
            other => other,
        }
        .to_string();
        Self::ALL
            .into_iter()
            .find(|item| item.key().to_ascii_lowercase() == word)
    }

    fn is_count(self) -> bool {
        matches!(
            self,
            Self::Burst
                | Self::Repel
                | Self::Decoy
                | Self::Thor
                | Self::Brick
                | Self::Rocket
                | Self::Portal
        )
    }
}

/// One item's terms in the zone's `[Buy]` section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BuyTerms {
    pub(crate) item: BuyItem,
    /// Points the item costs.
    pub(crate) price: u32,
    /// The bounty a player needs to buy it.
    pub(crate) min_bounty: u16,
    /// Bit `n` set: ship `n` (zero-based) may buy it even though its own
    /// settings give it none.
    pub(crate) extra_ships: u8,
    /// Most of a counted item a ship may carry when its own settings allow
    /// none (`<Item>Limit`, default 1).
    pub(crate) limit: u8,
    pub(crate) cooldown: Duration,
}

/// A zone's `[Buy]` section; its presence turns `?buy` on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuyRules {
    pub(crate) items: Vec<BuyTerms>,
}

impl BuyRules {
    pub(crate) fn terms(&self, item: BuyItem) -> Option<BuyTerms> {
        self.items.iter().copied().find(|terms| terms.item == item)
    }
}

/// Ship digits ("12" = Warbird and Javelin) as a zero-based ship bit mask.
pub(crate) fn ship_digits_mask(value: i64) -> Result<u8, String> {
    if value < 0 {
        return Err(format!("ship list {value} must list ship digits 1-8"));
    }
    let mut mask = 0_u8;
    for digit in value.to_string().chars() {
        let ship = digit.to_digit(10).unwrap_or(0);
        if !(1..=8).contains(&ship) {
            return Err(format!("ship list {value} must list ship digits 1-8"));
        }
        mask |= 1 << (ship - 1);
    }
    Ok(mask)
}

/// Whether `ship`'s own settings give it `item`, and the most it may carry.
fn native_capacity(item: BuyItem, ship: u8) -> u8 {
    let weapons = crate::state::weapon_inventory_tuning(ship);
    let status = crate::state::status_inventory_tuning(ship);
    let flag = |available: bool| u8::from(available);
    match item {
        BuyItem::Bounce | BuyItem::MultiFire => flag(weapons.max_gun_level > 0),
        BuyItem::Burst => weapons.max_bursts,
        BuyItem::Repel => weapons.max_repels,
        BuyItem::Decoy => weapons.max_decoys,
        BuyItem::Thor => weapons.max_thors,
        BuyItem::Brick => weapons.max_bricks,
        BuyItem::Rocket => weapons.max_rockets,
        BuyItem::Portal => weapons.max_portals,
        BuyItem::Stealth => flag(status.stealth_available),
        BuyItem::Cloak => flag(status.cloak_available),
        BuyItem::XRadar => flag(status.xradar_available),
        BuyItem::AntiWarp => flag(status.antiwarp_available),
    }
}

/// How many of `item` `ship` may hold when bought; 0 when it cannot buy it.
fn buy_capacity(terms: BuyTerms, ship: u8) -> u8 {
    let native = native_capacity(terms.item, ship);
    if native > 0 {
        native
    } else if terms.extra_ships & (1 << ship) != 0 {
        if terms.item.is_count() {
            terms.limit.max(1)
        } else {
            1
        }
    } else {
        0
    }
}

fn spendable_points(player: &crate::state::PlayerSummary) -> u64 {
    u64::from(player.kill_points) + u64::from(player.flag_points)
}

fn format_points(points: u64) -> String {
    let digits = points.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn buy(
    state: &mut ServerState,
    sender_id: u16,
    argument: &str,
    now: Instant,
    rules: &BuyRules,
) -> Vec<String> {
    let Some(client) = state.clients.get(&sender_id) else {
        return Vec::new();
    };
    let ship = client.player.ship;
    if argument.is_empty() {
        return buy_menu(rules, client, &|item| could_lose(item, client.player.ship));
    }
    let Some(item) = BuyItem::parse(argument) else {
        return vec![format!(
            "There is no item called {argument:?}. Type ?buy for the list."
        )];
    };
    let Some(terms) = rules.terms(item) else {
        return vec![format!(
            "{} is not for sale here.",
            capitalized(item.display())
        )];
    };
    if !client.joined || ship >= 8 || !client.alive {
        return vec!["You can buy items only while flying a ship.".to_string()];
    }
    let capacity = buy_capacity(terms, ship);
    if capacity == 0 {
        return vec![format!(
            "{} cannot carry {}.",
            SHIP_NAMES[usize::from(ship)],
            item.display()
        )];
    }
    let held = held(client, item);
    if held >= capacity {
        return vec![if item.is_count() {
            format!(
                "You already carry the most your {} can hold ({capacity}).",
                SHIP_NAMES[usize::from(ship)]
            )
        } else {
            format!("You already have {}.", item.display())
        }];
    }
    if client.server_bounty < terms.min_bounty {
        return vec![format!(
            "You need a bounty of {} to buy {} (yours is {}).",
            terms.min_bounty,
            item.display(),
            client.server_bounty
        )];
    }
    let points = spendable_points(&client.player);
    if points < u64::from(terms.price) {
        return vec![format!(
            "{} costs {} points; you have {}.",
            capitalized(item.display()),
            format_points(u64::from(terms.price)),
            format_points(points)
        )];
    }
    let Some(identity) = client.player_identity.clone() else {
        return vec!["You can buy items once you have joined.".to_string()];
    };
    let key = (identity, item);
    if let Some(last) = state.buy_cooldowns.get(&key) {
        let elapsed = now.saturating_duration_since(*last);
        if elapsed < terms.cooldown {
            let wait = (terms.cooldown - elapsed).as_secs().max(1);
            return vec![format!(
                "You can buy {} again in {wait} second{}.",
                item.display(),
                if wait == 1 { "" } else { "s" }
            )];
        }
    }
    state
        .buy_cooldowns
        .retain(|_, last| now.saturating_duration_since(*last) < Duration::from_secs(3600));
    state.buy_cooldowns.insert(key, now);
    let client = state.clients.get_mut(&sender_id).expect("checked above");
    grant(client, item);
    client.advance_server_prize_state_revision();
    // Spend flag points (turf, soccer) before kill points.
    let mut price = terms.price;
    let from_flags = price.min(client.player.flag_points);
    client.player.flag_points -= from_flags;
    price -= from_flags;
    client.player.kill_points = client.player.kill_points.saturating_sub(price);
    let score = crate::roster::score_update(&client.player);
    let remaining = spendable_points(&client.player);
    for recipient in state.clients.values_mut().filter(|client| client.joined) {
        crate::reliable::send_reliable_payload(recipient, &score);
    }
    crate::identity::persist_stats_for_client(state, sender_id);
    tracing::info!(
        event = "buy",
        player_id = sender_id,
        ship,
        item = item.key(),
        price = terms.price,
        "player bought an item"
    );
    vec![format!(
        "Bought {} for {} points ({} left).",
        item.display(),
        format_points(u64::from(terms.price)),
        format_points(remaining)
    )]
}

fn capitalized(text: &str) -> String {
    let text = text.strip_prefix("a ").unwrap_or(text);
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn held(client: &crate::state::ClientHandle, item: BuyItem) -> u8 {
    let weapons = &client.server_weapons;
    let status = &client.server_status;
    match item {
        BuyItem::Bounce => u8::from(weapons.bouncing_bullets),
        BuyItem::MultiFire => u8::from(weapons.multifire_capable),
        BuyItem::Burst => weapons.bursts,
        BuyItem::Repel => weapons.repels,
        BuyItem::Decoy => weapons.decoys,
        BuyItem::Thor => weapons.thors,
        BuyItem::Brick => weapons.bricks,
        BuyItem::Rocket => weapons.rockets,
        BuyItem::Portal => weapons.portals,
        BuyItem::Stealth => u8::from(status.stealth_capable),
        BuyItem::Cloak => u8::from(status.cloak_capable),
        BuyItem::XRadar => u8::from(status.xradar_capable),
        BuyItem::AntiWarp => u8::from(status.antiwarp_capable),
    }
}

fn grant(client: &mut crate::state::ClientHandle, item: BuyItem) {
    let weapons = &mut client.server_weapons;
    let status = &mut client.server_status;
    match item {
        BuyItem::Bounce => weapons.bouncing_bullets = true,
        BuyItem::MultiFire => weapons.multifire_capable = true,
        BuyItem::Burst => weapons.bursts = weapons.bursts.saturating_add(1),
        BuyItem::Repel => weapons.repels = weapons.repels.saturating_add(1),
        BuyItem::Decoy => weapons.decoys = weapons.decoys.saturating_add(1),
        BuyItem::Thor => weapons.thors = weapons.thors.saturating_add(1),
        BuyItem::Brick => weapons.bricks = weapons.bricks.saturating_add(1),
        BuyItem::Rocket => weapons.rockets = weapons.rockets.saturating_add(1),
        BuyItem::Portal => weapons.portals = weapons.portals.saturating_add(1),
        BuyItem::Stealth => status.stealth_capable = true,
        BuyItem::Cloak => status.cloak_capable = true,
        BuyItem::XRadar => status.xradar_capable = true,
        BuyItem::AntiWarp => status.antiwarp_capable = true,
    }
}

/// Whether the active zone's damage can take `item` from `ship`: the items
/// `[DamageLoss]` lists when the zone authors it, otherwise any item while the
/// ship's reference `DamageFactor` roll is on.
fn could_lose(item: BuyItem, ship: u8) -> bool {
    if ship >= 8 {
        return false;
    }
    match crate::arena_settings::arena_damage_loss_rules() {
        Some(rules) => rules.items.iter().any(|lost| match lost {
            crate::damage_loss::LossItem::Bounce => item == BuyItem::Bounce,
            crate::damage_loss::LossItem::MultiFire => item == BuyItem::MultiFire,
            crate::damage_loss::LossItem::Proximity | crate::damage_loss::LossItem::Shrapnel => {
                false
            }
        }),
        None => crate::arena_settings::arena_ship_damage_factor(ship) != 0,
    }
}

/// `?buy` with no item: what this ship can buy now and what it costs. Items
/// the ship cannot hold, or already holds as many of as it can, are left out,
/// except held items the zone's damage could take away, which are marked.
pub(crate) fn buy_menu(
    rules: &BuyRules,
    client: &crate::state::ClientHandle,
    could_lose: &dyn Fn(BuyItem) -> bool,
) -> Vec<String> {
    let ship = client.player.ship;
    let mut lines = Vec::new();
    if ship < 8 {
        lines.push(format!(
            "?buy=<item> for your {}. You have {} points and a bounty of {}:",
            SHIP_NAMES[usize::from(ship)],
            format_points(spendable_points(&client.player)),
            client.server_bounty
        ));
    } else {
        lines.push("?buy=<item> (pick a ship to see what it can buy):".to_string());
    }
    let mut entries = Vec::new();
    for terms in &rules.items {
        let mut note = String::new();
        if ship < 8 {
            let capacity = buy_capacity(*terms, ship);
            if capacity == 0 {
                continue;
            }
            if held(client, terms.item) >= capacity {
                if !could_lose(terms.item) {
                    continue;
                }
                note = ", you have it".to_string();
            }
        }
        entries.push(format!(
            "{} {} (bounty {}+{note})",
            terms.item.key().to_ascii_lowercase(),
            format_points(u64::from(terms.price)),
            terms.min_bounty
        ));
    }
    if entries.is_empty() {
        lines.push("  Nothing this ship can use right now.".to_string());
    }
    // Three to a line keeps each line inside a narrow chat window.
    for chunk in entries.chunks(3) {
        lines.push(format!("  {}", chunk.join(", ")));
    }
    if let Some(cooldown) = rules.items.first().map(|terms| terms.cooldown.as_secs()) {
        lines.push(format!(
            "Each item can be bought once every {cooldown} seconds."
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_lines_that_start_with_a_question_mark() {
        assert!(is_command("?buy=bounce"));
        assert!(is_command("  ?bounty"));
        assert!(!is_command("hello ?bounty"));
        assert!(!is_command(""));
    }

    #[test]
    fn arena_messages_have_no_sender() {
        let packet = arena_message("hi");
        assert_eq!(packet, vec![0x07, 0, 0, 0, 0, b'h', b'i', 0]);
    }

    #[test]
    fn items_parse_from_what_players_type() {
        assert_eq!(BuyItem::parse("bounce"), Some(BuyItem::Bounce));
        assert_eq!(BuyItem::parse("X-Radar"), Some(BuyItem::XRadar));
        assert_eq!(BuyItem::parse("rockets"), Some(BuyItem::Rocket));
        assert_eq!(BuyItem::parse("AntiWarp"), Some(BuyItem::AntiWarp));
        assert_eq!(BuyItem::parse("super"), None);
    }

    #[test]
    fn ship_digits_become_a_mask() {
        assert_eq!(ship_digits_mask(12), Ok(0b11));
        assert_eq!(ship_digits_mask(12345678), Ok(0xff));
        assert_eq!(ship_digits_mask(24), Ok(0b1010));
        assert!(ship_digits_mask(19).is_err());
        assert!(ship_digits_mask(-1).is_err());
    }

    #[test]
    fn ships_parse_by_name_prefix_or_number() {
        assert_eq!(ship_from_argument("terrier"), Some(4));
        assert_eq!(ship_from_argument("Terr"), Some(4));
        assert_eq!(ship_from_argument("8"), Some(7));
        assert_eq!(ship_from_argument("9"), None);
        assert_eq!(ship_from_argument("x"), None);
    }

    #[test]
    fn points_format_with_thousands_separators() {
        assert_eq!(format_points(0), "0");
        assert_eq!(format_points(999), "999");
        assert_eq!(format_points(25000), "25,000");
        assert_eq!(format_points(1234567), "1,234,567");
    }
}
