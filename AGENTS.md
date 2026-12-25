# AGENTS.md

本文件记录 CodexPlusPlus 仓库中需要长期遵守的工作约定。路径、命令和架构描述应以当前源码、manifest 与脚本为准，功能或目录迁移后同步更新本文件。

## 项目结构

本仓库是用户维护的 [FastAiApi 定制版](https://github.com/fastaiapi-groups/CodexPlusPlus)，上游为 [BigPizzaV3/CodexPlusPlus](https://github.com/BigPizzaV3/CodexPlusPlus)。这是一个 Rust workspace 与 Tauri 桌面应用，核心能力包括 Codex 配置与启动管理、供应商和模型目录（含按模型粒度的上下文窗口与自动压缩阈值，对应 issue #1171 / #931）、网关、数据管理，以及 Codex / Claude Desktop 扩展。

- `crates/codex-plus-core/`：核心逻辑、配置、网关、启动与扩展运行时
- `crates/codex-plus-data/`：持久化与数据访问
- `apps/codex-plus-manager/`：Tauri 管理器，React + TypeScript 前端
- `apps/codex-plus-launcher/`：独立启动器
- `assets/inject/renderer-inject/`：注入 Codex 页面并由脚本组装的分片
- `assets/extensions/`、`assets/inject/`：内置扩展和页面运行时
- `docs/`：设计、调研、计划、测试记录与发布说明
- `scripts/`：构建、组装、验证、发布和本地开发脚本

不要仅凭本文件中的示例推断当前实现。先用 `rg` 查找符号，再阅读调用方和相邻测试。

## 常用代码入口

- 供应商模型与窗口数据：`crates/codex-plus-core/src/settings.rs` 中的 `RelayProfile`
- 供应商应用和配置生成：`crates/codex-plus-core/src/relay_config.rs`
- 模型目录解析和生成：`crates/codex-plus-core/src/model_catalog.rs`
- 管理器供应商编辑器：`apps/codex-plus-manager/src/RelayEditor.tsx`
- 管理器模型窗口序列化：`apps/codex-plus-manager/src/model-windows.ts`
- 管理器应用入口：`apps/codex-plus-manager/src/App.tsx`
- 拓展公开接口：`assets/inject/renderer-inject/91-extension-api.js`
- 注入样式和菜单：`assets/inject/renderer-inject/10-style.js`、`20-menu.js`

符号名和 UI 结构可能变化，修改前再次确认定义与调用位置。

## 通用约定

- 对话使用中文，代码可用英文，注释优先中文。
- 保持 Rust、React 和 TypeScript 现有风格，做满足需求的最小改动。
- 新行为优先显式 opt-in，并保留既有数据和调用方依赖的行为。
- 不擅自安装或升级依赖。任务确实需要时使用仓库现有包管理器，并检查 manifest 与锁文件一致。不要运行来源或用途不明的脚本。
- 不擅自改 `Cargo.toml`、`package.json`、锁文件或 `.gitignore`。确属任务所需时只改必要项，并一并验证依赖与锁文件一致。

## 安全与本机数据

- 不执行范围不明或不可恢复的批量、递归删除。清理本地构建时先预览 `node scripts/prune-local-builds.mjs`，确认清单后再加 `--apply`。不使用提权命令。
- 不输出、复制或提交密钥、`.env`、`auth.json` 及含凭据的 `config.toml`。日志、测试样例和截图先检查脱敏。
- 测试不得读写用户真实的 Codex、Claude 或应用状态目录。
- 获取家目录、配置目录、数据目录和桌面目录时复用 `codex-plus-core::user_dirs`，不要在业务代码中绕过它直接调用 `directories`。Windows 上 `directories` 可能使用系统已知文件夹而忽略测试环境变量。
- 不把访问真实服务、账户或用户数据作为普通测试的隐含前提。确需联机或本机应用的测试应沿用已有测试标记和夹具。

## 测试与验证

### Rust

- core 与 data 的普通集成测试集中在各自的 `tests/all/` 测试程序。新增文件要在同目录 `main.rs` 登记。
- core 中需要独占进程的测试可以单独留在 `crates/codex-plus-core/tests/`，例如会修改进程级端口环境或启动常驻 helper 的测试。
- 每个测试程序在 main 之前调用 `codex_plus_core::test_sandbox::enter()`。沿用现有 `#[ctor::ctor]` 写法。新增测试程序须覆盖到 `tests/all/test_sandbox.rs` 的契约检查。
- 合并在同一测试程序中的用例如需改进程级路径覆盖、诊断日志路径或环境变量，先拿 `common::global_state_lock()`。
- 单独跑 core 测试文件可用 `cargo test -p codex-plus-core --test all relay_config::`。data 对应示例为 `cargo test -p codex-plus-data --test all provider_sync::`。
- 断言配置结果时检查最终写出的 TOML 或 JSON。修改行为时同步调整对应测试。

### 管理器前端

管理器自己的 npm manifest 在 `apps/codex-plus-manager/`，仓库根目录没有 npm manifest。按改动范围选择验证命令：

- `npm test --prefix apps/codex-plus-manager`
- `npm run check --prefix apps/codex-plus-manager`
- `npm run vite:build --prefix apps/codex-plus-manager`

避免为了验证而引入新的依赖或改写锁文件。

## Renderer 注入与拓展 API

`window.codexPlus` 是供第三方脚本使用的公开接口，按长期兼容接口维护。

- 已发布的类名和 `codexPlus.constants` 不重命名，新增接口使用新名称。
- `codexPlusExtensionRoutes` 是路由白名单。新增路由要显式判断是否对拓展开放。设置写入、删除等有副作用的内部路由默认不开放。
- 注册表数据可持久保存，DOM 节点会被页面重建。消费方每次需要 DOM 时从注册中心重新查询，不缓存失效引用。
- 扩展插入的 DOM 节点需带 `data-codex-plus-ext`，避免扫描器反复扫描自己插入的节点。选择器按有归属和无归属的类别登记，不按脚本逐个登记。
- 修改 `assets/inject/renderer-inject/` 分片后运行 `node scripts/assemble-renderer-inject.mjs` 更新组装产物。可用 `node scripts/assemble-renderer-inject.mjs --check` 检查产物是否同步。

## Codex 内注入界面

注入 Codex 的拓展页、供应商页、任务面板等界面应尽量复用 Codex 原生视觉和交互。

- 动手前在隔离的 Codex 实例中检查同类原生组件，用 CDP 核对计算样式和 CSS 变量，再实现尺寸、圆角、间距、颜色、阴影和模糊。
- 避免用原生 `<select>` 等主题不一致的控件。菜单复用 `10-style.js` 中 `.codex-plus-menu-trigger`、`.codex-plus-menu-popover`、`.codex-plus-menu-item`，参考 `41-extension-sources.js` 的排序菜单。
- 颜色和阴影优先用 Codex CSS 变量并提供 fallback，例如 `--color-surface-elevated-secondary`、`--shadow-dropdown-overlay`、`--color-token-list-hover-background`、`--color-text-tertiary`。
- Codex 会在 document 捕获阶段处理部分按键。需要接管时在 `window` 捕获阶段处理，并验证输入框、菜单和快捷键行为。
- `installStyle` 根据样式全文哈希识别更新，修改 CSS 不需要手工递增版本号。
- 完成注入界面改动后，将实现截图与对应原生组件截图并排核对。

## Claude Desktop 完整功能模式

Claude Desktop 完整功能模式的共享核心来自 ClaudeMom 仓库 `crates/claude-local`，由 `crates/codex-plus-core/Cargo.toml` 以 git `rev` 固定版本。

- Codex++ 宿主逻辑位于 `crates/codex-plus-core/src/claude_local_backend.rs`，补丁版 Desktop 的宿主集成在 `claude_localization.rs` 及 `assets/claude-localization/`。
- 完整功能模式的本地服务、证书、真实 profile 切换和启动流程改到 ClaudeMom 仓库。先在上游测试并提交，再运行 `node scripts/bump-claude-local.mjs` 更新本仓库依赖和 `Cargo.lock`。
- `node scripts/bump-claude-local.mjs --check` 只检查依赖是否落后。`.github/workflows/check-claude-local.yml` 会定期检查。
- 本地联调如需临时使用 ClaudeMom 工作树，在根 `Cargo.toml` 配置 `[patch]`，验证后移除，不提交该临时配置。

## 本地构建与实测

`dist/local-build/Codex++.app` 丢失时，从 `/Applications/Codex++.app` 复制一份，补 `LSEnvironment`
（`CODEX_PLUS_STATE_DIR=<仓库>/dist/local-build/state`、`CODEX_PLUS_MANAGER_GUARD_PORT=63122`、
`CODEX_PLUS_LAUNCHER_GUARD_PORT=63123`、`CODEX_PLUS_PROTOCOL_PROXY_PORT=57421`）后按下面流程使用。

开发实例必须用独立的网关端口（`CODEX_PLUS_PROTOCOL_PROXY_PORT=57421`）：它和发行版的状态目录不同、网关 token 不同，
却共用 `~/.codex`。同用默认端口 57321 时，谁占着端口谁就用自己的 token 校验，另一个写进 Codex 的 token 会一直 401。
两个实例最后启动 / 接入的那个接管 Codex；关掉它后，重启另一个实例即可自动接回。

开发实例要和发行版一眼区分：`relaunch-local.mjs` 每次重装都会把固定 bundle 标成开发版——显示名「Codex++ DEV」、
图标叠橙色 DEV 角标（`scripts/dev-badge-icon.swift`）、`LSEnvironment` 写 `CODEX_PLUS_DEV_BUILD=1`（窗口标题和侧栏版本号加 DEV）
及独立端口。只改显示名和图标，bundle id 与目录名保持不变。

修改会影响应用行为、界面或注入资源的代码后，先跑对应测试和前端检查，再构建并启动固定本地实例：

```sh
node scripts/relaunch-local.mjs
```

脚本会构建前端和 release manager，替换固定 bundle、签名并启动。`--skip-build` 可复用现有 release 二进制，`--no-open` 可跳过启动。仅改文档时不需要重建应用。

- 固定 bundle 为 `dist/local-build/Codex++.app`。只替换应用二进制及脚本明确维护的图标资源，保留 `Info.plist`、`LSEnvironment` 和同级 `state/`。
- 不创建按任务或时间命名的 `dist/local-build-*`。脚本会识别并停止固定实例中的管理器进程，保留仍被客户端使用的 MCP 与 hook 进程。
- `dist/local-build/Codex++.app` 缺失时，复制 `/Applications/Codex++.app` 到固定位置，并设置 `LSEnvironment`。本机状态目录设为 `<仓库>/dist/local-build/state`，guard 端口使用 63122 和 63123。
- 交付前按需预览并清理历史本地构建：先运行 `node scripts/prune-local-builds.mjs` 检查清单，再运行 `node scripts/prune-local-builds.mjs --apply`。旧构建移入废纸篓，固定实例、正在使用、近期变更和带 `.keep` 的目录会受保护。

## 提交与发布

- 默认直接提交并合入 `main`。
- 仅在用户明确要求时创建 PR。
- 提交信息、PR 描述里不加 `Co-Authored-By: Claude …` 等 AI 署名；本地 `.git/hooks/commit-msg` 也会自动删掉这一行。

## 上游同步与定制保留（长期约定）

用户说「更新同步」「同步官网」「合并上游」时，按 [上游同步维护方案](docs/upstream-sync.md) 执行，并先读 [FastAiApi 定制保护清单](docs/fastai-customizations.md)。

- `origin` 是官方上游，只读取、拉取；`fastai` 是用户仓库，`main` 跟踪 `fastai/main`。推送必须显式指定 `fastai`，禁止向 `origin` 推送、强推或用上游覆盖用户分支。
- 默认同步当时的 `origin/main`，先固定目标 SHA、建立本地备份引用、审查差异，再在临时 `codex/sync-upstream-*` 分支使用普通 merge；验证通过后快进合入 `main`，不默认创建 PR。不使用 rebase 改写已发布历史。
- 必须逐项保留清单里的用户行为、数据兼容和自有更新源。冲突按行为合并，不批量选 ours/theirs，不用整文件覆盖；无文本冲突也必须检查语义兼容。
- 尽量减少长期差异：新增定制放独立模块，共享文件只做必要接入；优先复用上游能力，不在同步中夹带大重构。只有确认上游实现覆盖原定制行为并通过回归后，才移除重复实现。
- 每次同步更新定制清单和同步记录，记录上游/本地 SHA、冲突决策、测试及未验收项；执行本文要求的构建启动后再交付。遇到脏工作区、历史断裂、定制行为无法判定等阻碍，保留现场并说明，不猜测覆盖。
- 本约定不授权生产部署、发布安装包、触发付费请求或真实充值；这些另按用户当次授权执行。

## 上游发版脚本边界

上游新增的 `scripts/release.mjs` 与 tag 自动发版流程仅作上游机制参考，不直接用于 FastAiApi 自有发行。自有版本仍按既有签名更新方案维护，发布需用户当次授权，禁止脚本向 origin 推送。版本号文件清单可参考 `scripts/release-meta.mjs`。
