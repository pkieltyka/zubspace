use crate::scoreboard::ScoreboardEntry;

/// Which of the reference game's stat box views the player list draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum PlayerListView {
    /// The 452-pixel table: name, score, wins, losses, rating, average.
    Full,
    /// The narrow Points view: names and scores only. `max_points` is the
    /// highest score shown, which sets the score column's width.
    Points { max_points: u64 },
}

/// The reference game's Points view is 124 pixels plus 8 per digit of the
/// highest score, never fewer than six digits.
fn points_view_width(max_points: u64) -> f32 {
    let digits = max_points.max(1).ilog10() as usize + 1;
    124.0 + digits.max(6) as f32 * 8.0
}

pub(super) struct ScoreboardLayout {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) text_x: f32,
    pub(super) header_height: f32,
    pub(super) footer_height: f32,
    pub(super) row_height: f32,
    pub(super) score_right: f32,
    pub(super) kills_right: f32,
    pub(super) deaths_right: f32,
    pub(super) rating_right: f32,
    pub(super) average_right: f32,
    pub(super) wrapped_rows: bool,
    /// The narrow Points view: only the score column is drawn.
    pub(super) compact: bool,
    pub(super) visible_player_rows: usize,
    pub(super) hidden_player_rows: usize,
}

#[cfg(test)]
pub(super) fn scoreboard_layout(
    screen_width: f32,
    screen_height: f32,
    player_rows: usize,
) -> ScoreboardLayout {
    scoreboard_layout_with_row_limit(
        screen_width,
        screen_height,
        player_rows,
        crate::game::display_preferences::DEFAULT_PLAYER_LIST_ROWS,
        PlayerListView::Full,
    )
}

/// `row_limit` is the player's chosen list size (Shift+PgUp/PgDn).
pub(super) fn scoreboard_layout_with_row_limit(
    screen_width: f32,
    screen_height: f32,
    player_rows: usize,
    row_limit: usize,
    view: PlayerListView,
) -> ScoreboardLayout {
    // The reference game's Full view uses 452 pixels and 12-pixel rows. Score replaces
    // its unused squad column; narrow windows wrap stats rather than hide them. The
    // Points view is narrow enough that it never wraps.
    let (natural_width, compact) = match view {
        PlayerListView::Full => (452.0_f32, false),
        PlayerListView::Points { max_points } => (points_view_width(max_points), true),
    };
    let width = natural_width.min((screen_width - 8.0).max(1.0));
    let wrapped_rows = !compact && width < natural_width;
    // The reference game defaults to twenty rows and limits its sliding view to 3/4
    // of the screen. The player can change the row count; the 3/4 limit stays.
    let height_budget = (screen_height * 0.75).min((screen_height - 8.0).max(0.0));
    let header_height = if wrapped_rows { 28.0_f32 } else { 16.0_f32 }.min(height_budget);
    let row_height = if wrapped_rows { 24.0 } else { 12.0 };
    let capacity = |footer: f32| {
        (((height_budget - header_height - footer).max(0.0) / row_height) as usize)
            .min(row_limit.max(1))
    };
    let footer_height =
        if player_rows > capacity(0.0) && height_budget >= header_height + row_height + 14.0 {
            14.0
        } else {
            0.0
        };
    let visible_player_rows = player_rows.min(capacity(footer_height));
    ScoreboardLayout {
        x: 4.0,
        y: 4.0,
        width,
        height: header_height + visible_player_rows as f32 * row_height + footer_height,
        text_x: 12.0,
        header_height,
        footer_height,
        row_height,
        wrapped_rows,
        compact,
        score_right: if wrapped_rows || compact {
            width
        } else {
            228.0
        },
        kills_right: if wrapped_rows { width * 0.2 } else { 284.0 },
        deaths_right: if wrapped_rows { width * 0.4 } else { 340.0 },
        rating_right: if wrapped_rows { width * 0.63 } else { 396.0 },
        average_right: width,
        visible_player_rows,
        hidden_player_rows: player_rows.saturating_sub(visible_player_rows),
    }
}

