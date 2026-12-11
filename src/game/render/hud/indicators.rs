use super::*;

const REFERENCE_GAME_RIGHT_STATUS_ROWS: usize = 6;
const REFERENCE_GAME_LEFT_ITEM_ROWS: usize = 7;
const REFERENCE_GAME_RIGHT_STATUS_ROW_STEP: f32 = 25.0;
const REFERENCE_GAME_RIGHT_STATUS_Y_FRACTION: f32 = 0.57;
const REFERENCE_GAME_RIGHT_STATUS_TOP_OFFSET: f32 = 25.0 * 4.0;
const REFERENCE_GAME_LEFT_EMPTY_SOURCE: Rect = Rect {
    x: 152.0,
    y: 120.0,
    w: 4.0,
    h: 24.0,
};
const REFERENCE_GAME_RIGHT_EMPTY_SOURCE: Rect = Rect {
    x: 78.0,
    y: 120.0,
    w: 4.0,
    h: 24.0,
};

impl Game {
    pub(super) fn draw_weapon_status_indicators(&self) {
        if self.spectator_mode {
            // The reference game's SpectateView renders only the spectator's own X-radar
            // switch. The former ship's inventory and energy are stale here.
            self.draw_hud_icon(
                if self.ship.xradar { 36 } else { 37 },
                screen_width() - self.assets.icons.frame_size.x,
                screen_height() * REFERENCE_GAME_RIGHT_STATUS_Y_FRACTION + 1.0,
            );
            return;
        }
        let (x, mut y, _, _) = right_status_panel_bounds(
            screen_width(),
            screen_height(),
            self.assets.icons.frame_size.x,
            self.assets.icons.frame_size.y,
        );

        if let Some(frame) = gun_icon_frame(
            self.ship.gun_level,
            self.ship.multifire_capable,
            self.ship.multifire,
            self.ship.bouncing_bullets,
        ) {
            self.draw_hud_icon(frame, x, y);
        } else {
            self.draw_hud_empty_right_icon(x, y);
        }
        y += REFERENCE_GAME_RIGHT_STATUS_ROW_STEP;

        if let Some(frame) = bomb_icon_frame(
            self.ship.bomb_level,
            self.ship.proximity_bombs,
            self.ship.shrapnel_upgrades,
        ) {
            self.draw_hud_icon(frame, x, y);
        } else {
            self.draw_hud_empty_right_icon(x, y);
        }
        y += REFERENCE_GAME_RIGHT_STATUS_ROW_STEP;

        for frame in [
            status_icon_frame(self.ship.stealth, self.ship.stealth_capable, 32, 33),
            status_icon_frame(self.ship.cloak, self.ship.cloak_capable, 34, 35),
            status_icon_frame(self.ship.xradar, self.ship.xradar_capable, 36, 37),
            status_icon_frame(self.ship.antiwarp, self.ship.antiwarp_capable, 38, 39),
        ] {
            if let Some(frame) = frame {
                self.draw_hud_icon(frame, x, y);
            } else {
                self.draw_hud_empty_right_icon(x, y);
            }
            y += REFERENCE_GAME_RIGHT_STATUS_ROW_STEP;
        }
    }

    /// The reference game's text status column: one left-hand list of weapon
    /// levels, toggles and item counts in place of the icon strips (Esc, T).
    pub(super) fn draw_text_status_column(&self) {
        let top = reference_game_indicator_top_y(screen_height());
        let row_step = self.assets.tall_font.line_height() + 1.0;
        for (index, row) in text_status_rows(&self.ship).into_iter().enumerate() {
            let Some(row) = row else {
                continue;
            };
            let y = top + index as f32 * row_step;
            if row.active {
                draw_rectangle(
                    0.0,
                    y,
                    self.assets.tall_font.measure_width(row.text.trim_end()),
                    self.assets.tall_font.line_height(),
                    TEXT_STATUS_ACTIVE_BACKGROUND,
                );
            }
            self.assets
                .tall_font
                .draw_scaled(&row.text, 0.0, y, row.color, TextAlign::Left, 1.0);
        }
    }

