use super::*;

mod full_map;
mod small;

/// The ball is a red dot on the radar and the full map, loose or carried, as
/// in the original client, drawn over the ships so a carrier's own dot never
/// hides it.
const POWERBALL_RADAR_COLOR: Color = Color::new(1.0, 0.16, 0.16, 1.0);

impl Game {
    /// Where the radar and full map show a ball: on its carrier, the local
    /// ship's own position when that is this player.
    fn powerball_map_position(&self, ball: &crate::network::NetworkPowerball) -> Vec2 {
        if ball.carried
            && ball.owner_id.is_some()
            && ball.owner_id == self.client_authority.view().scope.player_id
        {
            return self.ship.pos;
        }
        ball.display_position(&self.network_world, &self.tuning)
    }
}
