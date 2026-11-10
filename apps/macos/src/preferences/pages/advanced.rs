//! 「高级」页：打开配置文件、详细日志、学习开关与从文件学习、输入日志。

use glimmer_platform::{Config, LogLevel};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSButton;

use crate::preferences::controls::{
    button, checkbox, note_full, row_button, row_checkbox, set_checked,
};
use crate::preferences::layout::Layout;
use crate::preferences::setting::Setting;
use crate::preferences::target::PreferencesTarget;

pub struct AdvancedPage {
    /// 详细日志（debug 级）。
    verbose: Retained<NSButton>,

    /// 学习输入习惯。
    learning: Retained<NSButton>,

    /// 记录输入日志。
    input_log: Retained<NSButton>,
}

impl AdvancedPage {
    pub fn build(layout: &mut Layout, mtm: MainThreadMarker, target: &PreferencesTarget) -> Self {
        let open = button(
            mtm,
            "在编辑器中打开配置文件",
            Setting::OpenConfigFile,
            target,
        );
        row_button(layout, mtm, "全部设置", &open);
        note_full(
            layout,
            mtm,
            "这里的每一项设置都对应配置文件里的一行，手改文件保存后立即生效；文件里有更多注释与少数不常用的选项。",
        );
        layout.end_group();
        let verbose = checkbox(mtm, "详细日志", Setting::VerboseLog, target);
        row_checkbox(layout, &verbose);
        note_full(
            layout,
            mtm,
            "会把敲的拼音与上屏的文字记进日志，只在配合作者排查问题时打开，查完关掉。",
        );
        let export = button(mtm, "打包日志到桌面", Setting::ExportLogs, target);
        row_button(layout, mtm, "运行日志", &export);
        layout.end_group();
        let learning = checkbox(mtm, "学习输入习惯", Setting::Learning, target);
        row_checkbox(layout, &learning);
        note_full(
            layout,
            mtm,
            "按你的选择调整候选顺序、记新词与敲错纠正。关掉后不再学，已学的仍参与排序；学习数据在数据目录里，删掉即清空。",
        );
        let learn = button(mtm, "选择文件…", Setting::LearnText, target);
        row_button(layout, mtm, "从文件学习", &learn);
        note_full(
            layout,
            mtm,
            "选你自己写过的笔记、文档（.md / .txt，可多选，也可选文件夹），输入法照着里面的用词习惯调整整句。只在这台电脑上读，不上传，也不会把文件内容存下来。",
        );
        layout.end_group();
        let input_log = checkbox(mtm, "记录输入日志", Setting::InputLog, target);
        row_checkbox(layout, &input_log);
        note_full(
            layout,
            mtm,
            "每次上屏记一行：敲的键、看到的候选、选了哪个。只写在这台电脑的数据目录里，不上传；用来离线评测排序、训练个人模型。",
        );
        let clear = button(mtm, "清空输入日志", Setting::ClearInputLog, target);
        row_button(layout, mtm, "已有记录", &clear);
        Self {
            verbose,
            learning,
            input_log,
        }
    }

    pub fn sync(&self, config: &Config) {
        set_checked(&self.verbose, config.general.log_level == LogLevel::Debug);
        set_checked(&self.learning, config.general.learning);
        set_checked(&self.input_log, config.general.input_log);
    }
}