    fn draw_hud_icon(&self, frame: usize, x: f32, y: f32) {
        draw_texture_ex(
            &self.assets.icons.texture,
            x,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(self.assets.icons.frame_size),
                source: Some(self.assets.icons.source_for_frame(frame)),
                ..Default::default()
            },
        );
    }

    fn draw_hud_empty_right_icon(&self, x: f32, y: f32) {
        draw_texture_ex(
            &self.assets.icons.texture,
            x + self.assets.icons.frame_size.x - REFERENCE_GAME_RIGHT_EMPTY_SOURCE.w,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(
                    REFERENCE_GAME_RIGHT_EMPTY_SOURCE.w,
                    REFERENCE_GAME_RIGHT_EMPTY_SOURCE.h,
                )),
                source: Some(REFERENCE_GAME_RIGHT_EMPTY_SOURCE),
                ..Default::default()
            },
        );
    }

    fn draw_hud_empty_left_icon(&self, y: f32) {
        draw_texture_ex(
            &self.assets.icons.texture,
            0.0,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(
                    REFERENCE_GAME_LEFT_EMPTY_SOURCE.w,
                    REFERENCE_GAME_LEFT_EMPTY_SOURCE.h,
                )),
                source: Some(REFERENCE_GAME_LEFT_EMPTY_SOURCE),
                ..Default::default()
            },
        );
    }

    pub(super) fn draw_item_indicators(&self) {
        let (_, mut y, _, _) = right_status_panel_bounds(
            screen_width(),
            screen_height(),
            self.assets.icons.frame_size.x,
            self.assets.icons.frame_size.y,
        );
        for (value, frame) in [
            (self.ship.bursts, 30),
            (self.ship.repels, 31),
            (self.ship.decoys, 40),
            (self.ship.thors, 41),
            (self.ship.bricks, 42),
            (self.ship.rockets, 43),
            (self.ship.portals, 46),
        ] {
            self.draw_item_indicator(value, frame, y);
            y += REFERENCE_GAME_RIGHT_STATUS_ROW_STEP;
        }
    }

    fn draw_item_indicator(&self, value: u32, frame: usize, y: f32) {
        if value == 0 {
            self.draw_hud_empty_left_icon(y);
            return;
        }

        draw_texture_ex(
            &self.assets.icons.texture,
            0.0,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(self.assets.icons.frame_size),
                source: Some(self.assets.icons.source_for_frame(frame)),
                ..Default::default()
            },
        );

        if value > 1 {
            let count_frame = value.min(10) as usize;
            draw_texture_ex(
                &self.assets.icon_counts.texture,
                23.0,
                y + 5.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(self.assets.icon_counts.frame_size),
                    source: Some(self.assets.icon_counts.source_for_frame(count_frame)),
                    ..Default::default()
                },
            );
        }
    }

    pub(super) fn draw_timed_indicators(&self) {
        if let (Some(portal), Some(ttl)) = (self.active_portal(), self.active_portal_ttl()) {
            self.draw_timed_indicator(
                &self.assets.portal,
                portal.age,
                133.0,
                &timed_indicator_seconds_label(ttl),
                Color::from_rgba(255, 235, 95, 255),
            );
        }

        if self.ship.super_timer > 0.0 {
            self.draw_timed_indicator(
                &self.assets.super_effect,
                self.super_animation_age,
                101.0,
                &timed_indicator_seconds_label(self.ship.super_timer),
                Color::from_rgba(255, 235, 95, 255),
            );
        }

        if self.ship.shield_timer > 0.0 {
            let shield_lifetime = self.ship_tuning().shield_lifetime;
            self.draw_timed_indicator(
                &self.assets.shield_effect,
                self.shield_animation_age,
                85.0,
                &timed_indicator_percent_label(self.ship.shield_timer, shield_lifetime),
                Color::from_rgba(255, 235, 95, 255),
            );
        }

        if self.carrying_flag {
            // Multiplayer carry is authoritative state with no carry-expiry rule yet, so
            // `update_flags` holds `flag_carry_timer` at 0.0 (`game::flags`). The slot still
            // means "you are carrying the flag", so show it and put a number on it only when
            // a real countdown exists.
            let label = if self.flag_carry_timer > 0.0 {
                timed_indicator_seconds_label(self.flag_carry_timer)
            } else {
                String::new()
            };
            self.draw_timed_indicator(
                &self.assets.dropped_flag,
                get_time() as f32,
                117.0,
                &label,
                Color::from_rgba(165, 45, 40, 255),
            );
        }

        if self.spectator_mode {
            if let Some(flag_timer) = self
                .spectating_player_id
                .and_then(|player_id| self.network_world.players.get(&player_id))
                .and_then(|player| player.flag_timer)
                .filter(|timer| *timer > 0)
            {
                self.draw_timed_indicator(
                    &self.assets.dropped_flag,
                    get_time() as f32,
                    117.0,
                    &timed_indicator_centiseconds_label(flag_timer),
                    Color::from_rgba(165, 45, 40, 255),
                );
            }
        }
    }

    fn draw_timed_indicator(
        &self,
        sheet: &SpriteSheet,
        time: f32,
        y: f32,
        label: &str,
        label_color: Color,
    ) {
        let x = timed_indicator_icon_x(screen_width(), sheet.frame_size.x);
        draw_texture_ex(
            &sheet.texture,
            x,
            y - sheet.frame_size.y * 0.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(sheet.frame_size),
                source: Some(sheet.source_at(time)),
                ..Default::default()
            },
        );
        let scale = 1.25;
        self.assets.tall_font.draw_tinted_scaled(
            label,
            x,
            y - 5.0,
            TextColor::White,
            label_color,
            TextAlign::Right,
            scale,
        );
    }
}

