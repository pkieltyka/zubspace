use super::*;

mod bots;
mod local;
mod network;

impl Game {
    fn arena_score_leader_id(&self) -> Option<u16> {
        crate::scoreboard::arena_score_leader(self.network_world.players.values().map(|player| {
            (
                player.player_id,
                player.ship,
                player.kill_points,
                player.flag_points,
            )
        }))
    }

    /// The bot icon with its left edge `x_shift` screen pixels from the
    /// name anchor at `offset`, vertically centred on the name's line.
    fn draw_camera_relative_bot_icon(&self, offset: Vec2, x_shift: f32, color: TextColor) {
        let anchor = camera_relative_ship_label_position(
            &self.camera,
            offset,
            vec2(screen_width(), screen_height()),
        );
        set_default_camera();
        draw_bot_icon(
            vec2((anchor.x + x_shift).floor(), (anchor.y - 4.0).floor()),
            bot_icon_color(color),
        );
        set_camera(&self.camera);
    }

    /// The score leader's spinning badge just right of a centred name.
    fn draw_camera_relative_leader_badge(&self, offset: Vec2, label: &str) {
        let scale = SHIP_LABEL_FONT_SIZE as f32 / self.assets.tall_font.line_height();
        let half = self.assets.tall_font.measure_width_scaled(label, scale) * 0.5;
        self.draw_camera_relative_badge_at_left(offset + vec2(half + SHIP_NAME_BADGE_GAP, 0.0));
    }

    /// Where line `line` of a ship's names goes: line 0 is the ship's own
    /// name, later lines are attached turrets. Names sit centred above the
    /// ship, or left-aligned at its lower right when the player chose that
    /// (Esc, N), as in the reference game's screenshots.
    fn ship_name_placement(&self, ship_offset: Vec2, line: usize) -> (Vec2, TextAlign) {
        if self.display.name_below_right {
            (
                ship_offset + SHIP_NAME_BELOW_RIGHT_OFFSET + vec2(0.0, line as f32 * 14.0),
                TextAlign::Left,
            )
        } else {
            let y = if line == 0 {
                -34.0
            } else {
                -50.0 - (line - 1) as f32 * 16.0
            };
            (ship_offset + vec2(0.0, y), TextAlign::Center)
        }
    }

    /// A ship's name label (`Name(bounty)`), placed per the player's choice,
    /// with the bot icon before it and the score leader's badge after it as
    /// `marks` says.
    pub(in crate::game::render) fn draw_ship_name(
        &self,
        ship_pos: Vec2,
        line: usize,
        label: &str,
        color: TextColor,
        marks: NameMarks,
    ) {
        self.draw_camera_relative_ship_name(
            ship_pos - self.camera.target,
            line,
            label,
            color,
            marks,
        );
    }

    fn draw_camera_relative_ship_name(
        &self,
        ship_offset: Vec2,
        line: usize,
        label: &str,
        color: TextColor,
        marks: NameMarks,
    ) {
        // The bot icon goes before the name and the leader's badge after it,
        // where the reference game puts its spinning logo.
        let (mut offset, align) = self.ship_name_placement(ship_offset, line);
        if align == TextAlign::Left {
            // The bot icon takes the name's place and pushes the name right.
            if marks.bot {
                self.draw_camera_relative_bot_icon(offset, 0.0, color);
                offset += vec2(BOT_ICON_SPACE, 0.0);
            }
            self.draw_camera_relative_ship_label_text_aligned(offset, label, color, align);
            if marks.leader {
                let scale = SHIP_LABEL_FONT_SIZE as f32 / self.assets.tall_font.line_height();
                let width = self.assets.tall_font.measure_width_scaled(label, scale);
                self.draw_camera_relative_badge_at_left(
                    offset + vec2(width + SHIP_NAME_BADGE_GAP, 0.0),
                );
            }
            return;
        }
        // A centred name keeps its place; the marks sit either side of it.
        self.draw_camera_relative_ship_label_text_aligned(offset, label, color, align);
        if marks.bot {
            let scale = SHIP_LABEL_FONT_SIZE as f32 / self.assets.tall_font.line_height();
            let half = self.assets.tall_font.measure_width_scaled(label, scale) * 0.5;
            self.draw_camera_relative_bot_icon(offset, -half - BOT_ICON_SPACE, color);
        }
        if marks.leader {
            self.draw_camera_relative_leader_badge(offset, label);
        }
    }

