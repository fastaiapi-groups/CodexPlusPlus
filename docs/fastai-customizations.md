# FastAiApi 定制保护清单

初始盘点：2026-11-11，自有代码基线 `4ed1f862`。这是行为保护清单，不是「这些文件永远不能修改」的白名单。每次同步先检查新增自有提交并补齐，下面路径仅为当前入口；上游可重构路径，原有能力与数据兼容必须保留。

最近同步目标：`9598a2c5`（上游 v2.9.19 之后的 main）。冲突决策及验收状态见 [2026-12-25 同步记录](upstream-sync/2026-12-25-9598a2c5.md)；前两轮见 [2026-12-20 同步记录](upstream-sync/2026-12-20-eea63e03.md)、[2026-12-16 同步记录](upstream-sync/2026-12-16-695ce56d.md)。不能将目标记录视为真实接口已全部验收。

上游在 2026-12 改写过全部历史（提交邮箱替换），旧同步点 `38033bf9` 等价于新历史的 `51c62d82`。下次同步以 `695ce56d` 为基线即可；若再遇到历史改写，先找等价提交，再用临时 graft 合并，提交后删除 replace 引用。

与 [上游同步维护方案](upstream-sync.md) 配合使用。每轮在同步记录中填写各项状态：通过 / 有意替代且已验证 / 阻塞 / 未验证，并附命令或人工验收证据。不能默认勾选全部通过。

| 编号 | 要保留的用户行为 | 当前关键入口 | 验收重点 |
| --- | --- | --- | --- |
| F01 | FastAiApi 账号登录、恢复、退出，TuMeiAPI / FastAiAPI 双内置渠道，登录平台固定、路线可切换 | `apps/codex-plus-manager/src/fastaiapi/`；Tauri `src/fastaiapi_commands.rs`；core `fastaiapi_platform.rs`、`fastaiapi_session.rs`、`fastaiapi_credentials.rs`、`fastaiapi_secret_store.rs` | 平台凭据不串用；切路线保留正确状态；退出/重启不复活历史会话；系统凭据失败有明确提示 |
| F02 | 确认分组和模型时自动绑定 Key、文字/图片/视频分组与模型说明、人民币价格含阶梯定价 | 前端 `ModelPicker.tsx`、`ModelDialog.tsx`、`modelDirectory.ts`；管理器 `fastaiapi_commands.rs`；core `fastaiapi.rs`、`fastaiapi_subapi.rs`、`fastaiapi_pricing.rs` | 使用正确平台与 Key 分组；不覆盖未知现有配置；保留供应商切换保护、回滚及备份；不虚构价格 |
| F03 | 充值、订单恢复、支付标识、兑换码、订阅与客服入口 | 前端 `NewApiRecharge.tsx`、`SubApiRecharge.tsx`、`SubApiSubscriptions.tsx`、`paymentState.ts`、`ContactQr.tsx` | 金额输入可见、支付状态/恢复正确、平台接口隔离；离线回归不真实下单 |
| F04 | 平台反馈、二维码、私有管理入口及服务端隔离 | 前端 `Feedback.tsx`；`services/` 及已有反向代理配置 | 保留客服和反馈；私有管理接口不意外公开；不随桌面同步自动部署服务器 |
| F05 | Rust 媒体工具自动接入、图片/视频默认分组与模型按平台、路线和类型保存、显式型号覆盖、托管 H3/Grok/公共协议 | `integrations/fastaiapi/media-api/`；前端 `MediaModels.tsx`、`MediaTestDialog.tsx`；core `fastaiapi_media_env.rs` | 重启/切路线保存正确默认；原任务沿用回执；不重复提交；跨域下载不携带 Key；独立旧技能与已有回执继续可用 |
| F06 | 系统环境变量/凭据检查和修复、失败回滚、手册和按线路打开的图片 API 文档 | core `fastaiapi_media_env.rs`、`fastaiapi_secret_store.rs`；前端 `Manual.tsx`、`ApiGuide.tsx` | 超时/拒绝可恢复且不泄露凭据；不把旧平台 Key 当有效连接；真实平台支持边界如实展示 |
| F07 | 自有安装包、签名更新源（图灵主站 `tumeiai.com` 的 `/api/fastai/clients/updates` 与 `/api/fastai/clients/downloads/codexplus/`）、公钥、下载与升级后的账号/状态延续 | `assets/update/fastaiapi-release-public-key.txt`；`.github/workflows/fastaiapi-client-build.yml`；`scripts/package-fastaiapi-macos.mjs`；`scripts/installer/windows/`；core 更新模块 | 不切回官方更新源/公钥；不误发官方 release；版本一致；升级状态兼容；签名私钥不进入仓库 |
| F08 | 模型级窗口/压缩阈值、catalog 指针与旧 per-profile 单值兼容 | core `settings.rs`、`relay_config.rs`、`model_catalog.rs`；前端模型列表；`docs/model-window-overrides.md` | `model_list` 窗口后缀、手工窗口、导入及外部 catalog 兼容；旧配置无需迁移即可继续使用 |
| F09 | 拓展接口兼容、路由白名单、持久注册与扫描安全 | `assets/inject/renderer-inject/91-extension-api.js`、`01-registry.js` 及汇编产物 | 已发布类名/constants 不更名；写路由不开放；插入节点带 `data-codex-plus-ext`；重建 DOM 不丢注册 |
| F10 | 用户当前的其他本地适配与上游既有能力继续可用 | 每轮相对共同祖先的自有侧 diff；`App.tsx`、Tauri 注册入口、配置生成、工作流等共享接入点 | 包含供应商名称保留、注入重试/日志、Computer Use 接入等历史改动；核实来源和当前行为，不能仅以 FastAiApi 文件名过滤定制 |
| F11 | 多分组自动换 Key（默认开启）：各分组的专属 Key 同步进 Codex++ 网关池，Codex 换模型时按模型选分组 Key；New API 的 auto 分组优先；Codex 用官方账号或其他供应商时不自动接管 | Tauri `fastaiapi_gateway_commands.rs`；core `fastaiapi.rs` 的 `ensure_group_key` `exact`；前端 `Account.tsx` 开关 | 只调用上游网关的公开接口（`create_provider`/`update_provider`/`enable_binding`/`disable_binding`），来源标记 `fastaiapi:<平台>:<分组>`；上游改这些接口时需同步适配 |
| F12 | 登录后默认「纯 API + 解锁更多入口」（零配置开箱即用）：接入本平台网关或直连且用户未显式选过「Codex 登录身份」（`native_auth_selection == None`）时，自动调用 `set_codex_login_identity("local", None)`，安全备份旧 ChatGPT OAuth 并启用内存虚拟登录，避免启动 `ChatGPT.app` 弹登录页；用户后续显式改选账号或关闭解锁时尊重原选择 | Tauri `fastaiapi_gateway_commands.rs`（`ensure_default_login_identity`）、`fastaiapi_commands.rs`（`apply_text_model`）、`lib.rs` 启动钩子 | 复用上游 `set_codex_login_identity("local", None)`；不影响官方账号或其他第三方供应商；失败只记诊断日志不阻塞连接 |