/// Dark red behind an active toggle, sampled from the reference game.
const TEXT_STATUS_ACTIVE_BACKGROUND: Color = Color::new(128.0 / 255.0, 0.0, 0.0, 1.0);

#[derive(Debug, PartialEq)]
struct TextStatusRow {
    text: String,
    color: TextColor,
    active: bool,
}

/// Fourteen fixed rows: gun, bomb, MultiFire, Stealth, Cloak, X-Radar,
/// AntiWarp, then Bursts, Repels, Decoys, Thors, Bricks, Rockets and Portals.
/// A row the ship lacks stays blank so the others never move.
fn text_status_rows(ship: &Ship) -> [Option<TextStatusRow>; 14] {
    let plain = |text: String| {
        Some(TextStatusRow {
            text,
            color: TextColor::White,
            active: false,
        })
    };
    // Toggle names are centred in a seven-character field, as in the reference game.
    let toggle = |label: &str, capable: bool, active: bool, color: TextColor| {
        capable.then(|| TextStatusRow {
            text: format!("{label:^7}"),
            color,
            active,
        })
    };
    let count = |label: &str, value: u32| (value > 0).then(|| format!("{label}:{value}"));
    let gun = (ship.gun_level > 0).then(|| {
        format!(
            "{}Gun{}",
            if ship.bouncing_bullets { "B" } else { "" },
            ship.gun_level
        )
    });
    let bomb = (ship.bomb_level > 0).then(|| {
        let mut text = format!(
            "{}Bomb{}",
            if ship.proximity_bombs { "P" } else { "" },
            ship.bomb_level
        );
        if ship.shrapnel_upgrades > 0 {
            text.push_str(&format!("-{}", ship.shrapnel_upgrades));
        }
        text
    });
    [
        gun.and_then(plain),
        bomb.and_then(plain),
        toggle(
            "Multi",
            ship.multifire_capable,
            ship.multifire,
            TextColor::White,
        ),
        toggle(
            "Stealth",
            ship.stealth_capable,
            ship.stealth,
            TextColor::Blue,
        ),
        toggle("Cloak", ship.cloak_capable, ship.cloak, TextColor::Blue),
        toggle("XRadar", ship.xradar_capable, ship.xradar, TextColor::Blue),
        toggle(
            "AntiWarp",
            ship.antiwarp_capable,
            ship.antiwarp,
            TextColor::Blue,
        ),
        count("Bursts", ship.bursts).and_then(plain),
        count("Repels", ship.repels).and_then(plain),
        count("Decoys", ship.decoys).and_then(plain),
        count("Thors", ship.thors).and_then(plain),
        count("Bricks", ship.bricks).and_then(plain),
        count("Rockets", ship.rockets).and_then(plain),
        count("Portals", ship.portals).and_then(plain),
    ]
}

