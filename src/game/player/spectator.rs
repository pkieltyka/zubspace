use super::*;

impl Game {
    pub(super) fn toggle_spectator_mode(&mut self) {
        if self.spectator_mode {
            self.leave_spectator_mode();
        } else {
            self.enter_spectator_mode();
        }
    }

    pub(super) fn enter_spectator_mode(&mut self) {
        if self.spectator_mode {
            return;
        }

        if !self.ship_change_energy_ready() {
            return;
        }
        if self.networked_play {
            // A hit can race the full-energy read. Keep the confirmed live
            // role, velocity and owned flight until the server admits it.
            self.send_network_ship_change(SPECTATOR_SHIP);
            return;
        }
        self.apply_admitted_spectator_mode();
    }

    pub(in crate::game) fn apply_admitted_spectator_mode(&mut self) {
        self.spectator_mode = true;
        self.spectating_player_id = None;
        self.spectate_auto_follow = true;
        self.spectate_parked = false;
        self.ship.vel = Vec2::ZERO;
        self.last_input = PlayerInput::default();
        // In a HideConcealed zone spectators never see through cloak or
        // stealth; elsewhere X-Radar stays the arena's NoXRadar choice.
        if self.spectator_hide_concealed || self.tuning.no_xradar {
            self.ship.xradar = false;
        }
        self.pending_weapon = 0;
        self.cancel_pending_weapon_prediction();
        self.clear_local_weapons();
        self.push_notification(
            "Spectator: Space, click a name to follow; Ctrl/Tab cycle; arrows pan; Esc+1-8 play.",
            Color::from_rgba(120, 220, 255, 255),
        );
        self.refresh_spectator_follow_position();
    }

    pub(super) fn leave_spectator_mode(&mut self) {
        if !self.spectator_mode {
            return;
        }
        if self.networked_play {
            // Preserve the observer/follow camera through admission or a
            // connection-quality refusal. The accepted ship ack detaches it.
            self.send_network_ship_change(self.ship.ship_type as u8);
            return;
        }

        if self.spectating_player_id.take().is_some() {
            self.send_network_spectate_request(INVALID_PLAYER_ID);
        }
        self.spectator_mode = false;
        self.ship.vel = Vec2::ZERO;
        self.send_network_ship_change(self.ship.ship_type as u8);
        if !self.networked_play {
            self.push_notification("Playing.", Color::from_rgba(120, 220, 150, 255));
        }
    }