## 已有验证入口

- 前端：`apps/codex-plus-manager/src/fastaiapi-*.test.ts`；在前端目录运行既有 `npm test`、`npm run check`。
- 核心：`cargo test -p codex-plus-core` 包含平台、凭据、媒体、定价等现有单测。上游已将集成测试移到 `tests/all/`；单跑配置回归用 `cargo test -p codex-plus-core --test all relay_config::`，模型目录、供应商归属与更新回归同属此入口。按变动检查数据层和 Tauri 既有测试，不能仅测前端。
- 媒体：`integrations/fastaiapi/media-api/scripts/test_media_api.py` 与 `test_managed_media.py`。先检查测试隔离方式再运行，不加载真实连接或进行付费生成。
- 安装升级：参考 `docs/plans/2026-10-24-client-upgrade-acceptance.md`、自有 Windows 构建工作流和现有平台验收脚本；不能在 macOS 上声称已完成 Windows 验收。
- 历史证据：`docs/verification/2026-11-07-app-media/report.md`、`docs/verification/2026-11-05-platforms/report.md`。历史成功不等于本次通过；报告尾部已有未完成的钥匙串授权与真实 App 联测，后续仍需据实核验。

## 每次清单更新规则

新增定制时登记入口、兼容要求、离线测试及需要用户参与的验收；共享文件里的薄接入也要记。上游替代实现时记录替代依据和数据迁移验证，不静默删除保护项。列表不完备时以自有历史和用户现有功能为准，先补盘点再合并。

## 本轮共享接入的维护点

