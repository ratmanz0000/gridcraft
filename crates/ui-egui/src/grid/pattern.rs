//! The picker, grid and print preview share a small repeating alpha mask per pattern.
use egui::{Color32, Painter, Rect, TextureHandle};
use gridcraft_engine::model::{Fill, PatternType, Theme};

fn marked(pattern: PatternType, x: usize, y: usize) -> bool {
    use PatternType::*;
    let rank = (((x ^ y) & 1) << 3) | ((y & 1) << 2) | ((x ^ y) & 2) | ((y & 2) >> 1);
    let down = (x + 8 - y) % 8;
    let up = (x + y) % 8;
    match pattern {
        None | Solid => false,
        Gray50 => rank < 8,
        Gray75 => rank < 12,
        Gray25 => rank < 4,
        Gray125 => rank < 2,
        Gray0625 => rank == 0,
        DarkHorizontal => y % 4 < 2,
        DarkVertical => x % 4 < 2,
        LightHorizontal => y % 4 == 0,
        LightVertical => x % 4 == 0,
        DarkGrid => x % 4 == 0 || y % 4 == 0,
        LightGrid => x == 0 || y == 0,
        DarkDown => down % 4 < 2,
        DarkUp => up % 4 < 2,
        LightDown => down == 0,
        LightUp => up == 0,
        DarkTrellis => down < 2 || up < 2,
        LightTrellis => down == 0 || up == 0,
    }
}

pub(crate) fn paint(p: &Painter, rect: Rect, fill: &Fill, theme: &Theme) {
    if matches!(fill.pattern, PatternType::None | PatternType::Solid) || !rect.intersects(p.clip_rect()) {
        return;
    }
    let ctx = p.ctx();
    let key = egui::Id::unique(("grid-fill-mask", fill.pattern));
    let texture = ctx.data_mut(|d| d.get_temp::<TextureHandle>(key)).unwrap_or_else(|| {
        let pixels = (0..64).map(|i| if marked(fill.pattern, i % 8, i / 8) { Color32::WHITE } else { Color32::TRANSPARENT }).collect();
        let texture = ctx.load_texture("grid-fill-mask", egui::ColorImage::new([8, 8], pixels), egui::TextureOptions::NEAREST_REPEAT);
        ctx.data_mut(|d| d.insert_temp(key, texture.clone()));
        texture
    });
    let fg = fill.fg.resolve(theme).map(crate::theme::color32).unwrap_or(Color32::BLACK);
    let bg = fill.bg.resolve(theme).map(crate::theme::color32).unwrap_or(Color32::WHITE);
    p.rect_filled(rect, 0., bg);
    p.image(texture.id(), rect, Rect::from_min_size(egui::Pos2::ZERO, rect.size() / 8.), fg);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gray_masks_match_their_coverage() {
        use PatternType::*;
        for (pattern, count) in [(Gray0625, 4), (Gray125, 8), (Gray25, 16), (Gray50, 32), (Gray75, 48)] {
            assert_eq!((0..64).filter(|i| marked(pattern, i % 8, i / 8)).count(), count);
        }
    }
}