    pub(super) fn update_spectator(
        &mut self,
        dt: f32,
        render_input: &RenderInputContext,
        actions: &[SemanticInputAction],
    ) {
        let shift_down =
            render_input.is_down(KeyCode::LeftShift) || render_input.is_down(KeyCode::RightShift);
        let mut movement = Vec2::ZERO;
        if render_input.is_down(KeyCode::Left) || render_input.is_down(KeyCode::A) {
            movement.x -= 1.0;
        }
        if render_input.is_down(KeyCode::Right) || render_input.is_down(KeyCode::D) {
            movement.x += 1.0;
        }
        if render_input.is_down(KeyCode::Up) || render_input.is_down(KeyCode::W) {
            movement.y -= 1.0;
        }
        if render_input.is_down(KeyCode::Down) || render_input.is_down(KeyCode::S) {
            movement.y += 1.0;
        }

        if movement.length_squared() > 0.0 {
            // Panning is a deliberate free camera: stop following and stop
            // picking players automatically until the next follow.
            self.spectate_auto_follow = false;
            self.spectate_parked = false;
            if self.spectating_player_id.take().is_some() {
                self.send_network_spectate_request(INVALID_PLAYER_ID);
            }
            let speed = if shift_down { 900.0 } else { 360.0 };
            self.ship.pos += movement.normalize() * speed * dt;
            let bounds = vec2(self.map().width as f32, self.map().height as f32) * TILE_SIZE
                - Vec2::splat(0.1);
            self.ship.pos = self.ship.pos.clamp(Vec2::ZERO, bounds);
            self.ship.vel = Vec2::ZERO;
            return;
        }

        // A click on a player's row in the open player list follows them.
        let clicked_player = render_input
            .left_click_position()
            .and_then(|position| self.player_list_player_at(position));
        if let Some(player_id) = clicked_player {
            self.spectate_player(player_id);
        }
        for action in actions {
            match action.kind {
                SemanticInputActionKind::PrimaryFireOrSpectate if clicked_player.is_some() => {}
                SemanticInputActionKind::PrimaryFireOrSpectate => self.spectate_next_player(false),
                SemanticInputActionKind::BombOrSpectate
                | SemanticInputActionKind::ChatAutocompleteOrBomb => {
                    self.spectate_next_player(true)
                }
                SemanticInputActionKind::ToggleXradar if self.spectator_hide_concealed => {
                    self.ship.xradar = false;
                    self.push_notification(
                        "X-Radar is not available to spectators in this zone.",
                        Color::from_rgba(255, 220, 95, 255),
                    );
                }
                SemanticInputActionKind::ToggleXradar => {
                    if let Some(next_xradar) =
                        spectator_xradar_toggle_after(self.ship.xradar, self.tuning.no_xradar)
                    {
                        self.ship.xradar = next_xradar;
                        let sound = if self.ship.xradar {
                            self.assets.xradar_sound.as_ref()
                        } else {
                            self.assets.toggle_off_sound.as_ref()
                        };
                        if let Some(sound) = sound {
                            play_sound(
                                sound,
                                PlaySoundParams {
                                    looped: false,
                                    volume: self.effect_volume(0.32),
                                },
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        self.refresh_spectator_follow_position();
    }

    /// Follow the exact position used by this frame's ship and label drawing.
    /// Called again after remote interpolation advances, including zero-step
    /// and authority-unready observer frames. This is observer camera state;
    /// it never advances player physics, input, energy or network authority.
    pub(in crate::game) fn refresh_spectator_follow_position(&mut self) {
        if !self.spectator_mode {
            return;
        }
        // In a HideConcealed zone spectators have no X-Radar, whatever a
        // baseline or prize says.
        if self.spectator_hide_concealed {
            self.ship.xradar = false;
        }
        if let Some(player_id) = self.spectating_player_id {
            let target = self.network_world.players.get(&player_id);
            if let Some(reason) =
                spectate_target_lost(&self.network_world, target, self.spectator_hide_concealed)
            {
                let name =
                    target.map_or_else(|| "Player".to_string(), |player| player.name.clone());
                self.spectating_player_id = None;
                self.spectate_auto_follow = true;
                self.ship.vel = Vec2::ZERO;
                self.auto_spectate(Some(player_id), Some(format!("{name} {reason}")));
                return;
            }
        } else if self.spectate_auto_follow {
            self.auto_spectate(None, None);
            return;
        }
        if let Some(player_id) = self.spectating_player_id {
            match spectate_view_for_target(self.network_world.players.get(&player_id)) {
                SpectateView::Follow(pos, velocity) => {
                    self.ship.pos = pos;
                    self.ship.vel = velocity;
                }
                SpectateView::Hold => {
                    // [REVIEW M11] Transient AOI gap: the target is still in
                    // the arena but their render position was swept (e.g. a
                    // dropped snapshot run). Hold the latch and coast in
                    // place instead of silently dropping the spectate.
                    self.ship.vel = Vec2::ZERO;
                }
                SpectateView::Drop => {
                    self.spectating_player_id = None;
                    self.ship.vel = Vec2::ZERO;
                }
            }
        }
    }

    /// Observer rendering advances without running ship physics or contact/damage.
    pub(super) fn update_observer_presentation(&mut self, dt: f32) {
        let mut projectiles = std::mem::take(&mut self.remote_projectiles);
        for projectile in &mut projectiles {
            if projectile.presentation_clock.is_none() {
                self.catch_up_remote_projectile_presentation(projectile, dt);
            }
        }
        projectiles.retain(|projectile| projectile.ttl > 0.0);
        self.remote_projectiles = projectiles;
        self.update_bricks(dt);
        self.update_decoys(dt);
        self.update_repels(dt);
        self.update_warps(dt);
        self.update_explosions(dt);
        self.update_burst_effects(dt);
        self.update_exhausts(dt);
        self.update_rocket_particles(dt);
        self.update_bullet_trails(dt);
        self.update_bullet_impacts(dt);
        self.update_bomb_trails(dt);
        self.update_bomb_flashes(dt);
        self.network_world.lvz.update(dt, &self.lvz_render_cache);
        self.world_effects_advanced_before_presentation = true;
    }

    pub(super) fn spectate_next_player(&mut self, backwards: bool) {
        let Some(player_id) = crate::spectate::next_spectate_target(
            &self.network_world,
            self.spectating_player_id,
            self.ship.pos,
            backwards,
            self.spectator_hide_concealed,
            self.viewer_frequency(),
            self.ship.xradar,
        ) else {
            self.push_notification("No spectate target.", Color::from_rgba(255, 220, 95, 255));
            return;
        };
        self.spectate_player(player_id);
    }

    /// Follow `player_id` if a spectator may: not cloaked, stealthed or
    /// spectating. Following turns automatic follow back on, so the camera
    /// moves to someone else if this player hides or leaves.
    pub(super) fn spectate_player(&mut self, player_id: u16) {
        let Some(player) = self.network_world.players.get(&player_id) else {
            return;
        };
        if !crate::spectate::spectate_target_eligible(
            &self.network_world,
            player,
            self.spectator_hide_concealed,
        ) {
            let message = if player.ship >= SPECTATOR_SHIP {
                format!("{} is spectating.", player.name)
            } else if Some(player_id) == self.network_world.viewer_player_id() {
                "You cannot spectate yourself.".to_string()
            } else {
                format!(
                    "Cannot spectate {}: hidden by cloak or stealth.",
                    player.name
                )
            };
            self.push_notification(&message, Color::from_rgba(255, 220, 95, 255));
            return;
        }
        self.spectate_auto_follow = true;
        self.spectate_parked = false;
        if self.spectating_player_id == Some(player_id) {
            return;
        }
        let name = player.name.clone();
        self.spectating_player_id = Some(player_id);
        self.send_network_spectate_request(player_id);
        self.push_notification(
            &format!("Spectating {name}."),
            Color::from_rgba(120, 220, 255, 255),
        );
        self.refresh_spectator_follow_position();
    }

    /// Follow a random eligible player other than `exclude`. With nobody to
    /// follow, park the camera at a random open spot once and keep waiting;
    /// the next frame that finds someone eligible follows them.
    fn auto_spectate(&mut self, exclude: Option<u16>, lost: Option<String>) {
        let next = crate::spectate::random_spectate_target(
            &self.network_world,
            exclude,
            self.spectator_hide_concealed,
            |n| macroquad::rand::gen_range(0, n as u32) as usize,
        );
        let color = Color::from_rgba(120, 220, 255, 255);
        if let Some(player_id) = next {
            let name = self
                .network_world
                .players
                .get(&player_id)
                .map_or_else(|| "player".to_string(), |player| player.name.clone());
            self.spectating_player_id = Some(player_id);
            self.spectate_parked = false;
            self.send_network_spectate_request(player_id);
            let message = match lost {
                Some(lost) => format!("{lost}; spectating {name}."),
                None => format!("Spectating {name}."),
            };
            self.push_notification(&message, color);
            self.refresh_spectator_follow_position();
            return;
        }
        if self.spectate_parked {
            return;
        }
        self.spectate_parked = true;
        if lost.is_some() || exclude.is_some() {
            self.send_network_spectate_request(INVALID_PLAYER_ID);
        }
        self.ship.pos = self.random_open_camera_position();
        self.ship.vel = Vec2::ZERO;
        let message = match lost {
            Some(lost) => format!("{lost}; nobody to spectate, waiting for a player."),
            None => "Nobody to spectate; waiting for a player.".to_string(),
        };
        self.push_notification(&message, color);
    }

    /// A random point on the map that is not inside a wall; the map centre if
    /// a few tries find none.
    fn random_open_camera_position(&self) -> Vec2 {
        let map = self.map();
        let size = vec2(map.width as f32, map.height as f32) * TILE_SIZE;
        for _ in 0..64 {
            let tile = vec2(
                macroquad::rand::gen_range(0, map.width.max(1) as u32) as f32,
                macroquad::rand::gen_range(0, map.height.max(1) as u32) as f32,
            );
            let pos = (tile + Vec2::splat(0.5)) * TILE_SIZE;
            if !map.is_solid_world(pos) {
                return pos;
            }
        }
        size * 0.5
    }
}

/// What the spectator camera should do for the current latch target this
/// frame. Pure decision so the latch policy is unit-testable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SpectateView {
    /// Target is flyable and positioned — follow them.
    Follow(Vec2, Vec2),
    /// Target is still in the arena but has no render position right now
    /// (transient AOI gap) — keep the latch, coast in place.
    Hold,
    /// Target left the arena or became a spectator — drop the latch.
    Drop,
}

/// Why the followed player can no longer be followed, or `None` while they
/// still can: they left the arena, became a spectator, or hid.
pub(crate) fn spectate_target_lost(
    world: &crate::NetworkWorld,
    target: Option<&crate::network::NetworkPlayer>,
    hide_concealed: bool,
) -> Option<&'static str> {
    match target {
        None => Some("left"),
        Some(player) if player.ship >= SPECTATOR_SHIP => Some("is spectating"),
        Some(player)
            if !crate::spectate::spectate_target_eligible(world, player, hide_concealed) =>
        {
            Some("is hidden")
        }
        Some(_) => None,
    }
}

pub(crate) fn spectate_view_for_target(
    target: Option<&crate::network::NetworkPlayer>,
) -> SpectateView {
    match target {
        None => SpectateView::Drop,
        Some(player) if player.ship >= SPECTATOR_SHIP => SpectateView::Drop,
        Some(player) => match player.display_position() {
            Some(pos) => SpectateView::Follow(pos, player.velocity),
            None => SpectateView::Hold,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::PlayerRosterEntry;

    fn pending_spectator_test_game() -> (Game, crate::protocol::AuthorityScopeIdentity) {
        use crate::game::lifecycle_sequencer::ClientAuthorityReadiness;
        let mut game = Game::new_network_authority_test();
        let scope = crate::protocol::AuthorityScopeIdentity {
            server_session_id: Some(71),
            arena_stream_id: Some(81),
            player_id: Some(23),
            life_seq: Some(41),
            alive: Some(true),
        };
        game.client_authority.install_test_scope(
            1,
            scope,
            ClientAuthorityReadiness {
                joined: true,
                arena_epoch: Some(81),
                settings: true,
                security: true,
                map: true,
                files: true,
            },
        );
        game.networked_play = true;
        game.ship.energy = game.ship.max_energy;
        game.ship.vel = vec2(120.0, -45.0);
        game.bullets.push(Bullet {
            prediction: None,
            pos: game.ship.pos,
            vel: vec2(300.0, 0.0),
            frequency: 23,
            ttl: 1.25,
            age: 0.3,
            trail_timer: 0.0,
            bounces_remaining: 0,
            bouncing: false,
            activates_on_wall: false,
            active: true,
            level: 1,
            damage: 100.0,
        });
        let tuning = game.ship_tuning();
        let foreign = RemoteWeaponSource::capture(
            RemoteWeaponSourceIdentity::authenticated(9, 7, 1).unwrap(),
            RemoteWeaponArenaScope::authenticated(71, 81),
            game.ship.pos,
            Vec2::ZERO,
            0.25,
            7,
            0,
            tuning,
            false,
        )
        .unwrap();
        game.remote_projectiles = remote_weapon_projectiles(foreign, 1, tuning, &game.tuning);
        (game, scope)
    }

    fn submit_test_spectator_request(game: &mut Game) {
        // Native transport is intentionally a no-op. Supply only the delivery
        // facts that the browser submitter owns after the actual menu action.
        assert_eq!(
            game.client_authority
                .queue_lifecycle_intent(PendingLifecycleRequest::Ship(8)),
            ClientAuthorityDisposition::Applied
        );
        assert_eq!(
            game.client_authority.record_ship_request_submitted(8, 79),
            ClientAuthorityDisposition::Applied
        );
    }

    #[test]
    fn spectator_request_and_energy_rejection_preserve_live_motion_and_owned_flight() {
        let (mut game, scope) = pending_spectator_test_game();
        let velocity = game.ship.vel;
        let bullet = game.bullets[0];
        game.enter_spectator_mode();
        assert!(
            !game.spectator_mode,
            "role changes only after authoritative admission"
        );
        assert_eq!(
            game.ship.vel, velocity,
            "pending admission cannot destroy coasting state"
        );
        assert_eq!(
            game.bullets,
            vec![bullet],
            "pending admission cannot cancel owned flight"
        );
        submit_test_spectator_request(&mut game);
        // A real hit can race the full-health read and cause this exact rejection.
        game.ship.energy = 800.0;
        game.apply_network_actions(&ClientProtocolActions {
            outbound_packets: vec![],
            authority_admission: vec![],
            events: vec![ClientProtocolEvent::ShipChangeRejected(
                crate::protocol::ShipChangeRejected {
                    ship: 8,
                    server_session_id: 71,
                    arena_stream_id: 81,
                    player_id: 23,
                    life_seq: 41,
                    position_sequence: 79,
                },
            )],
        });
        assert!(!game.spectator_mode);
        assert_eq!(game.client_authority.view().scope, scope);
        assert_eq!(
            game.client_authority.view().phase,
            ClientAuthorityPhase::Live
        );
        assert_eq!(game.ship.vel, velocity);
        assert_eq!(
            game.ship.energy, 800.0,
            "rejection must not refund legitimate damage"
        );
        assert_eq!(game.bullets, vec![bullet]);
        assert!(!game.remote_projectiles.is_empty());
    }

    #[test]
    fn admitted_spectator_cancels_owned_flight_once_and_preserves_foreign_effects() {
        let (mut game, _) = pending_spectator_test_game();
        let foreign_count = game.remote_projectiles.len();
        assert!(foreign_count > 0);
        game.enter_spectator_mode();
        submit_test_spectator_request(&mut game);
        let actions = ClientProtocolActions {
            outbound_packets: vec![],
            authority_admission: vec![],
            events: vec![ClientProtocolEvent::ShipFrequencyChanged(
                crate::protocol::ShipFrequencyChange {
                    player_id: 23,
                    ship: 8,
                    frequency: 23,
                    life_seq: Some(42),
                },
            )],
        };
        game.apply_network_actions(&actions);
        assert!(game.spectator_mode);
        assert_eq!(game.ship.vel, Vec2::ZERO);
        assert!(
            game.bullets.is_empty(),
            "accepted spectator transition is the flight cutoff"
        );
        assert_eq!(game.remote_projectiles.len(), foreign_count);
        game.ship.pos += vec2(30.0, 40.0);
        let camera_position = game.ship.pos;
        game.apply_network_actions(&actions);
        assert_eq!(
            game.ship.pos, camera_position,
            "duplicate admission cannot reset a panned camera"
        );
        assert_eq!(game.remote_projectiles.len(), foreign_count);
    }

    #[test]
    fn spectator_return_keeps_the_observer_until_the_selected_ship_is_admitted() {
        let (mut game, _) = pending_spectator_test_game();
        submit_test_spectator_request(&mut game);
        game.apply_network_actions(&ClientProtocolActions {
            outbound_packets: vec![],
            authority_admission: vec![],
            events: vec![ClientProtocolEvent::ShipFrequencyChanged(
                crate::protocol::ShipFrequencyChange {
                    player_id: 23,
                    ship: 8,
                    frequency: 23,
                    life_seq: Some(42),
                },
            )],
        });
        game.spectating_player_id = Some(9);
        game.leave_spectator_mode();
        assert!(
            game.spectator_mode,
            "the server still owns the observer role while return is pending"
        );
        assert_eq!(game.spectating_player_id, Some(9));
        assert_eq!(game.client_authority.view().scope.life_seq, Some(42));
        assert_eq!(
            game.client_authority
                .queue_lifecycle_intent(PendingLifecycleRequest::Ship(0)),
            ClientAuthorityDisposition::Applied
        );
        assert_eq!(
            game.client_authority.record_ship_request_submitted(0, 80),
            ClientAuthorityDisposition::Applied
        );
        game.apply_network_actions(&ClientProtocolActions {
            outbound_packets: vec![],
            authority_admission: vec![],
            events: vec![ClientProtocolEvent::ShipFrequencyChanged(
                crate::protocol::ShipFrequencyChange {
                    player_id: 23,
                    ship: 0,
                    frequency: 23,
                    life_seq: Some(43),
                },
            )],
        });
        assert!(!game.spectator_mode);
        assert_eq!(game.spectating_player_id, None);
        assert_eq!(game.ship.ship_type, 0);
        assert_eq!(game.client_authority.view().scope.life_seq, Some(43));
        assert!(game.client_authority.view().neutral_ship_baseline_ready());
    }

    fn flyable_player(position: Option<Vec2>) -> crate::network::NetworkPlayer {
        let mut player = crate::network::NetworkPlayer::from_roster(&PlayerRosterEntry {
            ship: 0,
            audio: 0,
            name: "target".to_string(),
            squad: String::new(),
            kill_points: 0,
            flag_points: 0,
            player_id: 9,
            frequency: 0,
            wins: 0,
            losses: 0,
            attach_parent: crate::INVALID_PLAYER_ID,
            flags: 0,
            koth: 0,
        });
        player.position = position;
        player.velocity = vec2(10.0, -5.0);
        player
    }

    #[test]
    fn observer_projectiles_cross_the_camera_without_hit_or_damage() {
        let mut game = Game::new_network_authority_test();
        game.spectator_mode = true;
        let position = game.ship.pos;
        let tuning = game.ship_tuning();
        let source = RemoteWeaponSource::capture(
            RemoteWeaponSourceIdentity::authenticated(9, 7, 1).unwrap(),
            RemoteWeaponArenaScope::authenticated(1, 1),
            position - vec2(4.0, 0.0),
            Vec2::ZERO,
            0.25,
            7,
            0,
            tuning,
            false,
        )
        .unwrap();
        game.remote_projectiles = remote_weapon_projectiles(source, 1, tuning, &game.tuning);
        let ttl = game.remote_projectiles[0].ttl;
        let energy = game.ship.energy;
        game.update_observer_presentation(0.05);
        assert_eq!(game.remote_projectiles.len(), 1);
        assert!(game.remote_projectiles[0].pos.x > position.x);
        assert!((game.remote_projectiles[0].ttl - (ttl - 0.05)).abs() < 0.001);
        assert_eq!(game.ship.energy, energy);
        assert_eq!(game.ship.pos, position);
    }

    #[test]
    fn spectate_follows_a_positioned_target() {
        let player = flyable_player(Some(vec2(100.0, 200.0)));
        assert_eq!(
            spectate_view_for_target(Some(&player)),
            SpectateView::Follow(vec2(100.0, 200.0), vec2(10.0, -5.0))
        );
    }

    #[test]
    fn spectator_camera_follows_the_same_interpolated_position_as_the_ship_sprite() {
        let mut player = flyable_player(Some(vec2(100.0, 200.0)));
        player.render_position = Some(vec2(90.0, 180.0));
        assert_eq!(
            spectate_view_for_target(Some(&player)),
            SpectateView::Follow(vec2(90.0, 180.0), player.velocity)
        );
    }

    #[test]
    fn spectator_follow_refreshes_after_remote_presentation_even_without_a_gameplay_step() {
        for hz in [60, 120, 144, 240] {
            let mut game = Game::new_network_authority_test();
            game.networked_play = true;
            game.spectator_mode = true;
            assert!(!game.gameplay_step_ready());
            game.spectating_player_id = Some(9);
            game.ship.pos = vec2(100.0, 200.0);
            // A normal nearby interpolation segment, not a teleport that
            // intentionally activates the renderer's snap/settle policy.
            let mut player = flyable_player(Some(vec2(103.0, 201.5)));
            player.render_position = Some(game.ship.pos);
            player.interpolation_start_position = Some(game.ship.pos);
            player.interpolation_target_position = player.position;
            player.interpolation_duration = 1.0;
            game.network_world.players.insert(9, player);
            let input = RenderInputContext::default();
            let before = (game.ship.energy, game.next_input_seq, game.ship.orientation);
            for _ in 0..hz {
                let previous = game.ship.pos;
                // This is the production post-update ordering. In spectator
                // mode the normal gameplay authority gate may remain closed.
                game.update_remote_presentation(1.0 / hz as f32);
                let displayed = game.network_world.players[&9].display_position().unwrap();
                assert_eq!(game.ship.pos, displayed, "camera lag at {hz}Hz");
                assert_eq!(
                    game.local_render_prediction(0.0, &input).position,
                    displayed
                );
                assert_eq!(
                    game.local_render_prediction(0.004, &input).position,
                    displayed
                );
                assert!(game.ship.pos.distance(previous) > 0.0);
            }
            assert_eq!(
                before,
                (game.ship.energy, game.next_input_seq, game.ship.orientation)
            );
        }
    }

    #[test]
    fn spectator_follow_refresh_preserves_pan_hold_drop_and_target_change() {
        let mut game = Game::new_network_authority_test();
        game.spectator_mode = true;
        game.spectating_player_id = Some(9);
        game.network_world
            .players
            .insert(9, flyable_player(Some(vec2(100.0, 200.0))));
        game.update_remote_presentation(0.0);
        assert_eq!(game.ship.pos, vec2(100.0, 200.0));
        game.network_world
            .players
            .get_mut(&9)
            .unwrap()
            .clear_position();
        game.update_remote_presentation(0.016);
        assert_eq!(game.ship.pos, vec2(100.0, 200.0));
        assert_eq!(game.spectating_player_id, Some(9));
        let mut next = flyable_player(Some(vec2(800.0, 900.0)));
        next.player_id = 10;
        game.network_world.players.insert(10, next);
        game.spectating_player_id = Some(10);
        game.update_remote_presentation(0.0);
        assert_eq!(game.ship.pos, vec2(800.0, 900.0));
        game.network_world.players.get_mut(&10).unwrap().ship = SPECTATOR_SHIP;
        game.update_remote_presentation(0.0);
        assert_eq!(
            game.spectating_player_id,
            Some(9),
            "a target who stops playing hands the camera to someone else"
        );
        // Panning is a free camera: no follow and no automatic pick.
        game.spectating_player_id = None;
        game.spectate_auto_follow = false;
        game.ship.pos = vec2(500.0, 600.0); // Free-pan pose.
        game.update_remote_presentation(0.016);
        assert_eq!(game.ship.pos, vec2(500.0, 600.0));
        game.spectator_mode = false;
        game.spectating_player_id = Some(9); // A stale latch cannot move a player.
        game.network_world.players.get_mut(&9).unwrap().position = Some(vec2(2.0, 3.0));
        game.update_remote_presentation(0.016);
        assert_eq!(game.ship.pos, vec2(500.0, 600.0));
    }

    fn spectating_game(hide_concealed: bool) -> Game {
        let mut game = Game::new_network_authority_test();
        game.spectator_mode = true;
        game.spectate_auto_follow = true;
        game.spectator_hide_concealed = hide_concealed;
        for (id, x) in [(9, 100.0), (10, 800.0)] {
            let mut player = flyable_player(Some(vec2(x, 200.0)));
            player.player_id = id;
            player.name = format!("p{id}");
            game.network_world.players.insert(id, player);
        }
        game.spectating_player_id = Some(9);
        game
    }

    #[test]
    fn hiding_or_leaving_hands_the_camera_to_another_player_in_hide_concealed_zones() {
        for status in [crate::STATUS_CLOAK, crate::STATUS_STEALTH] {
            let mut game = spectating_game(true);
            game.network_world.players.get_mut(&9).unwrap().togglables = status;
            game.refresh_spectator_follow_position();
            assert_eq!(game.spectating_player_id, Some(10));
            assert_eq!(game.ship.pos, vec2(800.0, 200.0));
        }
        let mut game = spectating_game(true);
        game.network_world.players.remove(&9);
        game.refresh_spectator_follow_position();
        assert_eq!(game.spectating_player_id, Some(10), "a leaver is replaced");
        // Following a hidden player directly is refused.
        game.network_world.players.get_mut(&10).unwrap().togglables = crate::STATUS_CLOAK;
        game.spectating_player_id = None;
        game.spectate_player(10);
        assert_eq!(game.spectating_player_id, None);
    }

    #[test]
    fn other_zones_keep_following_cloaked_and_stealthed_players() {
        let mut game = spectating_game(false);
        game.ship.xradar = true;
        game.network_world.players.get_mut(&9).unwrap().togglables =
            crate::STATUS_CLOAK | crate::STATUS_STEALTH;
        game.refresh_spectator_follow_position();
        assert_eq!(game.spectating_player_id, Some(9));
        assert!(game.ship.xradar, "X-Radar stays the arena's choice");
        let mut hidden = spectating_game(true);
        hidden.ship.xradar = true;
        hidden.refresh_spectator_follow_position();
        assert!(
            !hidden.ship.xradar,
            "HideConcealed spectators get no X-Radar"
        );
    }

    #[test]
    fn with_nobody_to_follow_the_camera_parks_once_then_follows_a_newcomer() {
        let mut game = spectating_game(true);
        for id in [9, 10] {
            game.network_world.players.get_mut(&id).unwrap().togglables = crate::STATUS_CLOAK;
        }
        game.refresh_spectator_follow_position();
        assert_eq!(game.spectating_player_id, None);
        assert!(game.spectate_parked);
        let parked = game.ship.pos;
        let map = game.map();
        assert!(!map.is_solid_world(parked), "parked in the open");
        game.refresh_spectator_follow_position();
        assert_eq!(game.ship.pos, parked, "parked once, not every frame");
        game.network_world.players.get_mut(&10).unwrap().togglables = 0;
        game.refresh_spectator_follow_position();
        assert_eq!(game.spectating_player_id, Some(10));
        assert!(!game.spectate_parked);
        assert_eq!(game.ship.pos, vec2(800.0, 200.0));
    }

    #[test]
    fn spectate_holds_latch_through_transient_aoi_gap() {
        // [REVIEW M11] A target whose position was swept by the AOI
        // proxy-lifetime (dropped snapshots) is still in the arena; the
        // latch must hold instead of silently dropping the spectate.
        let player = flyable_player(None);
        assert_eq!(spectate_view_for_target(Some(&player)), SpectateView::Hold);
    }

    #[test]
    fn spectate_drops_when_target_leaves_or_goes_spectator() {
        assert_eq!(spectate_view_for_target(None), SpectateView::Drop);
        let mut player = flyable_player(Some(vec2(1.0, 1.0)));
        player.ship = SPECTATOR_SHIP;
        assert_eq!(spectate_view_for_target(Some(&player)), SpectateView::Drop);
    }
}