    fn draw_camera_relative_badge_at_left(&self, offset: Vec2) {
        let anchor = camera_relative_ship_label_position(
            &self.camera,
            offset,
            vec2(screen_width(), screen_height()),
        );
        set_default_camera();
        draw_texture_ex(
            &self.assets.leader_badge.texture,
            anchor.x.floor(),
            (anchor.y - 8.0).floor(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(self.assets.leader_badge.frame_size),
                source: Some(self.assets.leader_badge.source_at(get_time() as f32)),
                ..Default::default()
            },
        );
        set_camera(&self.camera);
    }

    fn draw_camera_relative_ship_label_text_aligned(
        &self,
        offset: Vec2,
        label: &str,
        color: TextColor,
        align: TextAlign,
    ) {
        let scale = SHIP_LABEL_FONT_SIZE as f32 / self.assets.tall_font.line_height();
        let pos = camera_relative_ship_label_position(
            &self.camera,
            offset,
            vec2(screen_width(), screen_height()),
        );
        let y = pos.y - self.assets.tall_font.line_height_scaled(scale) * 0.5;
        set_default_camera();
        self.assets.tall_font.draw_tinted_scaled(
            label,
            pos.x + 1.0,
            y + 1.0,
            TextColor::White,
            Color::from_rgba(0, 0, 0, 210),
            align,
            scale,
        );
        self.assets
            .tall_font
            .draw_scaled(label, pos.x, y, color, align, scale);
        set_camera(&self.camera);
    }

    pub(in crate::game::render) fn draw_ship_label(&self, pos: Vec2, label: &str, color: Color) {
        self.draw_camera_relative_ship_label(pos - self.camera.target, label, color);
    }

    fn draw_camera_relative_ship_label(&self, offset: Vec2, label: &str, color: Color) {
        self.draw_camera_relative_ship_label_aligned(offset, label, color, TextAlign::Center);
    }

    /// A ship's name and, when its energy is low, that energy. Above the ship
    /// the energy sits over the centred name. At the lower right it takes the
    /// name's line and the name drops one line, as in the reference game.
    /// Returns the line the name took, so attached-turret names follow it.
    pub(in crate::game::render) fn draw_ship_name_and_energy(
        &self,
        ship_pos: Vec2,
        label: &str,
        color: TextColor,
        marks: NameMarks,
        energy: Option<(String, Color)>,
    ) -> usize {
        self.draw_camera_relative_ship_name_and_status(
            ship_pos - self.camera.target,
            label,
            color,
            marks,
            energy.as_slice(),
        )
    }

    /// A ship's name with status lines (the ball's throw countdown, low
    /// energy) in the order given, top to bottom. Above the ship they stack
    /// over the centred name; at the lower right they take the first lines
    /// and the name follows them, as in the reference game. Returns the line
    /// the name took.
    fn draw_camera_relative_ship_name_and_status(
        &self,
        ship_offset: Vec2,
        label: &str,
        color: TextColor,
        marks: NameMarks,
        status: &[(String, Color)],
    ) -> usize {
        let name_line = ship_name_line(self.display.name_below_right, status.len());
        self.draw_camera_relative_ship_name(ship_offset, name_line, label, color, marks);
        for (index, (text, status_color)) in status.iter().enumerate() {
            if self.display.name_below_right {
                let (offset, align) = self.ship_name_placement(ship_offset, index);
                self.draw_camera_relative_ship_label_aligned(offset, text, *status_color, align);
            } else {
                let above = (status.len() - index) as f32;
                self.draw_camera_relative_ship_label(
                    ship_offset + vec2(0.0, -34.0 - 14.0 * above),
                    text,
                    *status_color,
                );
            }
        }
        name_line
    }

