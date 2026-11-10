//! 内容列底部的状态提示：一条浮在页上面的圆角小条，有话说才出现（配置错误、测试连接的结果这类）。
//! 平时不占地方，页可以一直铺到窗口底。

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSFont, NSLineBreakMode, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// 小条的高度、离窗口底的距离、文字的左右留白。
const HEIGHT: f64 = 28.0;
const BOTTOM: f64 = 12.0;
const PAD_X: f64 = 12.0;

/// 文字的行高。
const TEXT_HEIGHT: f64 = 16.0;

/// 状态提示：底板与里面的一行字。
pub struct StatusPill {
    /// 圆角底板；没话说时整个隐藏。
    plate: Retained<NSBox>,

    /// 提示文字，放不下时截断，完整内容在悬停提示里。
    label: Retained<NSTextField>,
}

impl StatusPill {
    /// 加到 `content` 里（要在各页之后加，才浮在上面）；`x` / `width` 是内容列里卡片的左边与宽度。
    pub fn new(mtm: MainThreadMarker, content: &NSView, x: f64, width: f64) -> Self {
        let plate = NSBox::initWithFrame(
            mtm.alloc(),
            NSRect::new(NSPoint::new(x, BOTTOM), NSSize::new(width, HEIGHT)),
        );
        plate.setBoxType(NSBoxType::Custom);
        plate.setTitlePosition(NSTitlePosition::NoTitle);
        plate.setContentViewMargins(NSSize::ZERO);
        plate.setCornerRadius(HEIGHT / 2.0);
        plate.setBorderWidth(1.0);
        plate.setBorderColor(&NSColor::separatorColor());
        // 不透明底色：下面是滚动的页，透了字会叠在一起
        plate.setFillColor(&NSColor::windowBackgroundColor());
        let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        label.setFrame(NSRect::new(
            NSPoint::new(PAD_X, (HEIGHT - TEXT_HEIGHT) / 2.0),
            NSSize::new(width - 2.0 * PAD_X, TEXT_HEIGHT),
        ));
        plate.addSubview(&label);
        plate.setHidden(true);
        content.addSubview(&plate);
        Self { plate, label }
    }

    /// 显示一句话；空串等同 [`Self::clear`]。
    pub fn show(&self, text: &str, color: &NSColor) {
        if text.is_empty() {
            self.clear();
            return;
        }
        let text = NSString::from_str(text);
        self.label.setTextColor(Some(color));
        self.label.setStringValue(&text);
        self.label.setToolTip(Some(&text));
        self.plate.setHidden(false);
    }

    /// 收起。
    pub fn clear(&self) {
        self.label.setStringValue(&NSString::from_str(""));
        self.plate.setHidden(true);
    }
}