pub(super) fn scoreboard_name(row: &ScoreboardEntry) -> String {
    row.name.chars().take(12).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_view_preserves_reference_desktop_geometry_and_wraps_narrow_rows() {
        for width in [640.0, 1280.0] {
            let panel = scoreboard_layout(width, 720.0, 16);
            assert_eq!(
                (panel.x, panel.y, panel.width, panel.height),
                (4.0, 4.0, 452.0, 208.0)
            );
            assert!(!panel.wrapped_rows);
            assert_eq!(panel.visible_player_rows, 16);
        }
        let panel = scoreboard_layout(320.0, 720.0, 16);
        assert_eq!(panel.width, 312.0);
        assert!(panel.wrapped_rows);
        assert_eq!(panel.row_height, 24.0);
        assert_eq!(panel.height, 412.0);
    }

    #[test]
    fn points_view_is_names_and_scores_at_the_reference_width() {
        let points = |max_points| {
            scoreboard_layout_with_row_limit(
                1280.0,
                720.0,
                16,
                20,
                PlayerListView::Points { max_points },
            )
        };
        // Six digits at least: 124 + 6 * 8.
        for max_points in [0, 7, 999_999] {
            let panel = points(max_points);
            assert_eq!(panel.width, 172.0);
            assert!(panel.compact && !panel.wrapped_rows);
            assert_eq!(panel.score_right, panel.width);
        }
        assert_eq!(points(1_234_567).width, 180.0);
        assert_eq!(points(u64::from(u32::MAX) * 2).width, 124.0 + 10.0 * 8.0);
        // Same rows and height as the full view; a tiny window still fits.
        let full = scoreboard_layout(1280.0, 720.0, 16);
        assert_eq!(points(5).height, full.height);
        assert_eq!(points(5).visible_player_rows, full.visible_player_rows);
        let tiny = scoreboard_layout_with_row_limit(
            100.0,
            720.0,
            16,
            20,
            PlayerListView::Points { max_points: 5 },
        );
        assert_eq!(tiny.width, 92.0);
        assert!(!tiny.wrapped_rows);
        // Twelve-character names end before the score column starts.
        assert!(12.0 + 12.0 * 8.0 < points(0).width - 6.0 * 8.0);
    }

    #[test]
    fn short_viewports_scroll_without_extending_below_the_screen() {
        let panel = scoreboard_layout(320.0, 160.0, 40);
        assert!(panel.visible_player_rows < 40);
        assert_eq!(panel.hidden_player_rows, 40 - panel.visible_player_rows);
        assert!(panel.y + panel.height <= 156.0);
    }

    #[test]
    fn chosen_row_limit_shrinks_and_grows_within_three_quarters_of_the_screen() {
        let small = scoreboard_layout_with_row_limit(1280.0, 1080.0, 500, 5, PlayerListView::Full);
        assert_eq!(small.visible_player_rows, 5);
        let large =
            scoreboard_layout_with_row_limit(1280.0, 1080.0, 500, 100, PlayerListView::Full);
        assert!(large.visible_player_rows > 20);
        assert!(large.y + large.height <= 1080.0 * 0.75 + 4.0);
    }

    #[test]
    fn large_rosters_stop_at_twenty_rows_and_reserve_scroll_guidance() {
        for width in [320.0, 1280.0] {
            let twenty = scoreboard_layout(width, 1080.0, 20);
            let full = scoreboard_layout(width, 1080.0, 500);
            assert_eq!(twenty.visible_player_rows, 20);
            assert_eq!(full.visible_player_rows, 20);
            assert_eq!(full.hidden_player_rows, 480);
            assert_eq!(full.height, twenty.height + full.footer_height);
            assert_eq!(full.footer_height, 14.0);
        }
        for height in [0.0, 16.0, 80.0, 160.0, 320.0, 720.0] {
            for width in [320.0, 1280.0] {
                let panel = scoreboard_layout(width, height, 500);
                assert!(panel.height <= (height * 0.75).min((height - 8.0).max(0.0)));
                assert!(panel.visible_player_rows <= 20);
            }
        }
    }
}
