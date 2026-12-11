use super::*;

/// Which part of the player list is on screen. Space shows or hides the list
/// without taking the flight keys, so it pages with PgUp/PgDn instead of
/// moving a cursor with the arrows.
#[derive(Default)]
pub(in crate::game) struct PlayerListScroll {
    /// First visible row.
    pub(in crate::game) offset: usize,
    /// The row the view is anchored to; always the first visible row.
    pub(in crate::game) selected: usize,
    selected_player_id: Option<u16>,
    pending_pages: i32,
}

impl PlayerListScroll {
    pub(in crate::game) fn queue_pages(&mut self, step: i8) {
        self.pending_pages = (self.pending_pages + i32::from(step)).clamp(-100, 100);
    }

    fn update(&mut self, rows: &[crate::scoreboard::PlayerListLine], visible_rows: usize) {
        // Keep the same network player at the top when others join, leave or
        // change their name. If that player leaves, keep a nearby row.
        if let Some(index) = self
            .selected_player_id
            .and_then(|id| rows.iter().position(|row| row.player_id() == Some(id)))
        {
            self.selected = index;
        }
        let page = visible_rows.max(1);
        let pages = std::mem::take(&mut self.pending_pages);
        let distance = pages.unsigned_abs() as usize * page;
        self.selected = if pages >= 0 {
            self.selected.saturating_add(distance)
        } else {
            self.selected.saturating_sub(distance)
        };
        self.selected = self.selected.min(rows.len().saturating_sub(visible_rows));
        self.offset = self.selected;
        self.selected_player_id = rows.get(self.selected).and_then(|row| row.player_id());
    }
}

impl Game {
    pub(crate) fn update_player_list_input(
        &mut self,
        _render_dt: f32,
        width: f32,
        height: f32,
        _input: &mut RenderInputContext,
    ) {
        if !self.scoreboard_visible {
            self.scoreboard_scroll.pending_pages = 0;
            return;
        }
        let rows = self.player_list_lines();
        let (_, visible_rows) = self.player_list_geometry(width, height, &rows);
        self.scoreboard_scroll.update(&rows, visible_rows);
    }

