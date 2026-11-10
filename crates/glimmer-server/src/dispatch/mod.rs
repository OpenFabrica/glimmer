//! 协议分派：把客户端（Windows 的 TSF DLL / Linux 的 IBus 引擎前端）发来的 [`ClientMessage`] 交给 Engine，
//! 产出回给客户端的 [`ServerMessage`]。下文说的「DLL」泛指客户端。
//! 消息分派在 [`message`]，会话在 [`session`]，组句展示状态在 [`composed`]，按键在 [`key`]，
//! 候选窗口输出在 [`candidates`]，状态条在 [`status`]，翻译选中文字在 [`translate`]，配置热加载在 [`reload`]，
//! 本地整句模型在 [`rescore`]，英文下一词预测的显示态在 [`next_word`]，英文辅助开关在 [`english_assist`]。

mod candidates;
mod composed;
mod config;
mod english_assist;
mod key;
mod message;
mod next_word;
mod reload;
mod rescore;
mod session;
mod status;
mod translate;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use glimmer_core::{CandidateList, Engine};
use glimmer_platform::LocalModelConfig;
use glimmer_platform::protocol::{ClientMessage, Frame, ScreenRect, ServerMessage, SessionId};
use glimmer_predict::RequestQuota;

pub use self::candidates::{CandidateSink, NoopSink, RenderSettings};
use self::composed::Composed;
pub use self::config::RouterConfig;
pub use self::next_word::{NEXT_WORD_LABEL, is_next_word_frame, next_word_label};
use self::reload::ConfigReload;
pub use self::reload::attach_cloud;
use self::rescore::{ModelLoader, RescoreState};
pub use self::rescore::{find_model, find_models};
use self::session::SessionInfo;
pub use self::status::{NoopStatusSink, StatusEvent, StatusSink, StatusView};
use self::translate::Translation;

/// 学习数据落盘间隔（与 macOS 壳一致）；Server 没有定时器，借消息节拍看时间。
const LEARNING_FLUSH_INTERVAL: Duration = Duration::from_secs(60);

/// 同一时刻只有一个应用有键盘焦点，所以一个 Engine 持当前组句；焦点切到别的会话时先清掉上一个的残留。
pub struct Router {
    /// 输入内核，进程内唯一。
    engine: Engine,

    /// 每页候选数 / 云端槽位 / 排布 / 外观 / 翻页键等。
    config: RouterConfig,

    /// 活跃会话及各自的宿主应用。
    sessions: HashMap<SessionId, SessionInfo>,

    /// 当前持有组句的会话。
    focused: Option<SessionId>,

    /// 当前组句的展示状态；没在组句时为 `None`。
    composed: Option<Composed>,

    /// 「翻译选中文字」进行态；与 `composed` 互斥。
    translation: Option<Translation>,

    /// 正在显示的英文下一词预测（组句为空时才有）；`None` 是没显示。只在按键之后取，轮询只看它过没过期。
    english_next: Option<CandidateList>,

    /// 已发出、等 DLL 回选区的请求号；对不上的 `Selection` 丢弃。
    pending_selection: Option<u64>,

    /// 「翻译选中文字」请求号计数器。
    selection_seq: u64,

    /// 整句补全（preedit 右侧、Tab 上屏）；缓冲变化时清空。
    sentence: Option<String>,

    /// 删候选后的屏幕提示，随下一帧下发、下一次按键清。
    notice: Option<String>,

    /// 当前高亮候选在布局里的下标（跨页）。
    highlight: usize,

    /// 这轮查询里动过高亮：动过就不再拿重排结果换掉候选；注音模式数字键动过之后才选词。
    navigated: bool,

    /// 上次把学习数据落盘的时间。
    last_flush: Instant,

    /// 配置热加载状态；`None` 表示不热加载。
    reload: Option<ConfigReload>,

    /// 云端请求额度（限流 + 本月计数）；热加载重建联想器时沿用这一份，计数不断。
    quota: RequestQuota,

