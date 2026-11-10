//! 页内布局器：自上而下摆控件，并把每一组控件装进一张圆角卡片（系统设置那种分组样式）。
//! 卡片里一「项」是一行设置连同它的说明与子选项，项与项之间自动画一条细分隔线；卡片上方可以带一行小标题。

use objc2::Message;
use objc2::rc::Retained;
use objc2_app_kit::{NSBox, NSBoxType, NSColor, NSTitlePosition, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// 行高。
pub const ROW_HEIGHT: f64 = 24.0;

/// 行距。
pub const ROW_GAP: f64 = 8.0;

/// 卡片离页面左右边缘的距离。
pub const CARD_MARGIN: f64 = 20.0;

/// 卡片内左右留白。
const CARD_PAD_X: f64 = 16.0;

/// 卡片内上下留白。
const CARD_PAD_Y: f64 = 12.0;

/// 卡片之间的距离。
const CARD_GAP: f64 = 14.0;

/// 卡片圆角。
const CARD_RADIUS: f64 = 10.0;

/// 项与项之间的分隔线上下各留多少。
const ITEM_PAD: f64 = 10.0;

/// 卡片上方小标题的字高、它与卡片的距离、带标题的卡片比普通卡片多离上一张多远。
const HEADING_HEIGHT: f64 = 16.0;
const HEADING_GAP: f64 = 6.0;
const HEADING_EXTRA: f64 = 8.0;

/// 页内左右留白：控件从卡片内侧起摆。
pub const PAGE_PADDING: f64 = CARD_MARGIN + CARD_PAD_X;

/// 表格式内容（统计页）第一列的宽度。
pub const LABEL_WIDTH: f64 = 110.0;

/// 每页的内容宽度。
pub const PAGE_WIDTH: f64 = 560.0;

/// 在一页里自上而下摆控件的简易布局：AppKit 坐标原点在左下，先按「离顶部多远」记下来，
/// 最后知道页高了再一次性换算成 frame。
///
/// 控件按「组」归到卡片里：[`Layout::end_group`] 结束当前组并空出组间距，`finish` 时每组后面垫一张卡片。
/// `plain` 建的布局器不画卡片（自定义短语的编辑表单用）。
pub struct Layout {
    /// 这一页的宽度。
    width: f64,

    /// 已摆的控件及其（x, 顶部距离, 宽, 高, 是否撑到页底）。
    placed: Vec<(Retained<NSView>, f64, f64, f64, f64)>,

    /// 当前行的顶部距离。
    top: f64,

    /// 要不要画卡片。
    cards: bool,

    /// 当前组第一行的顶部距离。
    group_start: f64,

    /// 当前组里最靠下的控件底部；没摆控件时等于 `group_start`。
    group_bottom: f64,

    /// 已经结束的组：卡片的（顶部距离, 底部距离）。
    groups: Vec<(f64, f64)>,

    /// 项与项之间分隔线的顶部距离。
    separators: Vec<f64>,

    /// 接下来的说明小字相对左留白缩进多少：跟在勾选框后面的要对齐勾选框的文字，不对齐方框。
    note_indent: f64,
}

impl Layout {
    /// 带卡片的布局器；`top_margin` 是第一张卡片离页顶的距离。
    pub fn new(width: f64, top_margin: f64) -> Self {
        let start = top_margin + CARD_PAD_Y;
        Self {
            width,
            placed: Vec::new(),
            top: start,
            cards: true,
            group_start: start,
            group_bottom: start,
            groups: Vec::new(),
            separators: Vec::new(),
            note_indent: 0.0,
        }
    }

    /// 不画卡片的布局器：控件直接摆在 `top_margin` 以下。
    pub fn plain(width: f64, top_margin: f64) -> Self {
        Self {
            cards: false,
            ..Self::new(width, top_margin - CARD_PAD_Y)
        }
    }

    /// 右对齐的控件宽 `width` 时的 x（贴着右留白）。
    pub fn right_x(&self, width: f64) -> f64 {
        self.width - PAGE_PADDING - width
    }

    /// 开始新的一项：卡片里前面已经有东西就先画一条分隔线。不画卡片的布局器里什么都不做。
    pub fn begin_item(&mut self) {
        self.note_indent = 0.0;
        if !self.cards || self.group_bottom <= self.group_start {
            return;
        }
        // `top` 已经含上一行的行距，分隔线按上一行的底边算，上下留白才对称
        let line = self.top - ROW_GAP + ITEM_PAD;
        self.separators.push(line);
        self.top = line + 1.0 + ITEM_PAD;
    }

    /// 设置接下来说明小字的缩进（见 `note_indent`）。
    pub fn set_note_indent(&mut self, indent: f64) {
        self.note_indent = indent;
    }

    /// 当前说明小字的缩进。
    pub fn note_indent(&self) -> f64 {
        self.note_indent
    }

    /// 把当前行往上提一点：说明小字要贴着它说明的那一行，不能隔一整个行距。
    pub fn pull_up(&mut self, distance: f64) {
        if self.top - distance >= self.group_bottom {
            self.top -= distance;
        }
    }

    /// 回到刚换过行的那一行（高 `height`）：要在同一行再补一个控件时用，补完照原样再 `next_row` 一次。
    pub fn pull_back_row(&mut self, height: f64) {
        self.top -= height + ROW_GAP;
    }

    /// 结束当前组，并在下一张卡片上方放一行小标题（`label` 的字体颜色由调用方定）。
    pub fn heading(&mut self, label: &NSView) {
        self.end_group();
        let mut top = self.top - CARD_PAD_Y;
        if !self.groups.is_empty() {
            top += HEADING_EXTRA;
        }
        self.placed.push((
            label.retain(),
            CARD_MARGIN + 4.0,
            top,
            self.width - 2.0 * CARD_MARGIN - 8.0,
            HEADING_HEIGHT,
        ));
        self.top = top + HEADING_HEIGHT + HEADING_GAP + CARD_PAD_Y;
        self.group_start = self.top;
        self.group_bottom = self.top;
    }

    /// 从左留白到右留白的整行宽度。
    pub fn inner_width(&self) -> f64 {
        self.width - 2.0 * PAGE_PADDING
    }

    /// 在当前行放一个控件。
    pub fn place(&mut self, view: &NSView, x: f64, width: f64, height: f64) {
        self.group_bottom = self.group_bottom.max(self.top + height);
        self.placed
            .push((view.retain(), x, self.top, width, height));
    }

    /// 在当前行放一个控件，比行顶再低 `offset`（一行里比行高矮的文字用它对到垂直居中）。
    pub fn place_lowered(&mut self, view: &NSView, x: f64, offset: f64, width: f64, height: f64) {
        self.group_bottom = self.group_bottom.max(self.top + offset + height);
        self.placed
            .push((view.retain(), x, self.top + offset, width, height));
    }

    /// 放一个想撑满剩余高度的控件。卡片布局下窗口高度随页伸缩、页底没有余量，所以等同 [`Self::place`]，
    /// 高度就是 `min_height`；留这个名字是为了与上游的词库页对齐。
    pub fn place_fill(&mut self, view: &NSView, x: f64, width: f64, min_height: f64) {
        self.place(view, x, width, min_height);
    }

    /// 换到下一行。
    pub fn next_row(&mut self, height: f64) {
        self.top += height + ROW_GAP;
    }

    /// 结束当前组：这一组的控件装进一张卡片，下一组从卡片下方隔 [`CARD_GAP`] 开始。空组不出卡片。
    pub fn end_group(&mut self) {
        if self.group_bottom <= self.group_start {
            return;
        }
        let card_bottom = self.group_bottom + CARD_PAD_Y;
        self.groups
            .push((self.group_start - CARD_PAD_Y, card_bottom));
        self.top = card_bottom + CARD_GAP + CARD_PAD_Y;
        self.group_start = self.top;
        self.group_bottom = self.top;
        self.note_indent = 0.0;
    }

    /// 到目前为止用掉的高度（含顶部留白与最后一张卡片的底边；不画卡片时就是当前行的顶部）。
    pub fn height(&self) -> f64 {
        if !self.cards {
            self.top
        } else if self.group_bottom > self.group_start {
            self.group_bottom + CARD_PAD_Y
        } else if let Some((_, bottom)) = self.groups.last() {
            *bottom
        } else {
            self.top
        }
    }

    /// 把所有控件加进容器并按容器高度设好 frame（顶部对齐）；卡片先加，垫在控件下面。
    pub fn finish(mut self, container: &NSView, total_height: f64) {
        self.end_group();
        if self.cards {
            for (top, bottom) in &self.groups {
                let card = card(container);
                card.setFrame(NSRect::new(
                    NSPoint::new(CARD_MARGIN, total_height - bottom),
                    NSSize::new(self.width - 2.0 * CARD_MARGIN, bottom - top),
                ));
                container.addSubview(&card);
            }
            for top in &self.separators {
                let line = separator(container);
                line.setFrame(NSRect::new(
                    NSPoint::new(PAGE_PADDING, total_height - top - 1.0),
                    NSSize::new(self.width - PAGE_PADDING - CARD_MARGIN - 1.0, 1.0),
                ));
                container.addSubview(&line);
            }
        }
        for (view, x, top, width, height) in self.placed {
            let y = total_height - top - height;
            view.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)));
            container.addSubview(&view);
        }
    }
}

/// 项之间的分隔线：一像素高的无边框色块，从左留白一直画到卡片右边。
fn separator(container: &NSView) -> Retained<NSBox> {
    let mtm = objc2::MainThreadMarker::from(container);
    let line = NSBox::initWithFrame(mtm.alloc(), NSRect::ZERO);
    line.setBoxType(NSBoxType::Custom);
    line.setTitlePosition(NSTitlePosition::NoTitle);
    line.setBorderWidth(0.0);
    line.setFillColor(&NSColor::separatorColor());
    line
}

/// 一张卡片：圆角、比窗口底色略深一点的填充、细分隔线描边，深浅色跟系统。
fn card(container: &NSView) -> Retained<NSBox> {
    let mtm = objc2::MainThreadMarker::from(container);
    let card = NSBox::initWithFrame(mtm.alloc(), NSRect::ZERO);
    card.setBoxType(NSBoxType::Custom);
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setContentViewMargins(NSSize::ZERO);
    card.setCornerRadius(CARD_RADIUS);
    card.setBorderWidth(1.0);
    card.setBorderColor(&NSColor::separatorColor());
    // 文字色压到很淡当填充：浅色下是一层浅灰、深色下是一层浅白，都比窗口底色突出一点
    card.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(0.035));
    card
}
