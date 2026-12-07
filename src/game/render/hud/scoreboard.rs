use super::*;
use crate::game::render::ships::{BOT_ICON_SPACE, bot_icon_color, draw_bot_icon};
use crate::scoreboard::{PlayerListLine, player_list_lines};

mod layout;
pub(in crate::game) use layout::PlayerListView;
use layout::{scoreboard_layout_with_row_limit, scoreboard_name};

/// A player list row is yellow for the viewer and anyone on the viewer's
/// frequency (team) and white for everyone else, as the reference game's stat
/// box draws it. In free-for-all zones every player has their own frequency,
/// so only the viewer's own row is yellow.
fn player_list_row_color(
    row: &crate::scoreboard::ScoreboardEntry,
    viewer_frequency: u16,
) -> TextColor {
    if row.local || row.frequency == Some(viewer_frequency) {
        TextColor::Yellow
    } else {
        TextColor::White
    }
}

/// A team header's text: the frequency as four digits and a dashed rule out to
/// the score column, or only the rule for the spectators. The player count is
/// drawn separately, right-aligned in the score column.
fn team_header_text(frequency: Option<u16>, chars: usize) -> String {
    match frequency {
        Some(frequency) => {
            let number = format!("{frequency:04}");
            let dashes = chars.saturating_sub(number.len());
            format!("{number}{}", "-".repeat(dashes))
        }
        None => "-".repeat(chars),
    }
}

impl Game {
    pub(in crate::game) fn player_list_rows(&self) -> Vec<crate::scoreboard::ScoreboardEntry> {
        let mut rows = scoreboard_entries(
            self.local_player_name(),
            self.bot_score,
            self.player_deaths,
            self.player_bounty,
            self.flag_score,
            self.ball_score,
            self.ship.ship_type,
            self.ship.energy,
            &self.bots,
            &self.network_world,
        );
        rows.sort_by(|a, b| {
            b.local.cmp(&a.local).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        });
        rows
    }

    /// The player list's lines: players, under team headers in team play.
    pub(in crate::game) fn player_list_lines(&self) -> Vec<PlayerListLine> {
        player_list_lines(self.player_list_rows())
    }

    /// The view the player chose with F2, sized for these lines.
    pub(in crate::game) fn player_list_view(&self, lines: &[PlayerListLine]) -> PlayerListView {
        if self.display.player_list_compact {
            PlayerListView::Points {
                max_points: lines
                    .iter()
                    .filter_map(PlayerListLine::entry)
                    .map(|row| row.total_score())
                    .max()
                    .unwrap_or(0),
            }
        } else {
            PlayerListView::Full
        }
    }

    fn player_list_layout(
        &self,
        width: f32,
        height: f32,
        lines: &[PlayerListLine],
    ) -> layout::ScoreboardLayout {
        scoreboard_layout_with_row_limit(
            width,
            height,
            lines.len(),
            self.display.player_list_rows,
            self.player_list_view(lines),
        )
    }

    pub(in crate::game) fn player_list_max_scroll(&self, width: f32, height: f32) -> usize {
        let lines = self.player_list_lines();
        lines.len().saturating_sub(
            self.player_list_layout(width, height, &lines)
                .visible_player_rows,
        )
    }

    pub(in crate::game) fn player_list_geometry(
        &self,
        width: f32,
        height: f32,
        lines: &[PlayerListLine],
    ) -> (Rect, usize) {
        let layout = self.player_list_layout(width, height, lines);
        (
            Rect::new(layout.x, layout.y, layout.width, layout.height),
            layout.visible_player_rows,
        )
    }

    /// The player whose row in the open player list is at `position` (screen
    /// pixels), if any. Team headers and the list's header are not players.
    pub(in crate::game) fn player_list_player_at(&self, position: Vec2) -> Option<u16> {
        if !self.scoreboard_visible {
            return None;
        }
        let lines = self.player_list_lines();
        let layout = self.player_list_layout(screen_width(), screen_height(), &lines);
        let rows_top = layout.y + layout.header_height;
        let rows_height = layout.visible_player_rows as f32 * layout.row_height;
        if position.x < layout.x
            || position.x >= layout.x + layout.width
            || position.y < rows_top
            || position.y >= rows_top + rows_height
        {
            return None;
        }
        let start = self
            .scoreboard_scroll
            .offset
            .min(lines.len().saturating_sub(layout.visible_player_rows));
        let row = ((position.y - rows_top) / layout.row_height) as usize;
        lines.get(start + row)?.player_id()
    }