    fn draw_camera_relative_ship_label_aligned(
        &self,
        offset: Vec2,
        label: &str,
        color: Color,
        align: TextAlign,
    ) {
        let scale = SHIP_LABEL_FONT_SIZE as f32 / self.assets.tall_font.line_height();
        let pos = camera_relative_ship_label_position(
            &self.camera,
            offset,
            vec2(screen_width(), screen_height()),
        );
        let y = pos.y - self.assets.tall_font.line_height_scaled(scale) * 0.5;
        set_default_camera();
        self.assets.tall_font.draw_tinted_scaled(
            label,
            pos.x + 1.0,
            y + 1.0,
            TextColor::White,
            Color::from_rgba(0, 0, 0, 210),
            align,
            scale,
        );
        self.assets.tall_font.draw_tinted_scaled(
            label,
            pos.x,
            y,
            TextColor::White,
            color,
            align,
            scale,
        );
        set_camera(&self.camera);
    }

    pub(in crate::game::render) fn draw_emp_spark_at(&self, pos: Vec2, time: f32) {
        draw_texture_ex(
            &self.assets.emp_spark.texture,
            pos.x - 20.0,
            pos.y - 20.0,
            Color::from_rgba(180, 195, 255, 230),
            DrawTextureParams {
                dest_size: Some(self.assets.emp_spark.frame_size),
                source: Some(self.assets.emp_spark.source_at(time)),
                ..Default::default()
            },
        );
    }

    pub(in crate::game::render) fn draw_ship_sprite(
        &self,
        pos: Vec2,
        orientation: f32,
        ship_type: usize,
        color: Color,
    ) {
        let frame = ship_sprite_frame(orientation);
        if let Some(texture) = self.active_lvz_ship_texture(ship_type) {
            let frame_size = lvz_single_ship_frame_size(texture.width, texture.height);
            let source =
                lvz_source_for_frame(frame_size, frame, (texture.width / frame_size.x) as usize);
            draw_texture_ex(
                &texture.texture,
                pos.x - frame_size.x * 0.5,
                pos.y - frame_size.y * 0.5,
                color,
                DrawTextureParams {
                    dest_size: Some(frame_size),
                    source: Some(source),
                    ..Default::default()
                },
            );
            return;
        }

        let index = ship_type * 40 + frame;
        let columns = (self.assets.ships.width() / SHIP_FRAME) as usize;
        let source = Rect::new(
            (index % columns) as f32 * SHIP_FRAME,
            (index / columns) as f32 * SHIP_FRAME,
            SHIP_FRAME,
            SHIP_FRAME,
        );

        draw_texture_ex(
            &self.assets.ships,
            pos.x - SHIP_FRAME * 0.5,
            pos.y - SHIP_FRAME * 0.5,
            color,
            DrawTextureParams {
                dest_size: Some(vec2(SHIP_FRAME, SHIP_FRAME)),
                source: Some(source),
                ..Default::default()
            },
        );
    }

    fn active_lvz_ship_texture(&self, ship_type: usize) -> Option<&LvzTexture> {
        self.active_lvz_texture_by_stem(&format!("ship{}", ship_type + 1))
    }

    pub(in crate::game::render) fn draw_turret_sprite(
        &self,
        pos: Vec2,
        orientation: f32,
        color: Color,
    ) {
        let frame = ship_sprite_frame(orientation);
        let source = self.assets.turrets.source_for_frame(frame);

        draw_texture_ex(
            &self.assets.turrets.texture,
            pos.x - self.assets.turrets.frame_size.x * 0.5,
            pos.y - self.assets.turrets.frame_size.y * 0.5,
            color,
            DrawTextureParams {
                dest_size: Some(self.assets.turrets.frame_size),
                source: Some(source),
                ..Default::default()
            },
        );
    }

