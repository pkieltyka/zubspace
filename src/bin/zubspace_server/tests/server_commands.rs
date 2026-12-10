use super::*;
use crate::server_commands::{BuyItem, BuyRules, BuyTerms, buy_menu, run_with_rules};

fn arena_messages(rx: &mpsc::Receiver<Vec<u8>>) -> Vec<String> {
    rx.try_iter()
        .filter_map(|packet| crate::reliable::reliable_payload(&packet).map(<[u8]>::to_vec))
        .filter(|payload| payload.first() == Some(&0x07) && payload.get(1) == Some(&0))
        .map(|payload| String::from_utf8_lossy(&payload[5..payload.len() - 1]).into_owned())
        .collect()
}

#[test]
fn question_mark_lines_are_answered_privately_and_never_relayed() {
    let state = Arc::new(Mutex::new(ServerState::default()));
    let (tx_a, rx_a) = mpsc::channel();
    let (tx_b, rx_b) = mpsc::channel();
    let alpha = register_connection(&state, tx_a);
    let beta = register_connection(&state, tx_b);
    join_arena(&state, alpha, 0);
    join_arena(&state, beta, 0);
    drain_available(&rx_a);
    drain_available(&rx_b);

    let mut request = vec![CHAT_MESSAGE_REQUEST, 2, 0, 0, 0];
    request.extend(b"?nosuch");
    request.push(0);
    crate::player_events::relay_chat_at(&state, alpha, &request, Instant::now());
    let replies = arena_messages(&rx_a);
    assert_eq!(
        replies.first().map(String::as_str),
        Some("Unknown command ?nosuch.")
    );
    assert!(
        rx_b.try_recv().is_err(),
        "a command never reaches other players"
    );

    // Team chat commands are commands too; ordinary chat still relays.
    let mut team = vec![CHAT_MESSAGE_REQUEST, 3, 0, 0, 0];
    team.extend(b"?help");
    team.push(0);
    crate::player_events::relay_chat_at(
        &state,
        alpha,
        &team,
        Instant::now() + Duration::from_secs(1),
    );
    assert!(!arena_messages(&rx_a).is_empty());
    assert!(rx_b.try_recv().is_err());
    crate::player_events::relay_chat_at(
        &state,
        alpha,
        &[CHAT_MESSAGE_REQUEST, 2, 0, 0, 0, b'h', b'i', 0],
        Instant::now() + Duration::from_secs(2),
    );
    assert_eq!(
        read_reliable_payload_from_channel(&rx_b),
        [
            CHAT_PACKET,
            CHAT_TYPE_PUBLIC,
            0,
            alpha as u8,
            0,
            b'h',
            b'i',
            0
        ]
    );
}

fn buy_rules() -> BuyRules {
    BuyRules {
        items: vec![
            BuyTerms {
                item: BuyItem::Rocket,
                price: 500,
                min_bounty: 20,
                extra_ships: 0xff,
                limit: 1,
                cooldown: Duration::from_secs(60),
            },
            BuyTerms {
                item: BuyItem::Bounce,
                price: 8000,
                min_bounty: 80,
                extra_ships: 0,
                limit: 1,
                cooldown: Duration::from_secs(60),
            },
        ],
    }
}