    pub(super) fn draw_scoreboard(&self) {
        let rows = self.player_list_lines();
        let layout = self.player_list_layout(screen_width(), screen_height(), &rows);
        let players = rows.iter().filter_map(PlayerListLine::entry).count();
        if layout.visible_player_rows == 0 {
            return;
        }
        draw_rectangle(
            layout.x,
            layout.y,
            layout.width,
            layout.height,
            Color::from_rgba(8, 11, 17, 235),
        );
        draw_rectangle_lines(
            layout.x,
            layout.y,
            layout.width,
            layout.height,
            1.0,
            Color::from_rgba(155, 175, 195, 200),
        );
        self.assets.tall_font.draw_scaled(
            &players.to_string(),
            layout.x + 49.0,
            layout.y + 1.0,
            TextColor::Green,
            TextAlign::Center,
            1.0,
        );
        let headers: &[(&str, f32, bool)] = if layout.compact {
            &[("Points", layout.score_right, false)]
        } else {
            &[
                ("Score", layout.score_right, false),
                ("W", layout.kills_right, true),
                ("L", layout.deaths_right, true),
                ("R", layout.rating_right, true),
                ("Ave", layout.average_right, true),
            ]
        };
        for &(label, right, stats) in headers {
            let y = layout.y
                + 1.0
                + if stats && layout.wrapped_rows {
                    12.0
                } else {
                    0.0
                };
            self.assets.tall_font.draw_scaled(
                label,
                right,
                y,
                TextColor::Green,
                TextAlign::Right,
                1.0,
            );
        }
        draw_line(
            layout.x,
            layout.y + layout.header_height - 2.0,
            layout.x + layout.width,
            layout.y + layout.header_height - 2.0,
            1.0,
            Color::from_rgba(155, 175, 195, 200),
        );
        let start = self
            .scoreboard_scroll
            .offset
            .min(rows.len().saturating_sub(layout.visible_player_rows));
        let viewer_frequency = self.viewer_frequency();
        for (index, line) in rows
            .iter()
            .skip(start)
            .take(layout.visible_player_rows)
            .enumerate()
        {
            let row_y = layout.y + layout.header_height + index as f32 * layout.row_height;
            let row = match line {
                PlayerListLine::Player(row) => row,
                PlayerListLine::Team { frequency, players } => {
                    // As the reference game's Team Sort: dark red, from the
                    // list's left edge to its right one, the count in the
                    // last column (Ave in the full table, Points in the
                    // narrow view).
                    let header_x = layout.x + 2.0;
                    let count = players.to_string();
                    let count_right = layout.average_right;
                    let rule_end = count_right - (count.len() + 1) as f32 * 8.0;
                    let chars = ((rule_end - header_x) / 8.0).max(0.0) as usize;
                    self.assets.tall_font.draw_scaled(
                        &team_header_text(*frequency, chars),
                        header_x,
                        row_y,
                        TextColor::DarkRed,
                        TextAlign::Left,
                        1.0,
                    );
                    self.assets.tall_font.draw_scaled(
                        &count,
                        count_right,
                        row_y,
                        TextColor::DarkRed,
                        TextAlign::Right,
                        1.0,
                    );
                    continue;
                }
            };
            if self.spectator_mode
                && row.player_id.is_some()
                && row.player_id == self.spectating_player_id
            {
                // The player this spectator follows.
                draw_rectangle(
                    layout.x + 1.0,
                    row_y,
                    layout.width - 2.0,
                    layout.row_height,
                    Color::from_rgba(40, 70, 110, 200),
                );
            }
            let name = scoreboard_name(row);
            let name_color = player_list_row_color(row, viewer_frequency);
            let mut name_x = layout.text_x;
            if row.bot {
                // Before the name, which moves right to make room; a full
                // 12-character name still ends clear of the score column.
                draw_bot_icon(
                    vec2(name_x.floor(), row_y + 2.0),
                    bot_icon_color(name_color),
                );
                name_x += BOT_ICON_SPACE;
            }
            self.assets.tall_font.draw_scaled(
                &name,
                name_x,
                row_y,
                name_color,
                TextAlign::Left,
                1.0,
            );
            let color = player_list_row_color(row, viewer_frequency);
            let mut values = vec![(row.total_score().to_string(), layout.score_right, false)];
            if !layout.compact {
                values.extend([
                    (row.kills.to_string(), layout.kills_right, true),
                    (row.deaths.to_string(), layout.deaths_right, true),
                    (row.rating().to_string(), layout.rating_right, true),
                    (
                        format!("{:.1}", row.average_bounty()),
                        layout.average_right,
                        true,
                    ),
                ]);
            }
            for (value, right, stats) in values {
                let y = row_y
                    + if stats && layout.wrapped_rows {
                        12.0
                    } else {
                        0.0
                    };
                self.assets
                    .tall_font
                    .draw_scaled(&value, right, y, color, TextAlign::Right, 1.0);
            }
        }
        if layout.hidden_player_rows > 0 {
            let track = layout.visible_player_rows as f32 * layout.row_height;
            let thumb =
                (track * layout.visible_player_rows as f32 / rows.len().max(1) as f32).max(2.0);
            let progress =
                start as f32 / rows.len().saturating_sub(layout.visible_player_rows).max(1) as f32;
            draw_rectangle(
                layout.x + layout.width - 3.0,
                layout.y + layout.header_height,
                2.0,
                track,
                Color::from_rgba(80, 100, 125, 160),
            );
            draw_rectangle(
                layout.x + layout.width - 3.0,
                layout.y + layout.header_height + progress * (track - thumb),
                2.0,
                thumb,
                WHITE,
            );
            if layout.footer_height > 0.0 {
                let first = start + 1;
                let last = start + layout.visible_player_rows;
                self.assets.tall_font.draw_scaled(
                    &if layout.compact {
                        // The narrow view has room for the range only.
                        format!("{first}-{last}/{}", rows.len())
                    } else {
                        format!("{first}-{last} / {}  PGUP/PGDN", rows.len())
                    },
                    layout.text_x,
                    layout.y + layout.header_height + track + 1.0,
                    TextColor::Green,
                    TextAlign::Left,
                    1.0,
                );
            }
        }
    }