    /// Display-only keys: Space, PgUp/PgDn, Shift+PgUp/PgDn and the Esc
    /// menu's T and N. Returns true when `kind` is one of them, so callers
    /// never treat it as gameplay.
    pub(in crate::game) fn apply_display_action(&mut self, kind: SemanticInputActionKind) -> bool {
        match kind {
            SemanticInputActionKind::TogglePlayerList => {
                self.scoreboard_visible = !self.scoreboard_visible;
                if self.scoreboard_visible {
                    self.scoreboard_scroll = PlayerListScroll::default();
                }
                self.display
                    .set_player_list_visible(self.scoreboard_visible);
            }
            SemanticInputActionKind::TogglePlayerListView => {
                // As the reference game's F2, this also shows a hidden list.
                let compact = self.display.toggle_player_list_compact();
                if !self.scoreboard_visible {
                    self.scoreboard_visible = true;
                    self.scoreboard_scroll = PlayerListScroll::default();
                    self.display.set_player_list_visible(true);
                }
                self.push_notification(
                    if compact {
                        "Player list: names and points (F2 for full)"
                    } else {
                        "Player list: full"
                    },
                    SKYBLUE,
                );
            }
            SemanticInputActionKind::PlayerListScroll(step) => {
                if self.scoreboard_visible {
                    self.scoreboard_scroll.queue_pages(step);
                }
            }
            SemanticInputActionKind::PlayerListResize(step) => {
                if self.scoreboard_visible {
                    let rows = self.display.resize_player_list(step);
                    self.push_notification(&format!("Player list: {rows} rows"), SKYBLUE);
                }
            }
            SemanticInputActionKind::MenuToggleTextStatus => {
                if self.menu_visible {
                    let text = self.display.toggle_text_status();
                    self.push_notification(
                        if text {
                            "Status display: text"
                        } else {
                            "Status display: icons"
                        },
                        SKYBLUE,
                    );
                }
            }
            SemanticInputActionKind::MenuZoneNews => {
                if self.menu_visible {
                    self.open_zone_news();
                }
            }
            SemanticInputActionKind::MenuToggleNamePosition => {
                if self.menu_visible {
                    let below = self.display.toggle_name_below_right();
                    self.push_notification(
                        if below {
                            "Ship names: lower right"
                        } else {
                            "Ship names: above"
                        },
                        SKYBLUE,
                    );
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize) -> Vec<crate::scoreboard::PlayerListLine> {
        let template = Game::new_network_authority_test()
            .player_list_rows()
            .remove(0);
        (0..count)
            .map(|id| {
                let mut row = template.clone();
                row.player_id = Some(id as u16);
                row.name = format!("Player{id}");
                crate::scoreboard::PlayerListLine::Player(row)
            })
            .collect()
    }

    #[test]
    fn paging_moves_one_screen_and_stops_at_both_ends() {
        let mut scroll = PlayerListScroll::default();
        let rows = rows(45);
        scroll.update(&rows, 20);
        assert_eq!(scroll.offset, 0);
        scroll.queue_pages(1);
        scroll.update(&rows, 20);
        assert_eq!(scroll.offset, 20);
        scroll.queue_pages(1);
        scroll.update(&rows, 20);
        assert_eq!(scroll.offset, 25, "the last page stays full");
        scroll.queue_pages(-1);
        scroll.queue_pages(-1);
        scroll.update(&rows, 20);
        assert_eq!(scroll.offset, 0);
        scroll.update(&rows[..3], 20);
        assert_eq!(scroll.offset, 0);
        scroll.update(&[], 0);
        assert_eq!((scroll.offset, scroll.selected_player_id), (0, None));
    }

    #[test]
    fn top_row_follows_identity_across_roster_changes() {
        let mut rows = rows(40);
        let mut scroll = PlayerListScroll::default();
        scroll.queue_pages(1);
        scroll.update(&rows, 10);
        assert_eq!(scroll.offset, 10);
        let mut newcomer = rows[0].entry().unwrap().clone();
        newcomer.player_id = Some(1000);
        newcomer.name = "Newcomer".into();
        rows.insert(0, crate::scoreboard::PlayerListLine::Player(newcomer));
        scroll.update(&rows, 10);
        assert_eq!(scroll.offset, 11);
        assert_eq!(scroll.selected_player_id, Some(10));
    }

    #[test]
    fn space_toggles_the_list_without_taking_flight_or_weapon_keys() {
        let mut game = Game::new_network_authority_test();
        game.scoreboard_visible = false;
        assert!(game.apply_display_action(SemanticInputActionKind::TogglePlayerList));
        assert!(game.scoreboard_visible);
        assert!(game.display.player_list_visible);
        let mut input = RenderInputContext::from_keys(
            [KeyCode::Up, KeyCode::LeftControl],
            [KeyCode::Up, KeyCode::LeftControl],
        );
        game.update_player_list_input(0.016, 1280.0, 720.0, &mut input);
        assert!(
            !input.drain_actions().is_empty(),
            "the open list leaves gameplay edges for the ship"
        );
        assert!(game.apply_display_action(SemanticInputActionKind::TogglePlayerList));
        assert!(!game.scoreboard_visible);
        assert!(!game.apply_display_action(SemanticInputActionKind::PrimaryFireOrSpectate));
    }

    #[test]
    fn f2_switches_to_names_and_points_and_shows_a_hidden_list() {
        let mut game = Game::new_network_authority_test();
        game.scoreboard_visible = false;
        game.display.player_list_compact = false;
        let rows = game.player_list_lines();
        let (full, _) = game.player_list_geometry(1280.0, 720.0, &rows);
        assert_eq!(full.w, 452.0);

        assert!(game.apply_display_action(SemanticInputActionKind::TogglePlayerListView));
        assert!(game.display.player_list_compact);
        assert!(game.scoreboard_visible, "F2 opens a hidden list");
        assert!(game.display.player_list_visible);
        assert!(matches!(
            game.player_list_view(&rows),
            crate::game::render::PlayerListView::Points { .. }
        ));
        let (narrow, visible) = game.player_list_geometry(1280.0, 720.0, &rows);
        assert_eq!(narrow.w, 172.0);
        assert_eq!(visible, rows.len().min(game.display.player_list_rows));

        // A second press returns to the full table and keeps the list open.
        assert!(game.apply_display_action(SemanticInputActionKind::TogglePlayerListView));
        assert!(!game.display.player_list_compact);
        assert!(game.scoreboard_visible);
        assert_eq!(
            game.player_list_view(&rows),
            crate::game::render::PlayerListView::Full
        );
    }

    #[test]
    fn resize_and_menu_toggles_only_act_where_they_belong() {
        let mut game = Game::new_network_authority_test();
        game.scoreboard_visible = false;
        let rows = game.display.player_list_rows;
        assert!(game.apply_display_action(SemanticInputActionKind::PlayerListResize(1)));
        assert_eq!(
            game.display.player_list_rows, rows,
            "hidden list keeps its size"
        );
        game.scoreboard_visible = true;
        game.apply_display_action(SemanticInputActionKind::PlayerListResize(1));
        assert_eq!(game.display.player_list_rows, rows + 1);

        game.menu_visible = false;
        let text = game.display.text_status;
        game.apply_display_action(SemanticInputActionKind::MenuToggleTextStatus);
        assert_eq!(
            game.display.text_status, text,
            "T outside the menu does nothing"
        );
        game.menu_visible = true;
        game.apply_display_action(SemanticInputActionKind::MenuToggleTextStatus);
        game.apply_display_action(SemanticInputActionKind::MenuToggleNamePosition);
        assert_eq!(game.display.text_status, !text);
        assert!(game.display.name_below_right);
    }
}