#[test]
fn buying_checks_bounty_points_capacity_and_cooldown() {
    let state = Arc::new(Mutex::new(ServerState::default()));
    let (tx, _rx) = mpsc::channel();
    let id = register_connection(&state, tx);
    join_arena(&state, id, 0);
    let rules = buy_rules();
    let now = Instant::now();
    let mut guard = state.lock().unwrap();
    {
        let client = guard.clients.get_mut(&id).unwrap();
        client.player_identity = Some("buyer".into());
        client.player.ship = 0;
        client.alive = true;
        client.server_bounty = 10;
        client.player.kill_points = 300;
        client.player.flag_points = 300;
        client.server_weapons = Default::default();
    }
    let mut buy = |guard: &mut ServerState, item: &str, at: Instant| {
        run_with_rules(guard, id, &format!("?buy={item}"), at, Some(&rules)).join(" | ")
    };

    let reply = buy(&mut guard, "rocket", now);
    assert!(reply.contains("bounty of 20"), "{reply}");
    guard.clients.get_mut(&id).unwrap().server_bounty = 25;
    let revision = guard.clients[&id].server_prize_state_revision;
    let reply = buy(&mut guard, "rocket", now);
    assert!(
        reply.starts_with("Bought a rocket for 500 points (100 left)"),
        "{reply}"
    );
    let client = &guard.clients[&id];
    assert_eq!(client.server_weapons.rockets, 1);
    assert_ne!(client.server_prize_state_revision, revision);
    // Flag points (turf, soccer) are spent first.
    assert_eq!(
        (client.player.flag_points, client.player.kill_points),
        (0, 100)
    );
    let held = client.server_weapons.rockets;

    let reply = buy(&mut guard, "rocket", now);
    if crate::state::weapon_inventory_tuning(0).max_rockets <= held {
        assert!(reply.contains("already carry the most"), "{reply}");
    }
    let client = guard.clients.get_mut(&id).unwrap();
    client.server_weapons.rockets = 0;
    client.player.kill_points = 1000;
    let reply = buy(&mut guard, "rocket", now + Duration::from_secs(30));
    assert!(reply.contains("again in 30 seconds"), "{reply}");
    let reply = buy(&mut guard, "rocket", now + Duration::from_secs(61));
    assert!(reply.starts_with("Bought a rocket"), "{reply}");

    let reply = buy(&mut guard, "bounce", now);
    assert!(reply.contains("bounty of 80"), "{reply}");
    guard.clients.get_mut(&id).unwrap().server_bounty = 90;
    let reply = buy(&mut guard, "bounce", now);
    assert!(reply.contains("costs 8,000 points"), "{reply}");
    let reply = buy(&mut guard, "super", now);
    assert!(reply.contains("no item called"), "{reply}");
    guard.clients.get_mut(&id).unwrap().server_weapons.rockets = 0;
    let menu = run_with_rules(&mut guard, id, "?buy", now, Some(&rules));
    assert!(
        menu.iter()
            .any(|line| line.contains("rocket 500 (bounty 20+)")),
        "{menu:?}"
    );
    assert!(
        run_with_rules(&mut guard, id, "?buy=rocket", now, None)[0].starts_with("Unknown command"),
        "a zone without [Buy] sells nothing"
    );
}

#[test]
fn the_buy_menu_lists_only_what_helps_plus_held_items_damage_can_take() {
    let state = Arc::new(Mutex::new(ServerState::default()));
    let (tx, _rx) = mpsc::channel();
    let id = register_connection(&state, tx);
    join_arena(&state, id, 0);
    let rules = buy_rules();
    let mut guard = state.lock().unwrap();
    let client = guard.clients.get_mut(&id).unwrap();
    client.player.ship = 0;
    client.server_weapons = Default::default();
    let never = |_: BuyItem| false;
    let bounce_lost = |item: BuyItem| item == BuyItem::Bounce;
    let menu = |client: &crate::state::ClientHandle, lose: &dyn Fn(BuyItem) -> bool| {
        buy_menu(&rules, client, lose).join(" | ")
    };

    // Nothing held: the rocket (any ship) is listed; bounce only if native.
    let native_bounce = crate::state::weapon_inventory_tuning(0).max_gun_level > 0;
    let text = menu(&guard.clients[&id], &never);
    assert!(text.contains("rocket 500 (bounty 20+)"), "{text}");
    assert_eq!(text.contains("bounce 8,000"), native_bounce, "{text}");

    // A full rocket count would do nothing, so it is left out.
    let client = guard.clients.get_mut(&id).unwrap();
    client.server_weapons.rockets = 255;
    client.server_weapons.bouncing_bullets = true;
    let text = menu(&guard.clients[&id], &never);
    assert!(!text.contains("rocket"), "{text}");
    assert!(!text.contains("bounce"), "{text}");
    // A held item the zone's damage can take stays, marked.
    let text = menu(&guard.clients[&id], &bounce_lost);
    assert_eq!(
        text.contains("bounce 8,000 (bounty 80+, you have it)"),
        native_bounce,
        "{text}"
    );
    assert!(!text.contains("rocket"), "{text}");
}

