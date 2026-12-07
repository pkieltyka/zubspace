use super::*;
use crate::team_play::{FlagPayout, ZoneTeamRules, balanced_team, step_turf_with_rules};

fn bot_state(bots: usize) -> ServerState {
    let mut state = ServerState::new(ServerConfig {
        bot_count: bots,
        ..ServerConfig::from_env_args(["zubspace_server".to_string()]).unwrap()
    });
    state.initialize_configured_bots();
    state
}

fn turf_rules(flags: Vec<(u16, u16)>) -> ZoneTeamRules {
    ZoneTeamRules {
        teams: 2,
        turf_flags: flags,
        periodic: Some(FlagPayout {
            delay_ticks: 6000,
            min_players: 2,
            points: 43,
            base_flags: 1,
        }),
        territory: Some(FlagPayout {
            delay_ticks: 6000,
            min_players: 2,
            points: 240,
            base_flags: 1,
        }),
        goal_tiles: Vec::new(),
        goal_routes: Vec::new(),
        turf_routes: Vec::new(),
        hub_route: Default::default(),
        spectator_hide_concealed: false,
    }
}

fn place_bot(state: &mut ServerState, index: usize, frequency: u16, x: f32, y: f32) -> u16 {
    let bot = &mut state.bots[index];
    bot.player.frequency = frequency;
    bot.x = x;
    bot.y = y;
    bot.player.id
}

#[test]
fn shipped_free_for_all_zones_have_no_team_rules_and_bots_keep_their_own_frequency() {
    let state = bot_state(3);
    assert!(!state.zone_map().team_rules.team_play());
    assert!(crate::team_play::zone_free_for_all(&state));
    for bot in &state.bots {
        assert_eq!(bot.player.frequency, bot.player.id);
    }
    assert!(!crate::team_play::frequency_change_allowed(&state, 1));
}

#[test]
fn joiners_go_to_the_smaller_team() {
    let mut state = bot_state(3);
    for (index, frequency) in [0, 0, 1].into_iter().enumerate() {
        state.bots[index].player.frequency = frequency;
    }
    assert_eq!(balanced_team(&state, u16::MAX, 2), 1);
    state.bots[2].player.frequency = 0;
    assert_eq!(balanced_team(&state, u16::MAX, 2), 1);
    for bot in &mut state.bots {
        bot.player.frequency = 1;
    }
    assert_eq!(balanced_team(&state, u16::MAX, 2), 0);
    // A player being reassigned is not counted against their own team.
    let id = state.bots[0].player.id;
    assert_eq!(balanced_team(&state, id, 2), 0);
}

#[test]
fn touching_a_turf_flag_claims_it_for_the_team_and_it_survives_without_the_ship() {
    let mut state = bot_state(2);
    // Flag tiles far from the bots' spawn ring, in open space of the Chaos map.
    let rules = turf_rules(vec![(300, 300), (700, 700)]);
    let west = place_bot(&mut state, 0, 0, 300.0 * 16.0 + 8.0, 300.0 * 16.0 + 8.0);
    let _east = place_bot(&mut state, 1, 1, 100.0 * 16.0, 100.0 * 16.0);

    let packets = step_turf_with_rules(&mut state, &rules, 100);
    assert_eq!(state.turf.owners(), &[0, u16::MAX]);
    assert!(packets.contains(&crate::objectives::flag_claim_packet(0, west)));
    assert!(packets.contains(&crate::team_play::turf_flag_update_packet(&[0, u16::MAX])));

    // Moving away keeps the flag; touching it again claims nothing new.
    assert!(step_turf_with_rules(&mut state, &rules, 101).is_empty());
    state.bots[0].x = 50.0 * 16.0;
    assert!(step_turf_with_rules(&mut state, &rules, 102).is_empty());
    assert_eq!(state.turf.owners(), &[0, u16::MAX]);

    // The other team takes it over by touching it.
    state.bots[1].x = 300.0 * 16.0 + 8.0;
    state.bots[1].y = 300.0 * 16.0 + 8.0;
    step_turf_with_rules(&mut state, &rules, 103);
    assert_eq!(state.turf.owners(), &[1, u16::MAX]);
}

#[test]
fn every_reward_delay_pays_each_member_of_a_flag_holding_team() {
    let mut state = bot_state(3);
    let rules = turf_rules(vec![(300, 300), (310, 300), (700, 700)]);
    place_bot(&mut state, 0, 0, 300.0 * 16.0 + 8.0, 300.0 * 16.0 + 8.0);
    place_bot(&mut state, 1, 0, 310.0 * 16.0 + 8.0, 300.0 * 16.0 + 8.0);
    place_bot(&mut state, 2, 1, 100.0 * 16.0, 100.0 * 16.0);
    let start = 1_000;
    step_turf_with_rules(&mut state, &rules, start);
    assert_eq!(state.turf.owners(), &[0, 0, u16::MAX]);
    let points = |state: &ServerState| {
        state
            .bots
            .iter()
            .map(|bot| bot.player.flag_points)
            .collect::<Vec<_>>()
    };
    assert_eq!(points(&state), vec![0, 0, 0]);
    // Not yet due.
    step_turf_with_rules(&mut state, &rules, start + 5_999);
    assert_eq!(points(&state), vec![0, 0, 0]);
    // Due: 2 flags x (43 + 240) to each team-0 member; team 1 holds none.
    let packets = step_turf_with_rules(&mut state, &rules, start + 6_000);
    assert_eq!(points(&state), vec![566, 566, 0]);
    assert!(packets.contains(&crate::team_play::flag_reward_packet(&[(0, 86)])));
    assert!(packets.contains(&crate::team_play::flag_reward_packet(&[(0, 480)])));
    // And again a minute later.
    step_turf_with_rules(&mut state, &rules, start + 12_000);
    assert_eq!(points(&state), vec![1132, 1132, 0]);
}

#[test]
fn payouts_wait_for_the_minimum_players() {
    let mut state = bot_state(1);
    let rules = turf_rules(vec![(300, 300)]);
    place_bot(&mut state, 0, 0, 300.0 * 16.0 + 8.0, 300.0 * 16.0 + 8.0);
    step_turf_with_rules(&mut state, &rules, 0);
    step_turf_with_rules(&mut state, &rules, 6_000);
    assert_eq!(
        state.bots[0].player.flag_points, 0,
        "one player is below the minimum of two"
    );
}
