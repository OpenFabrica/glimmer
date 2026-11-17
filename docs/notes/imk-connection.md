# macOS IMK 连接名不一致

## 现象与证据

2026-11-17，macOS 27.2.1（26B131）上访达选中微明后无法输入中文，系统输入源菜单缺少微明自己的条目。微明 PID 9593 从 11 月 14 日持续运行，未发生本次崩溃重启。

系统日志 14:28:57：`imklaunchagent` 报 `Refusing connection name for bundle: unrecognized 'InputMethodConnectionName' value`，随后报告来自访达 PID 1366 的 `Endpoint Invalid`。菜单代理同时有条目错位日志；该错位是否还存在其他系统原因，需单独看复测，不能只凭日志归为输入法菜单实现错误。

## 已确认的连接名不一致

本机 InputMethodKit 的 `+[IMKServer connectionNameFor:]`：

1. 读取 bundle identifier 与 Info.plist 的 `InputMethodConnectionName`。
2. 自定义名称只有与 `_allowedInputMethodConnectionNames` 中该 bundle 的值一致时才保留；白名单为系统 Apple 输入法。
3. 不接受的非空名称记录上述错误，随后回退到 `<bundle id>.Connection`；未声明时直接用默认名称。

独立 Objective-C 探针对已安装微明调用该查询，实测声明为 `app.glimmer.inputmethod_Connection`，解析结果却为 `app.glimmer.inputmethod.Connection`。服务端按声明的旧名称启动，系统查询返回的名称与之不一致。该差异已经证实，但单凭这个查询不能证明访达故障只有这一个原因。移除自定义声明后的测试 bundle 查询返回默认名称。

```mermaid
flowchart LR
    Finder[访达客户端] --> Lookup[IMK 查找默认连接名]
    Lookup --> Name[app.glimmer.inputmethod.Connection]
    Server[微明服务端] --> Name
    Name --> Session[创建输入会话与菜单回调]
```

## 修复与验证边界

- Info.plist 不再声明自定义名称；`BundleInfo` 缺省名称改为 `<bundle id>.Connection`，传给公开的 `initWithName:bundleIdentifier:`。产品不调用私有查询接口。
- `tests/info_plist.rs` 防止重新引入自定义声明；`tests/imk_connection.rs` 加载真实 bundle 元数据，用本机 IMK 客户端查询与同一 bundle 的服务端配置对照。旧系统无诊断接口时明确跳过该查询，保留结构检查。
- 需打包、替换已安装应用并重新启动输入法后才能验证访达实际输入；单元测试不等于已安装版本恢复。此前已建立连接的应用能继续输入，也不能证明新客户端可连接。
- 规则直接验证于 macOS 27.2.1；其他 macOS 版本仍需真机回归。Apple 公开的 IMKServer 初始化文档仅说明连接名用途，未记录本机观察到的白名单规则。

## 本机替换记录

2026-11-17 14:42 将修复版替换至 `/Library/Input Methods/Glimmer.app`，安装二进制 SHA-256 为 `f02eadf41f49cd5ef47a902e6ca9813efba34ad5afc9f9a87ade9c2335bb3b53`，签名校验通过，新进程 PID 21347 的启动日志确认使用 `.Connection`。原安装备份于 `~/Library/Application Support/Glimmer/backups/2026-11-17-144222-before-imk-connection-fix.noindex/Glimmer.app`。

替换后原 `imklaunchagent` 仍缓存旧声明，14:44:34 定向重启该代理与 `TextInputMenuAgent` 并重新注册输入源后，观察窗口内未再出现连接名拒绝日志；有一条其他客户端的 `Endpoint Invalid`，bundle ID 被系统隐藏，不能归为微明。访达界面自动化期间窗口被切换，随后菜单代理的 UI 查询超时，未完成实际中文输入与菜单条目的端到端验收。

## 访达重命名场景的最终验收

用户反馈替换后仍无法在文件重命名框切换中文。2026-11-17 14:50 定向重启持续运行了一周的访达，PID 从 1366 变为 24426，窗口恢复。临时测试目录为 `/tmp/glimmer-finder-diagnosis/rename-test/`，未修改用户文件。

自动发送 `nihao` 的测试仍得到英文，但不能据此认定真实键盘输入故障：用户随后在同一测试框内从系统菜单选微明、手动使用 Shift 与 `nihao`，确认出现“你好”；界面与文件路径也确认生成 `你好.txt`。用户同时确认微明菜单的“偏好设置”“打开日志目录”等选项恢复。

因此本机已完成中文重命名与菜单的实际验收。恢复发生于连接名修复、系统代理刷新、访达重启与重新选择输入源之后；各步骤贡献未通过独立对照隔离，不能把访达残留状态断言为唯一根因。自动按键结果与真实键盘不同，后续此场景必须以实际键盘和可见结果验收。