pub(super) fn left_item_panel_bounds(
    screen_height: f32,
    icon_width: f32,
    icon_count_width: f32,
    icon_height: f32,
) -> (f32, f32, f32, f32) {
    let y = reference_game_indicator_top_y(screen_height);
    let width = icon_width.max(23.0 + icon_count_width);
    let height = (REFERENCE_GAME_LEFT_ITEM_ROWS.saturating_sub(1) as f32
        * REFERENCE_GAME_RIGHT_STATUS_ROW_STEP)
        + icon_height;
    (0.0, y, width, height)
}

pub(super) fn right_status_panel_bounds(
    screen_width: f32,
    screen_height: f32,
    icon_width: f32,
    icon_height: f32,
) -> (f32, f32, f32, f32) {
    let x = screen_width - icon_width;
    let y = reference_game_indicator_top_y(screen_height);
    let height = (REFERENCE_GAME_RIGHT_STATUS_ROWS.saturating_sub(1) as f32
        * REFERENCE_GAME_RIGHT_STATUS_ROW_STEP)
        + icon_height;
    (x, y, icon_width, height)
}

fn reference_game_indicator_top_y(screen_height: f32) -> f32 {
    ((screen_height * REFERENCE_GAME_RIGHT_STATUS_Y_FRACTION) + 1.0)
        - REFERENCE_GAME_RIGHT_STATUS_TOP_OFFSET
}

fn timed_indicator_icon_x(screen_width: f32, frame_width: f32) -> f32 {
    screen_width - frame_width
}

fn gun_icon_frame(
    gun_level: u8,
    multifire_capable: bool,
    multifire: bool,
    bouncing: bool,
) -> Option<usize> {
    let level = usize::from(gun_level.checked_sub(1)?);
    let mut start = if multifire_capable {
        if multifire { 3 } else { 6 }
    } else {
        0
    };
    if bouncing {
        start += 9;
    }
    Some(start + level)
}

fn bomb_icon_frame(bomb_level: u8, proximity: bool, shrapnel_upgrades: u8) -> Option<usize> {
    let level = usize::from(bomb_level.checked_sub(1)?);
    let mut start = 18;
    if proximity && shrapnel_upgrades == 0 {
        start += 3;
    } else if proximity && shrapnel_upgrades > 0 {
        start += 9;
    } else if !proximity && shrapnel_upgrades > 0 {
        start += 6;
    }
    Some(start + level)
}