    /// 候选窗口输出端；由平台壳（如 Windows Server 的自绘 UI 线程）注入。
    candidates: Box<dyn CandidateSink>,

    /// 悬浮状态条输出端；由平台壳注入。
    status: Box<dyn StatusSink>,

    /// 状态条要显示的中英模式；`None` 表示微明没在前台（还没有会话报过模式 / 切成了别的输入法），不显示。
    /// 应用退出不影响它：状态条是桌面常驻的，只跟「当前输入法是不是微明」走。
    status_mode: Option<bool>,

    /// 状态条上点出来、还没被 DLL 用 `SyncMode` 取走的目标模式。
    pending_mode: Option<bool>,

    /// 聚焦会话最近报来的光标矩形；云联想异步到达时按它原地重摆候选窗口。
    last_rect: Option<ScreenRect>,

    /// 上次真正显示的帧与位置：没变就不重画（组字期间的空转 Poll 很多）。
    last_shown: Option<(Frame, ScreenRect)>,

    /// 本地整句模型（`.qjm` 或三件套目录）；没有模型文件为 `None`。
    model_path: Option<PathBuf>,

    /// 首选模型加载不了时退回的那一份（用户目录的模型版本不认时用随包的）。
    model_fallback: Option<PathBuf>,

    /// 进行中的模型加载；加载完接到 Engine 上就清掉。
    model_loader: Option<ModelLoader>,

    /// 上次套用的 `[model]`，变了才重载 / 卸载。
    applied_model: LocalModelConfig,

    /// 重排的防抖 / 轮询进行态。
    rescore: RescoreState,

    /// 写输入日志会话条目用的壳版本号与平台名（`log_session`）；由平台壳设置。
    log_identity: (&'static str, &'static str),
}

impl Router {
    /// 用装配好的 Engine 与配置建 Router；输出端默认不画，由平台壳再注入。
    pub fn new(engine: Engine, config: RouterConfig) -> Self {
        Self {
            engine,
            config: RouterConfig {
                page_size: config.page_size.max(1),
                ..config
            },
            sessions: HashMap::new(),
            focused: None,
            composed: None,
            translation: None,
            english_next: None,
            pending_selection: None,
            selection_seq: 0,
            sentence: None,
            notice: None,
            highlight: 0,
            navigated: false,
            last_flush: Instant::now(),
            reload: None,
            quota: RequestQuota::in_memory(),
            candidates: Box::new(NoopSink),
            status: Box::new(NoopStatusSink),
            status_mode: None,
            pending_mode: None,
            last_rect: None,
            last_shown: None,
            model_path: None,
            model_fallback: None,
            model_loader: None,
            applied_model: LocalModelConfig::default(),
            rescore: RescoreState::default(),
            log_identity: ("", "unknown"),
        }
    }

    /// 设置输入日志会话条目里的壳版本号与平台名（如 `("0.1.0", "windows")`）；各壳版本独立，不能用本 crate 的版本。
    pub fn set_log_identity(&mut self, version: &'static str, platform: &'static str) {
        self.log_identity = (version, platform);
    }

    /// 注入候选窗口输出端。
    pub fn set_candidate_sink(&mut self, sink: Box<dyn CandidateSink>) {
        sink.configure(self.config.render_settings());
        self.candidates = sink;
    }

    /// 直接碰 Engine：测试里改模式键这类启动时才设的开关。
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// 注入悬浮状态条输出端。
    pub fn set_status_sink(&mut self, sink: Box<dyn StatusSink>) {
        self.status = sink;
    }

    /// 处理一条消息；`None` 表示不用回话。到点顺带把学习数据落盘。
    pub fn handle(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        let response = self.dispatch(message);
        if self.last_flush.elapsed() >= LEARNING_FLUSH_INTERVAL {
            self.flush_learning();
        }
        response
    }

    /// 立刻把学习数据落盘（退出前 / 定时）。
    pub fn flush_learning(&mut self) {
        self.engine.flush_learning();
        self.last_flush = Instant::now();
    }
}