    pub(in crate::game::render) fn draw_flag_sprite(&self, pos: Vec2, time: f32, team: bool) {
        self.draw_flag_sprite_at(pos, time, team);
    }
}

/// The line a ship's name takes: below its low-energy reading at the lower
/// right, otherwise the first line.
fn ship_name_line(name_below_right: bool, status_lines: usize) -> usize {
    if name_below_right { status_lines } else { 0 }
}

/// Lower-right name anchor relative to the ship centre, measured from the
/// reference game's screenshots (the name starts 14 px right, centred 20 px down).
const SHIP_NAME_BELOW_RIGHT_OFFSET: Vec2 = vec2(14.0, 20.0);
/// Space between the end of a name and the leader badge after it.
const SHIP_NAME_BADGE_GAP: f32 = 4.0;
/// The bot icon's 8 pixels plus a 3-pixel gap before the name.
pub(in crate::game) const BOT_ICON_SPACE: f32 = 11.0;

/// What goes before a ship's name: the score leader's badge, then the bot
/// icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::game) struct NameMarks {
    pub(in crate::game) leader: bool,
    pub(in crate::game) bot: bool,
}

/// The bot icon: an 8x8 robot head (antenna, two eyes, a mouth), so bots read
/// as bots at a glance in ship labels and the player list.
const BOT_ICON: [&str; 8] = [
    "...##...", "########", "#......#", "#.#..#.#", "#......#", "#.####.#", "#......#", "########",
];

/// Draws the bot icon with its top-left pixel at `top_left` (screen pixels).
pub(in crate::game) fn draw_bot_icon(top_left: Vec2, color: Color) {
    for (y, row) in BOT_ICON.iter().enumerate() {
        for (x, pixel) in row.bytes().enumerate() {
            if pixel == b'#' {
                draw_rectangle(
                    top_left.x + x as f32,
                    top_left.y + y as f32,
                    1.0,
                    1.0,
                    color,
                );
            }
        }
    }
}

/// The icon takes its name's colour, a little dimmer, so it stays a quiet
/// marker beside the name.
pub(in crate::game) fn bot_icon_color(color: TextColor) -> Color {
    let base = match color {
        TextColor::Yellow => Color::from_rgba(255, 214, 64, 255),
        TextColor::Green => Color::from_rgba(120, 220, 150, 255),
        TextColor::DarkRed => Color::from_rgba(200, 50, 40, 255),
        TextColor::Blue => Color::from_rgba(150, 190, 255, 255),
        TextColor::White => Color::from_rgba(200, 200, 200, 255),
        TextColor::Purple => Color::from_rgba(181, 132, 239, 255),
    };
    Color::new(base.r, base.g, base.b, 0.85)
}

fn camera_relative_ship_label_position(camera: &Camera2D, offset: Vec2, screen: Vec2) -> Vec2 {
    // Project the camera-relative delta with the linear transform. Projecting
    // target+offset as an absolute point cancels large f32 world terms only
    // after scaling; around half pixels that flips rounding by one pixel.
    // Camera offset is already in clip space and remains part of the result.
    let projected =
        camera.matrix().transform_vector3(offset.extend(0.0)) + camera.offset.extend(0.0);
    vec2(
        (projected.x * 0.5 + 0.5) * screen.x,
        (0.5 - projected.y * 0.5) * screen.y,
    )
    .round()
}

pub(super) fn ship_sprite_frame(orientation: f32) -> usize {
    usize::from(crate::continuum_position::protocol_direction(orientation))
}

fn ship_label_team_color() -> TextColor {
    TextColor::Yellow
}

fn ship_label_enemy_color() -> TextColor {
    TextColor::Blue
}

fn ship_label_objective_color() -> TextColor {
    TextColor::DarkRed
}