fn status_icon_frame(
    active: bool,
    available: bool,
    active_frame: usize,
    inactive_frame: usize,
) -> Option<usize> {
    if !available {
        return None;
    }
    Some(if active { active_frame } else { inactive_frame })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_status_icon_indices_match_reference_game_ranges() {
        assert_eq!(gun_icon_frame(0, false, false, false), None);
        assert_eq!(gun_icon_frame(1, false, false, false), Some(0));
        assert_eq!(gun_icon_frame(3, false, false, false), Some(2));
        assert_eq!(gun_icon_frame(1, true, true, false), Some(3));
        assert_eq!(gun_icon_frame(1, true, false, false), Some(6));
        assert_eq!(gun_icon_frame(1, false, false, true), Some(9));
        assert_eq!(gun_icon_frame(3, true, true, true), Some(14));
        assert_eq!(gun_icon_frame(3, true, false, true), Some(17));

        assert_eq!(bomb_icon_frame(0, false, 0), None);
        assert_eq!(bomb_icon_frame(1, false, 0), Some(18));
        assert_eq!(bomb_icon_frame(3, false, 0), Some(20));
        assert_eq!(bomb_icon_frame(1, true, 0), Some(21));
        assert_eq!(bomb_icon_frame(1, false, 1), Some(24));
        assert_eq!(bomb_icon_frame(1, true, 1), Some(27));

        assert_eq!(status_icon_frame(false, false, 32, 33), None);
        assert_eq!(status_icon_frame(false, true, 32, 33), Some(33));
        assert_eq!(status_icon_frame(true, true, 32, 33), Some(32));
    }

    #[test]
    fn text_status_rows_match_the_reference_screenshot_layout() {
        let mut ship = Ship::default();
        ship.gun_level = 2;
        ship.bomb_level = 1;
        ship.proximity_bombs = true;
        ship.shrapnel_upgrades = 10;
        ship.multifire_capable = true;
        ship.multifire = true;
        ship.stealth_capable = true;
        ship.cloak_capable = true;
        ship.decoys = 1;
        ship.portals = 1;
        let rows = text_status_rows(&ship);
        let text = |index: usize| rows[index].as_ref().map(|row| row.text.as_str());
        assert_eq!(text(0), Some("Gun2"));
        assert_eq!(text(1), Some("PBomb1-10"));
        assert_eq!(text(2), Some(" Multi "));
        assert!(rows[2].as_ref().unwrap().active);
        assert_eq!(text(3), Some("Stealth"));
        assert_eq!(rows[3].as_ref().unwrap().color, TextColor::Blue);
        assert!(!rows[3].as_ref().unwrap().active);
        assert_eq!(text(4), Some(" Cloak "));
        assert_eq!(text(5), None, "no X-Radar leaves its row blank");
        assert_eq!(text(7), None, "no Bursts leaves its row blank");
        assert_eq!(text(9), Some("Decoys:1"));
        assert_eq!(text(13), Some("Portals:1"));

        ship.bouncing_bullets = true;
        ship.proximity_bombs = false;
        ship.shrapnel_upgrades = 0;
        let rows = text_status_rows(&ship);
        assert_eq!(rows[0].as_ref().unwrap().text, "BGun2");
        assert_eq!(rows[1].as_ref().unwrap().text, "Bomb1");
    }

    #[test]
    fn right_status_panel_bounds_match_reference_game_positioning() {
        let (x, y, width, height) = right_status_panel_bounds(800.0, 600.0, 26.0, 24.0);

        assert_eq!(x, 774.0);
        assert_eq!(y, 243.0);
        assert_eq!(width, 26.0);
        assert_eq!(height, 149.0);
    }

    #[test]
    fn left_item_panel_bounds_match_reference_game_positioning() {
        let (x, y, width, height) = left_item_panel_bounds(600.0, 26.0, 11.0, 24.0);

        assert_eq!(x, 0.0);
        assert_eq!(y, 243.0);
        assert_eq!(width, 34.0);
        assert_eq!(height, 174.0);
    }

    #[test]
    fn timed_indicator_icon_is_flush_right_like_reference_game() {
        assert_eq!(timed_indicator_icon_x(800.0, 16.0), 784.0);
        assert_eq!(timed_indicator_icon_x(1366.0, 24.0), 1342.0);
    }
}
