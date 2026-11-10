//! 语音浮层：黑色半透明圆角底、实际音量柱、状态与操作提示；不绘制转写正文。

use super::{Rendered, Renderer};
use crate::canvas::Canvas;
use crate::text::TextStyle;
use crate::{Color, FontSpec, RenderError};

impl Renderer {
    /// 渲染语音状态浮层。level 为归一化音量（0–1），scale 为像素倍率（0.5–4）。
    /// 不合法倍率返回 InvalidSize；非有限音量按静音处理。输出保留 alpha，壳不能再填不透明底色。
    pub fn render_voice_hud(
        &mut self,
        title: &str,
        hint: &str,
        level: f32,
        scale: f32,
    ) -> Result<Rendered, RenderError> {
        if !scale.is_finite() || !(0.5..=4.0).contains(&scale) {
            return Err(RenderError::InvalidSize {
                width: 0,
                height: 0,
            });
        }
        let title_style = TextStyle::new(
            FontSpec::new(15.0, 21.0).scaled(scale),
            15.0,
            Color::rgb(250, 250, 250),
            1.0,
        );
        let hint_style = TextStyle::new(
            FontSpec::new(11.0, 17.0).scaled(scale),
            11.0,
            Color::rgb(180, 180, 186),
            1.0,
        );
        let text_width = self
            .measure(title, &title_style)
            .width
            .max(self.measure(hint, &hint_style).width);
        let width = (text_width + 90.0 * scale).max(280.0 * scale).ceil() as u32;
        let height = (72.0 * scale).ceil() as u32;
        let mut canvas = Canvas::new(width, height)?;
        let (w, h) = (width as f32, height as f32);
        canvas.fill_round_rect(0.0, 0.0, w, h, 18.0 * scale, Color::gray(90, 110));
        canvas.fill_round_rect(
            scale,
            scale,
            w - 2.0 * scale,
            h - 2.0 * scale,
            17.0 * scale,
            Color::gray(15, 220),
        );
        let level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        for (i, weight) in [0.45, 0.75, 1.0, 0.75, 0.45].iter().enumerate() {
            let bar_height = (4.0 + 26.0 * level * weight) * scale;
            canvas.fill_round_rect(
                (23.0 + i as f32 * 5.0) * scale,
                (h - bar_height) / 2.0,
                3.0 * scale,
                bar_height,
                1.5 * scale,
                Color::rgb(242, 242, 245),
            );
        }
        self.draw_text(&mut canvas, title, &title_style, 66.0 * scale, 14.0 * scale);
        self.draw_text(&mut canvas, hint, &hint_style, 66.0 * scale, 39.0 * scale);
        Ok(Rendered {
            pixmap: canvas.into_pixmap(),
            content_x: 0,
            content_y: 0,
            content_width: width,
            content_height: height,
            scale,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FontLibrary;

    #[test]
    fn hud_preserves_transparency_and_actual_level_changes_meter() {
        let mut renderer = Renderer::new(FontLibrary::system("zh-CN").unwrap());
        let silent = renderer
            .render_voice_hud("正在聆听", "松开 Fn 结束 · Esc 取消", 0.0, 2.0)
            .unwrap();
        let loud = renderer
            .render_voice_hud("正在聆听", "松开 Fn 结束 · Esc 取消", 1.0, 2.0)
            .unwrap();
        assert_eq!(silent.pixmap.pixel(0, 0).unwrap().alpha(), 0);
        let bg = silent.pixmap.pixel(silent.pixmap.width() - 30, 72).unwrap();
        assert!(bg.alpha() > 200 && bg.alpha() < 255);
        assert_eq!(silent.content_size_points(), loud.content_size_points());
        assert_ne!(silent.pixmap.pixel(69, 52), loud.pixmap.pixel(69, 52));
        assert!(renderer.render_voice_hud("", "", 0.0, f32::NAN).is_err());
    }
}
