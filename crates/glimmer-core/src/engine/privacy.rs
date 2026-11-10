//! 私密输入：密码框、浏览器无痕窗口这类应用声明「别记」的地方。壳判定（macOS 的 Secure Input 直接不组句；
//! Windows 的 `KEYBOARD_DISABLED` compartment 同样不组句，`IS_PRIVATE` / 密码类输入范围则照常组句但走这里），
//! Core 这一侧：不学习、不记输入日志、不发云端（联想 / 翻译 / 释义兜底）；排序仍用已有的个人数据。
//!
//! 按应用关云端（`[apps] cloud_off`）是另一个更窄的开关，也在这里：只挡云端，别的照常。

use super::Engine;

impl Engine {
    /// 进入 / 离开私密输入。壳在焦点落到私密输入框（或离开它）时调；跨会话切换焦点时按各会话的状态重设。
    /// 此方法只设置写入开关，不清组句；已确认的隐私能力边界应先调用 [`Self::discard_input`]，
    /// 避免私密缓存被普通输入继续使用。恢复另一个独立会话时不需要丢弃该会话的输入。
    /// 值真的变了（进或出）时英文上文作废：密码框里敲的词不能当出来之后预测的上文，进去之前的词也不带进去。
    /// 值没变的重复调用（壳每次聚焦都报一次）什么都不做。
    pub fn set_private(&mut self, private: bool) {
        if self.private == private {
            return;
        }
        self.break_english_context();
        self.private = private;
        self.learner.set_private(private);
        self.logger.set_muted(private);
        if private {
            // 在飞的云结果不能再显示，前文也不能留
            self.prediction_sequence += 1;
            self.surrounding = None;
        }
    }

    pub fn is_private(&self) -> bool {
        self.private
    }

    /// 当前应用许不许发云端。壳按 `[apps] cloud_off` 名单判定，换应用、换配置时调。
    /// 与私密输入不同：只挡云端（联想、翻译选中文字、释义兜底），学习与输入日志照常。
    /// 值没变的重复调用什么都不做。
    pub fn set_cloud_blocked(&mut self, blocked: bool) {
        if self.cloud_blocked == blocked {
            return;
        }
        self.cloud_blocked = blocked;
        if blocked {
            // 在飞的云结果属于上一个应用，不能在这里显示
            self.prediction_sequence += 1;
        }
    }

    pub fn is_cloud_blocked(&self) -> bool {
        self.cloud_blocked
    }

    /// 这一刻能不能往云端发东西：不在私密输入里，当前应用也没被 `[apps] cloud_off` 挡住。
    pub(super) fn cloud_allowed(&self) -> bool {
        !self.private && !self.cloud_blocked
    }
}
