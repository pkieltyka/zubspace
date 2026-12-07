use super::*;

impl Game {
    /// Every green shows the same spinning box: the reference client loops all
    /// frames of `prizes.bm2` once a second whatever the prize turns out to be,
    /// so a pickup's kind is only revealed when it is collected.
    pub(in crate::game::render) fn draw_prizes(&self) {
        let source = self.assets.prizes.source_at(get_time() as f32);
        for prize in &self.prizes {
            draw_texture_ex(
                &self.assets.prizes.texture,
                prize.pos.x - 8.0,
                prize.pos.y - 8.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(self.assets.prizes.frame_size),
                    source: Some(source),
                    ..Default::default()
                },
            );
        }
    }
}