- App 的 `routeVisible` 统一叠加定制过滤，`visibleActiveTool`/`shownTools` 保留 Codex 发行范围；新版侧栏 general 注册账号概览、教程、反馈、手册，路线选择在新版页头。
- 主窗口仍经过 `FastAiApiGate`，上游悬浮预览、托盘和启动错误边界保留；Tauri 的五个平台命令、技能安装、媒体环境 CLI 入口必须同时存在。
- 后台下载及安装都重新核验自有签名清单；缓存必须匹配签名摘要，不能只凭 `.complete` 文件或同尺寸复用。公钥、官网域名及防降级序号保持有效。
- 侧栏、关于页等应用内入口统一使用 `fastaiapi/logo.svg` 的青色品牌图标。macOS Dock 图标来自 `icons/icon-macos.png`，本地构建更新图标需显式传 `--refresh-icon`。Windows ICO 的最大尺寸目录项在首位；macOS 托盘使用 `icons/icon.png` 的亮色前景生成模板。
- 官方 release/Pages 工作流限定官方仓库；自有签名更新和安装包构建流程独立保留。

- New API/SubAPI 的 remembered-login 读取须在阻塞线程内运行并设置 6 秒超时；超时释放平台请求调用方，不能因钥匙串授权无响应让整个登录恢复无限等待。不得清空凭据或绕过系统授权。

- 概览统一通过「切换供应商」选择 TuMeiAPI、FastAiAPI 或官方登录配置。沿用 `switchRelayProfile` 事务保存和恢复配置，管理供应商中的 `NativeAuthControl` 负责原生登录账号选择。官方模式下概览禁用平台文字模型应用，媒体服务仍使用平台账号。


- 内置媒体工具实现集中在 `crates/codex-plus-core/src/fastaiapi_media/`，管理器通过独立 `fastaiapi_media_commands.rs` 注册，启动时通过 `--fastaiapi-media-mcp` 分发。继续复用现有凭据库及托管 MCP 上下文，注册只写命令、状态目录与超时，不写媒体 Key。新连接默认使用系统凭据，旧连接在概览自动接入后停止导出环境变量；既有用户变量与恢复项留待跨平台迁移验收后处理。
- Rust MCP 当前覆盖生图、编辑、视频提交、查询、下载和旧视频回执恢复。新任务使用用户所选的内置线路，已有视频继续使用回执绑定的平台、原路线和原 Key。进程中断或响应不明确时按同一 UUID 查询，禁止自动重发。旧独立 Python 技能与音频功能保留。

- 三种默认模型共用概览分组弹窗，登录成功或恢复后，按账号、平台和路线预加载分组、模型、价格，三个弹窗共享内存目录，只展示提供对应可选模型的分组。确认分组和模型时，后台校验并复用有效 Key，必要时创建专用 Key。验证成功后保存绑定。Rust 媒体工具按任务类型读取对应系统凭据，已提交的视频任务沿用原回执的凭据引用。

- 自有 macOS 分发包要求 Developer ID 签名及 Apple 公证。Windows 签名构建验证主程序和安装器的 Authenticode 与时间戳。签名入口和拦截排查见 [客户端签名](client-code-signing.md)。

## 2026-12-16 起的维护点（上游 2.9 拆分 App.tsx 之后）

- 路由与导航在 `routes.ts`：`navigationSections` 由上游分组经 `showAccountRoute` 过滤；`overview`、`apiGuide`、`feedback`、`manual` 是自有路由，侧栏 `daily` / `shared` 均经 `showAccountRoute` 过滤（`AppSidebar.tsx`），启动默认路由 `loadInitialRoute()` 在 `app-support.ts` 中返回 `"overview"`。发行版隐藏 home、relay、relayEnvironment、requestLog、multiLaunch、computerUse、recommendations、agentCollaboration，工具只留 codex。
- 「切换供应商」在 `fastaiapi/ProviderSwitch.tsx`，由账号概览页渲染（上游已删除 Codex 概览页）；`App.tsx` 中 `onCodexPage` 包含 `route === "overview"`，使账号概览页顶栏右侧同时保留「启动 / 重启 Codex」按钮。
- 更新：上游的 Beta 通道、GitHub 镜像、SHA256SUMS 只有兼容接口（`update.rs` 末尾），设置页用 `false ?` 隐藏；`use-updates.ts` 保留 `FastAiApi 官网更新检查` 提示；不能把它们接回真实下载。
- 启动向导默认不自动弹出；使用模式问卷上游已删除。
- asset 协议为媒体视频预览保留开启、范围为空，`tauri.conf.json` 的 CSP `media-src` 允许 `asset:` / `http://asset.localhost` / `https://asset.localhost`；上游测试 `dream-skin.test.ts` 已按此改写。
