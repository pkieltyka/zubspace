use crate::{NetworkPlayer, NetworkWorld, STATUS_CLOAK, STATUS_STEALTH};
use macroquad::prelude::Vec2;

/// A spectator may follow any other player in a ship. In a zone that sets
/// `[Spectator] HideConcealed` (`hide_concealed`), not one who is cloaked or
/// stealthed, whatever their team.
pub(crate) fn spectate_target_eligible(
    world: &NetworkWorld,
    player: &NetworkPlayer,
    hide_concealed: bool,
) -> bool {
    Some(player.player_id) != world.viewer_player_id()
        && player.ship < crate::SPECTATOR_SHIP
        && (!hide_concealed || player.togglables & (STATUS_CLOAK | STATUS_STEALTH) == 0)
}

/// The players a spectator may follow, in id order.
pub(crate) fn eligible_spectate_targets(world: &NetworkWorld, hide_concealed: bool) -> Vec<u16> {
    let mut ids: Vec<_> = world
        .players
        .values()
        .filter(|player| spectate_target_eligible(world, player, hide_concealed))
        .map(|player| player.player_id)
        .collect();
    ids.sort_unstable();
    ids
}

/// A random player to follow other than `exclude`; `roll(n)` returns an index
/// below `n`. `None` when nobody else is eligible.
pub(crate) fn random_spectate_target(
    world: &NetworkWorld,
    exclude: Option<u16>,
    hide_concealed: bool,
    roll: impl FnOnce(usize) -> usize,
) -> Option<u16> {
    let ids: Vec<_> = eligible_spectate_targets(world, hide_concealed)
        .into_iter()
        .filter(|id| Some(*id) != exclude)
        .collect();
    if ids.is_empty() {
        return None;
    }
    ids.get(roll(ids.len()).min(ids.len() - 1)).copied()
}

/// The nearest player a spectator may follow and can see: with
/// `hide_concealed` off, cloaked players count only when the viewer could see
/// them (same frequency or X-Radar).
pub(crate) fn nearest_spectate_target(
    world: &NetworkWorld,
    pos: Vec2,
    hide_concealed: bool,
    viewer_frequency: u16,
    viewer_xradar: bool,
) -> Option<u16> {
    world
        .visible_players()
        .filter(|player| spectate_target_eligible(world, player, hide_concealed))
        .filter(|player| {
            crate::visibility::network_player_world_visible(
                player.togglables,
                player.frequency,
                viewer_frequency,
                viewer_xradar,
            )
        })
        .filter_map(|player| {
            let player_pos = player.display_position()?;
            Some((player.player_id, player_pos.distance_squared(pos)))
        })
        .min_by(|(left_id, left_distance), (right_id, right_distance)| {
            left_distance
                .total_cmp(right_distance)
                .then_with(|| left_id.cmp(right_id))
        })
        .map(|(player_id, _)| player_id)
}

/// Cycle the whole roster, including actors currently outside the camera AOI.
/// A scoped follow request makes the server publish the selected actor's area.
pub(crate) fn next_spectate_target(
    world: &NetworkWorld,
    current: Option<u16>,
    pos: Vec2,
    backwards: bool,
    hide_concealed: bool,
    viewer_frequency: u16,
    viewer_xradar: bool,
) -> Option<u16> {
    let ids = eligible_spectate_targets(world, hide_concealed);
    let Some(index) = current.and_then(|current| ids.iter().position(|id| *id == current)) else {
        return nearest_spectate_target(
            world,
            pos,
            hide_concealed,
            viewer_frequency,
            viewer_xradar,
        )
        .or_else(|| ids.first().copied());
    };
    let next = if backwards {
        (index + ids.len() - 1) % ids.len()
    } else {
        (index + 1) % ids.len()
    };
    ids.get(next).copied()
}
