//! Per-browser display choices that persist between sessions.
//!
//! These change only how the HUD is drawn, never gameplay. Each is stored by
//! the page as a small integer (`browser_metrics::DisplayPreference`).

use crate::browser_metrics::{DisplayPreference, display_preference, save_display_preference};

/// Player list rows when none were saved. The reference game opens its list
/// at twenty rows.
pub(crate) const DEFAULT_PLAYER_LIST_ROWS: usize = 20;
/// Fewest rows Shift+PgUp can shrink the player list to.
pub(crate) const MIN_PLAYER_LIST_ROWS: usize = 1;
/// Most rows Shift+PgDn can grow the player list to. The list still never
/// grows past three quarters of the screen height.
pub(crate) const MAX_PLAYER_LIST_ROWS: usize = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DisplayPreferences {
    /// Draw the ship status and item counts as a text column on the left
    /// (`Gun2`, `PBomb1-10`, `Stealth`, `Decoys:1`) instead of icons.
    pub(crate) text_status: bool,
    /// Draw ship names at the ship's lower right, left-aligned, instead of
    /// centred above it.
    pub(crate) name_below_right: bool,
    /// Whether the player list was shown when the player last toggled it.
    pub(crate) player_list_visible: bool,
    /// Rows the player list shows at most.
    pub(crate) player_list_rows: usize,
    /// F2: the narrow names-and-points view instead of the full table.
    pub(crate) player_list_compact: bool,
}

impl Default for DisplayPreferences {
    fn default() -> Self {
        Self {
            text_status: false,
            name_below_right: false,
            player_list_visible: false,
            player_list_rows: DEFAULT_PLAYER_LIST_ROWS,
            player_list_compact: false,
        }
    }
}

impl DisplayPreferences {
    pub(crate) fn load() -> Self {
        Self::from_saved(display_preference)
    }

    fn from_saved(saved: impl Fn(DisplayPreference) -> Option<u16>) -> Self {
        let defaults = Self::default();
        let flag = |preference, default| saved(preference).map_or(default, |value| value != 0);
        Self {
            text_status: flag(DisplayPreference::TextStatus, defaults.text_status),
            name_below_right: flag(DisplayPreference::NameBelowRight, defaults.name_below_right),
            player_list_visible: flag(
                DisplayPreference::PlayerListVisible,
                defaults.player_list_visible,
            ),
            player_list_rows: saved(DisplayPreference::PlayerListRows)
                .map_or(defaults.player_list_rows, |rows| {
                    clamp_player_list_rows(usize::from(rows))
                }),
            player_list_compact: flag(
                DisplayPreference::PlayerListCompact,
                defaults.player_list_compact,
            ),
        }
    }

    pub(crate) fn toggle_text_status(&mut self) -> bool {
        self.text_status = !self.text_status;
        save_display_preference(DisplayPreference::TextStatus, u16::from(self.text_status));
        self.text_status
    }

    pub(crate) fn toggle_name_below_right(&mut self) -> bool {
        self.name_below_right = !self.name_below_right;
        save_display_preference(
            DisplayPreference::NameBelowRight,
            u16::from(self.name_below_right),
        );
        self.name_below_right
    }

    pub(crate) fn set_player_list_visible(&mut self, visible: bool) {
        self.player_list_visible = visible;
        save_display_preference(DisplayPreference::PlayerListVisible, u16::from(visible));
    }

    /// Switches between the full and the names-and-points view and returns
    /// whether the narrow view is now on.
    pub(crate) fn toggle_player_list_compact(&mut self) -> bool {
        self.player_list_compact = !self.player_list_compact;
        save_display_preference(
            DisplayPreference::PlayerListCompact,
            u16::from(self.player_list_compact),
        );
        self.player_list_compact
    }

    /// Grows (`step > 0`) or shrinks the player list and returns the new limit.
    pub(crate) fn resize_player_list(&mut self, step: i8) -> usize {
        let rows = if step < 0 {
            self.player_list_rows
                .saturating_sub(usize::from(step.unsigned_abs()))
        } else {
            self.player_list_rows
                .saturating_add(usize::from(step.unsigned_abs()))
        };
        self.player_list_rows = clamp_player_list_rows(rows);
        save_display_preference(
            DisplayPreference::PlayerListRows,
            self.player_list_rows as u16,
        );
        self.player_list_rows
    }
}

fn clamp_player_list_rows(rows: usize) -> usize {
    rows.clamp(MIN_PLAYER_LIST_ROWS, MAX_PLAYER_LIST_ROWS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsaved_preferences_keep_the_original_hud() {
        assert_eq!(
            DisplayPreferences::from_saved(|_| None),
            DisplayPreferences::default()
        );
        let defaults = DisplayPreferences::default();
        assert!(!defaults.text_status);
        assert!(!defaults.name_below_right);
        assert!(!defaults.player_list_visible);
        assert_eq!(defaults.player_list_rows, 20);
        assert!(
            !defaults.player_list_compact,
            "the full table stays the default"
        );
    }

    #[test]
    fn saved_values_load_and_row_counts_are_clamped() {
        let loaded = DisplayPreferences::from_saved(|preference| match preference {
            DisplayPreference::TextStatus => Some(1),
            DisplayPreference::NameBelowRight => Some(1),
            DisplayPreference::PlayerListVisible => Some(1),
            DisplayPreference::PlayerListRows => Some(500),
            DisplayPreference::PlayerListCompact => Some(1),
        });
        assert!(loaded.text_status && loaded.name_below_right && loaded.player_list_visible);
        assert!(loaded.player_list_compact);
        assert_eq!(loaded.player_list_rows, MAX_PLAYER_LIST_ROWS);
        let zero_rows = DisplayPreferences::from_saved(|preference| {
            (preference == DisplayPreference::PlayerListRows).then_some(0)
        });
        assert_eq!(zero_rows.player_list_rows, MIN_PLAYER_LIST_ROWS);
    }

    #[test]
    fn toggles_flip_and_resizing_stays_in_range() {
        let mut preferences = DisplayPreferences::default();
        assert!(preferences.toggle_text_status());
        assert!(!preferences.toggle_text_status());
        assert!(preferences.toggle_name_below_right());
        assert!(preferences.toggle_player_list_compact());
        assert!(!preferences.toggle_player_list_compact());
        assert_eq!(preferences.resize_player_list(-1), 19);
        assert_eq!(preferences.resize_player_list(1), 20);
        for _ in 0..200 {
            preferences.resize_player_list(-1);
        }
        assert_eq!(preferences.player_list_rows, MIN_PLAYER_LIST_ROWS);
        for _ in 0..200 {
            preferences.resize_player_list(1);
        }
        assert_eq!(preferences.player_list_rows, MAX_PLAYER_LIST_ROWS);
    }
}