/// A name's colour: red for a flag carrier, or for an enemy carrying the
/// ball (a teammate with the ball stays yellow, as in the reference game),
/// otherwise yellow for teammates and blue for enemies.
pub(super) fn ship_label_color_for_frequency(
    player_frequency: u16,
    viewer_frequency: u16,
    flag_carrier: bool,
    ball_carrier: bool,
) -> TextColor {
    if flag_carrier || (ball_carrier && player_frequency != viewer_frequency) {
        ship_label_objective_color()
    } else if player_frequency == viewer_frequency {
        ship_label_team_color()
    } else {
        ship_label_enemy_color()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_energy_pushes_a_lower_right_name_down_one_line() {
        assert_eq!(ship_name_line(false, 0), 0);
        assert_eq!(
            ship_name_line(false, 2),
            0,
            "above the ship, status lines sit over the name"
        );
        assert_eq!(ship_name_line(true, 0), 0);
        assert_eq!(ship_name_line(true, 1), 1, "energy takes the name's line");
        assert_eq!(
            ship_name_line(true, 2),
            2,
            "the ball countdown and energy both come before the name"
        );
    }

    #[test]
    fn local_ship_label_anchor_does_not_jitter_as_follow_camera_moves() {
        for screen in [
            vec2(1885.0, 1279.0),
            vec2(1440.0, 1000.0),
            vec2(1279.0, 721.0),
        ] {
            let mut camera = Camera2D {
                zoom: vec2(2.0 / screen.x, 2.0 / screen.y),
                ..Default::default()
            };
            for offset in [vec2(0.0, -34.0), vec2(0.0, -48.0)] {
                let expected = camera_relative_ship_label_position(&camera, offset, screen);
                for step in 0..4096 {
                    camera.target =
                        vec2(8000.0 + step as f32 * 0.123, 8100.0 + step as f32 * 0.349);
                    assert_eq!(
                        camera_relative_ship_label_position(&camera, offset, screen),
                        expected,
                        "camera-relative name/energy anchor must be translation invariant at {screen:?}, {:?}",
                        camera.target
                    );
                }
            }
        }
    }

    #[test]
    fn turning_ship_sprite_uses_the_same_lower_bin_as_its_gun() {
        // The reference game's PlayerManager::Render and WeaponManager::FireWeapons
        // both cast orientation * 40 to u8. Nearest-frame rounding shows the
        // next nine-degree nose before the gun can face in that direction.
        assert_eq!(ship_sprite_frame(0.019), 0);
        for direction in 0..40 {
            for part in [0.1_f32, 0.49, 0.51, 0.9] {
                let orientation = (direction as f32 + part) / 40.0;
                assert_eq!(ship_sprite_frame(orientation), direction);
                assert_eq!(
                    ship_sprite_frame(orientation),
                    usize::from(crate::continuum_position::protocol_direction(orientation))
                );
            }
        }
        assert_eq!(ship_sprite_frame(0.999), 39);
        assert_eq!(ship_sprite_frame(1.0), 0);
    }

    #[test]
    fn ship_label_color_matches_reference_game_team_enemy_priority() {
        assert_eq!(
            ship_label_color_for_frequency(7, 7, false, false),
            ship_label_team_color()
        );
        assert_eq!(
            ship_label_color_for_frequency(8, 7, false, false),
            ship_label_enemy_color()
        );
        assert_eq!(
            ship_label_color_for_frequency(7, 7, true, false),
            ship_label_objective_color()
        );
        assert_eq!(
            ship_label_color_for_frequency(8, 7, true, false),
            ship_label_objective_color()
        );
        // An enemy carrying the ball is red; a teammate carrying it stays
        // yellow (PlayerManager::RenderPlayerName).
        assert_eq!(
            ship_label_color_for_frequency(8, 7, false, true),
            ship_label_objective_color()
        );
        assert_eq!(
            ship_label_color_for_frequency(7, 7, false, true),
            ship_label_team_color()
        );
    }
}