    pub(super) fn draw_arena_directory(&self) {
        if self.network_world.arena_directory.is_empty() {
            return;
        }

        let rows = arena_directory_rows(&self.network_world.arena_directory, 12);
        let width = (screen_width() * 0.24).clamp(260.0, 360.0);
        let row_h = 20.0;
        let height = 48.0 + row_h * rows.len() as f32;
        let scoreboard_rows = self.player_list_lines();
        let scoreboard_layout =
            self.player_list_layout(screen_width(), screen_height(), &scoreboard_rows);
        let (x, y) = arena_directory_panel_position(
            screen_width(),
            screen_height(),
            width,
            height,
            scoreboard_layout.x + scoreboard_layout.width,
            scoreboard_layout.y + scoreboard_layout.height,
        );

        draw_rectangle(x, y, width, height, Color::from_rgba(8, 11, 17, 225));
        draw_rectangle_lines(
            x,
            y,
            width,
            height,
            1.0,
            Color::from_rgba(155, 175, 195, 200),
        );
        self.assets.tall_font.draw_scaled(
            "Arena Directory",
            x + 14.0,
            y + 12.0,
            TextColor::Yellow,
            TextAlign::Left,
            1.5,
        );
        self.assets.tall_font.draw_scaled(
            "Arena                  Pop",
            x + 14.0,
            y + 38.0,
            TextColor::Blue,
            TextAlign::Left,
            1.25,
        );

        let mut row_y = y + 68.0;
        for row in rows {
            self.assets.tall_font.draw_scaled(
                &row,
                x + 14.0,
                row_y - 12.0,
                TextColor::White,
                TextAlign::Left,
                1.25,
            );
            row_y += row_h;
        }
    }
}

#[cfg(test)]
mod row_color_tests {
    use super::*;
    use crate::scoreboard::ScoreboardEntry;

    fn row(frequency: Option<u16>, local: bool) -> ScoreboardEntry {
        ScoreboardEntry {
            player_id: None,
            name: String::from("pilot"),
            frequency,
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
            active: true,
            local,
            spectator: false,
            bot: false,
        }
    }

    #[test]
    fn team_headers_show_the_frequency_and_a_rule() {
        assert_eq!(team_header_text(Some(1), 17), "0001-------------");
        assert_eq!(team_header_text(Some(12345), 6), "12345-");
        assert_eq!(team_header_text(None, 5), "-----");
        assert_eq!(team_header_text(Some(0), 2), "0000");
    }

    #[test]
    fn teammates_are_yellow_and_everyone_else_is_blue() {
        let yellow =
            |row: &ScoreboardEntry| matches!(player_list_row_color(row, 1), TextColor::Yellow);
        assert!(yellow(&row(Some(1), true)));
        assert!(yellow(&row(Some(1), false)));
        assert!(!yellow(&row(Some(0), false)));
        assert!(!yellow(&row(None, false)));
        // The viewer's own row is yellow even before its frequency is known.
        assert!(yellow(&row(None, true)));
        assert!(matches!(
            player_list_row_color(&row(Some(0), false), 1),
            TextColor::White
        ));
    }
}