#[test]
fn a_green_never_lowers_a_bought_count() {
    let tuning = crate::state::weapon_inventory_tuning(0);
    let mut weapons = crate::authority::WeaponInventory {
        rockets: tuning.max_rockets.saturating_add(1),
        ..Default::default()
    };
    let held = weapons.rockets;
    weapons.apply_prize_effect(tuning, 27);
    assert_eq!(weapons.rockets, held);
}

#[test]
fn a_new_month_clears_points_and_records_and_saves_them() {
    let directory = std::env::temp_dir().join(format!(
        "zubspace-monthly-{}-{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("stats.json");
    let mut state = ServerState::default();
    state.config.stats_file = Some(path.to_string_lossy().into_owned());
    state.config.persistent_points = true;
    state.config.bounty_records = true;
    let arc = Arc::new(Mutex::new(state));
    let (tx, rx) = mpsc::channel();
    let id = register_connection(&arc, tx);
    join_arena(&arc, id, 0);
    drain_available(&rx);
    let mut state = arc.lock().unwrap();
    let november = std::time::UNIX_EPOCH + Duration::from_secs(1_796_083_100);
    crate::monthly::load(&mut state, november).unwrap();
    {
        let client = state.clients.get_mut(&id).unwrap();
        client.player_identity = Some("player-1".into());
        client.player.name = "Ann".into();
        client.player.ship = 4;
        client.player.kill_points = 700;
        client.server_bounty = 150;
    }
    crate::identity::persist_stats_for_client(&mut state, id);
    let now = Instant::now();
    crate::monthly::maintain(&mut state, november, now);
    assert_eq!(state.monthly.bounty_records[4][0].bounty, 150);
    let announced = arena_messages(&rx);
    assert!(
        announced
            .iter()
            .any(|line| line == "New Terrier bounty record: Ann reached 150."),
        "{announced:?}"
    );
    crate::monthly::maintain(&mut state, november, now + Duration::from_secs(3));
    let saved = crate::monthly::parse_stats(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.points["player-1"].kill_points, 700);
    assert_eq!(saved.bounty_records[4][0].name, "Ann");

    // A restart in the same month restores both.
    state.identity_stats.clear();
    state.monthly = Default::default();
    crate::monthly::load(&mut state, november).unwrap();
    assert_eq!(state.identity_stats["player-1"].kill_points, 700);
    assert_eq!(state.monthly.bounty_records[4][0].bounty, 150);

    // Midnight UTC on 1 December starts the month again.
    let december = std::time::UNIX_EPOCH + Duration::from_secs(1_796_083_200);
    state.clients.get_mut(&id).unwrap().server_bounty = 0;
    crate::monthly::maintain(&mut state, december, now + Duration::from_secs(4));
    assert_eq!(state.clients[&id].player.kill_points, 0);
    assert!(state.identity_stats.is_empty());
    assert!(state.monthly.bounty_records.iter().all(Vec::is_empty));
    assert!(
        arena_messages(&rx)
            .iter()
            .any(|line| line.starts_with("A new month has begun: December 2026"))
    );
    crate::monthly::maintain(&mut state, december, now + Duration::from_secs(7));
    let saved = crate::monthly::parse_stats(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        saved.period,
        Some(crate::monthly::Period {
            year: 2026,
            month: 12
        })
    );
    assert!(saved.points.is_empty());

    // A file from an earlier month loads as an empty month.
    state
        .identity_stats
        .insert("player-1".into(), Default::default());
    let january = std::time::UNIX_EPOCH + Duration::from_secs(1_798_761_600);
    state.identity_stats.clear();
    crate::monthly::load(&mut state, january).unwrap();
    assert!(state.identity_stats.is_empty());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_name_belongs_to_its_first_player_for_the_month() {
    use crate::identity::{LoginAdmissionError, admit_player_login};
    let directory = std::env::temp_dir().join(format!(
        "zubspace-names-{}-{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("stats.json");
    let mut state = ServerState::default();
    state.config.stats_file = Some(path.to_string_lossy().into_owned());
    state.config.persistent_points = true;
    let november = std::time::UNIX_EPOCH + Duration::from_secs(1_796_083_100);
    crate::monthly::load(&mut state, november).unwrap();
    let state = Arc::new(Mutex::new(state));
    let connect = |state: &Arc<Mutex<ServerState>>| {
        let (tx, _rx) = mpsc::channel();
        register_connection(state, tx)
    };
    let (ann, other) = ("100000000001", "100000000002");

    let first = connect(&state);
    assert_eq!(
        admit_player_login(&state, first, ann.into(), "Ann".into()),
        Ok(())
    );
    state.lock().unwrap().clients.remove(&first);

    // Offline, the name still belongs to its first player, in any case.
    let thief = connect(&state);
    assert_eq!(
        admit_player_login(&state, thief, other.into(), "aNN".into()),
        Err(LoginAdmissionError::NameClaimed)
    );
    assert_eq!(
        LoginAdmissionError::NameClaimed.code(),
        "ZUBSPACE_NAME_CLAIMED"
    );
    let back = connect(&state);
    assert_eq!(
        admit_player_login(&state, back, ann.into(), "ANN".into()),
        Ok(())
    );
    state.lock().unwrap().clients.remove(&back);

    // Taking a new name frees the old one.
    let renamed = connect(&state);
    assert_eq!(
        admit_player_login(&state, renamed, ann.into(), "Bea".into()),
        Ok(())
    );
    assert_eq!(
        admit_player_login(&state, thief, other.into(), "Ann".into()),
        Ok(())
    );

    // Claims are saved and loaded with the month's stats.
    let mut guard = state.lock().unwrap();
    crate::monthly::save(&mut guard);
    let saved = crate::monthly::parse_stats(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.name_claims["ann"], other);
    assert_eq!(saved.name_claims["bea"], ann);
    assert_eq!(saved.name_claims.len(), 2);

    // A new month keeps only the names of players online.
    guard.clients.get_mut(&renamed).unwrap().joined = true;
    guard.clients.get_mut(&thief).unwrap().joined = false;
    let december = std::time::UNIX_EPOCH + Duration::from_secs(1_796_083_200);
    crate::monthly::maintain(&mut guard, december, Instant::now());
    assert_eq!(guard.monthly.name_claims.len(), 1);
    assert_eq!(guard.monthly.name_claims["bea"], ann);

    // Without monthly stats, names are never held.
    guard.config.stats_file = None;
    assert!(!crate::monthly::name_claimed_by_other(&guard, "Bea", other));
    drop(guard);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn points_survive_a_stop_and_restart_into_a_missing_folder() {
    // The file's folder does not exist yet (a fresh checkout's local/stats),
    // and the server stops before the two-second save delay has passed.
    let directory = std::env::temp_dir().join(format!(
        "zubspace-stop-{}-{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    let path = directory.join("stats").join("17th-parallel.json");
    let config = |state: &mut ServerState| {
        state.config.stats_file = Some(path.to_string_lossy().into_owned());
        state.config.persistent_points = true;
    };
    let november = std::time::UNIX_EPOCH + Duration::from_secs(1_796_083_100);
    let identity = "100000000001";

    let mut state = ServerState::default();
    config(&mut state);
    crate::monthly::load(&mut state, november).unwrap();
    let stats = crate::state::PlayerStats {
        assists: 0,
        kill_points: 1234,
        flag_points: 567,
        wins: 8,
        losses: 9,
    };
    state.identity_stats.insert(identity.to_string(), stats);
    crate::monthly::points_changed(&mut state);
    crate::monthly::save_pending(&mut state);
    assert!(path.exists(), "stopping writes the unsaved change");

    let mut restarted = ServerState::default();
    config(&mut restarted);
    crate::monthly::load(&mut restarted, november).unwrap();
    assert_eq!(restarted.identity_stats.get(identity), Some(&stats));
    let _ = std::fs::remove_dir_all(&directory);
}
