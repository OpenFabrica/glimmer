//! 当前应用：换应用时告诉 Engine，并按 `[apps]` 重算跟着应用走的开关（英文辅助、许不许发云端）。

use super::Host;

impl Host {
    /// 记下正在输入的应用（bundle identifier，拿不到给 `None`），连带重算按应用走的开关与菜单栏标识。
    pub fn set_application(&mut self, app: Option<String>) {
        self.engine.set_application(app);
        self.sync_english_assist_indicator();
        self.sync_cloud_block();
    }

    /// 按 `[apps] cloud_off` 定当前应用许不许发云端：告诉 Engine，菜单栏的云朵只在真会发的应用里带。
    /// 换应用、换配置（名单或云联想开关变了）时调；标题要等调用方的 `indicator.update()` 才重画。
    pub fn sync_cloud_block(&mut self) {
        let blocked = self
            .engine
            .application()
            .is_some_and(|app| self.apps.cloud_off(app));
        if blocked != self.engine.is_cloud_blocked() {
            tracing::debug!(blocked, "当前应用的云端开关");
            // 被挡的应用里候选窗口上挂着的整句补全属于上一处，一并收掉
            self.cancel_prediction();
        }
        self.engine.set_cloud_blocked(blocked);
        self.indicator
            .set_cloud(self.engine.prediction_enabled() && !blocked);
    }
}
