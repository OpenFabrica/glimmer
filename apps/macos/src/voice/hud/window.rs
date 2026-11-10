//! 非激活、鼠标穿透的黑色语音浮层；固定在当前输入屏幕底部，不跟随草稿光标移动。

use glimmer_render::{FontLibrary, RenderError, Renderer};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSEvent, NSImageView, NSPanel, NSScreen,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::display::to_image;

pub struct VoiceHud {
    panel: Retained<NSPanel>,

    view: Retained<NSImageView>,

    renderer: Renderer,

    screen: NSRect,

    mtm: MainThreadMarker,
}

impl VoiceHud {
    pub fn new(mtm: MainThreadMarker) -> Result<Self, RenderError> {
        let view = NSImageView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        let panel = build_panel(mtm, &view);
        Ok(Self {
            panel,
            view,
            renderer: Renderer::new(FontLibrary::system("zh-CN")?),
            screen: NSRect::ZERO,
            mtm,
        })
    }

    /// title、hint 不含转写正文；level 仅用于显示。首次确定屏幕，后续不因行内文字更新而跳动。
    pub fn show(
        &mut self,
        title: &str,
        hint: &str,
        level: f32,
        anchor: NSRect,
    ) -> Result<(), RenderError> {
        if self.screen.size.width == 0.0 {
            self.screen = screen_for(self.mtm, anchor);
        }
        let scale = self.panel.backingScaleFactor() as f32;
        let rendered = self.renderer.render_voice_hud(title, hint, level, scale)?;
        let (width, height) = rendered.content_size_points();
        let size = NSSize::new(f64::from(width), f64::from(height));
        let image = to_image(&rendered.pixmap, size).ok_or(RenderError::InvalidSize {
            width: rendered.pixmap.width(),
            height: rendered.pixmap.height(),
        })?;
        self.view.setImage(Some(&image));
        self.view
            .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "微明语音输入，{title}，{hint}"
            ))));
        let x = self.screen.origin.x + (self.screen.size.width - size.width).max(0.0) / 2.0;
        let y =
            self.screen.origin.y + 48.0_f64.min((self.screen.size.height - size.height).max(0.0));
        let frame = NSRect::new(NSPoint::new(x, y), size);
        self.panel.setFrame_display(frame, true);
        self.panel.orderFrontRegardless();
        if !self.panel.isOnActiveSpace() {
            self.panel.orderOut(None);
            self.panel = build_panel(self.mtm, &self.view);
            self.panel.setFrame_display(frame, true);
            self.panel.orderFrontRegardless();
        }
        Ok(())
    }
}

impl Drop for VoiceHud {
    fn drop(&mut self) {
        self.panel.orderOut(None);
    }
}

fn build_panel(mtm: MainThreadMarker, view: &NSImageView) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        mtm.alloc(),
        NSRect::ZERO,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setTitle(&NSString::from_str("微明语音输入"));
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    panel.setLevel(101);
    panel.setContentView(Some(view));
    panel
}

fn screen_for(mtm: MainThreadMarker, anchor: NSRect) -> NSRect {
    let point = if anchor.origin == NSPoint::ZERO && anchor.size.height == 0.0 {
        NSEvent::mouseLocation()
    } else {
        anchor.origin
    };
    NSScreen::screens(mtm)
        .iter()
        .find(|screen| {
            let frame = screen.frame();
            point.x >= frame.origin.x
                && point.x < frame.origin.x + frame.size.width
                && point.y >= frame.origin.y
                && point.y < frame.origin.y + frame.size.height
        })
        .map(|screen| screen.visibleFrame())
        .or_else(|| NSScreen::mainScreen(mtm).map(|screen| screen.visibleFrame()))
        .unwrap_or_else(|| NSRect::new(NSPoint::ZERO, NSSize::new(1024.0, 768.0)))
}
