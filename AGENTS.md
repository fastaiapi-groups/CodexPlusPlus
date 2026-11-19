# AGENTS.md

本文件为 CodexPlusPlus 的工作规范，指导 agent 在本仓库工作。

## 项目概述

本仓库是用户维护的 [FastAiApi 定制版](https://github.com/fastaiapi-groups/CodexPlusPlus)，上游为 [BigPizzaV3/CodexPlusPlus](https://github.com/BigPizzaV3/CodexPlusPlus)。支持按模型粒度配置上下文窗口与自动压缩阈值（对应 issue #1171 / #931）。

采用 codex 原生 `model_catalog_json` 机制：通过 `model_list` 后缀语法（如 `deepseek-v4-pro[1M]`）声明每模型窗口，由 CodexPlusPlus 生成 catalog 文件并注入 config.toml 指针，codex 客户端运行时按模型识别各自窗口。

## 仓库结构

- `crates/codex-plus-core/` — 核心 Rust 库（配置生成、catalog 解析、数据模型）
- `apps/codex-plus-manager/` — Tauri 桌面应用，前端 React+TS
- `crates/codex-plus-data/` — 数据持久化
- `docs/` — 项目的设计文档、调研、计划

## 关键代码位置

- 数据模型：`crates/codex-plus-core/src/settings.rs` 的 `RelayProfile` 结构体
- 配置生成：`crates/codex-plus-core/src/relay_config.rs` 的 `apply_context_limits_to_config`
- catalog 解析：`crates/codex-plus-core/src/model_catalog.rs` 的 `parse_model_catalog_json_models`
- apply 流程入口：`crates/codex-plus-core/src/relay_config.rs` 的 `apply_relay_profile_to_home_with_switch_rules`
- 前端模型列表：`apps/codex-plus-manager/src/App.tsx` 的 `modelList` textarea

## 安全规则

- 禁止批量删除、rm -rf、rmdir /s
- 删除只能单个文件，删除前确认
- 清理历史本地构建统一走 `node scripts/prune-local-builds.mjs --apply`（移入废纸篓，可恢复），不要自行 rm -rf
- 禁止 sudo、提权、curl | bash
- 禁止泄露密钥、.env、auth.json、config.toml 凭据
- 不擅自改 Cargo.toml、package.json、.gitignore（除非任务必需）

## 命令执行

- 不运行未知脚本、不擅自装依赖
- 测试用 cargo test，不另起工具链

## 编码规范

- 对话用中文，代码可用英文，注释尽量中文
- 保持现有代码风格统一（Rust 标准、React+TS）
- 改动隔离 + opt-in，不破坏现有 per-profile 单值行为
- 不做需求外的操作

## 拓展接口约定

`window.codexPlus` 是开放给第三方用户脚本的接口层（`assets/inject/renderer-inject/91-extension-api.js`）。
改动这里要遵守：

- **已发布的类名与 `codexPlus.constants` 不再更名**，新增用新名字。第三方脚本按字面量依赖它们。
- **路由默认不开放**。`codexPlusExtensionRoutes` 是白名单，新增路由时要显式决定是否放给拓展；
  `/settings/set`、`/delete` 这类写能力不开放。契约测试会守住这条。
- **注册表持久、DOM 瞬态**。消费方不能缓存 DOM 引用，每次重建都要从注册中心读数据。
  见 `01-registry.js` 顶部的生命周期说明。
- **扫描调度**：拓展插入的节点必须带 `data-codex-plus-ext` 属性，否则会触发自喂扫描循环
  （issue #1960）。选择器按「有归属/无归属」两档登记，不要按脚本逐个登记，会耗尽配额。
- 改分片后必须跑 `node scripts/assemble-renderer-inject.mjs` 重新组装产物。

## 测试约定

- 沿用现有 `#[test]` + tempfile 风格（见 `crates/codex-plus-core/tests/all/relay_config.rs`）
- core / data 的集成测试合并为一个测试程序 `tests/all/`（每个文件是 `main.rs` 里的一个 `mod`），
  新测试文件放进 `tests/all/` 并在 `main.rs` 登记，不要再在 `tests/` 下直接加文件（每个都会多链接一次整个 core）。
  只跑某个文件：`cargo test -p codex-plus-core --test all relay_config::`
- 合并后各文件的用例在同一进程并行：改进程级状态（设置路径覆盖、诊断日志路径、环境变量）的用例
  必须先拿 `common::global_state_lock()`；需要独占进程的（改 `CODEX_PLUS_STATE_DIR`、常驻 helper 单例）
  才单独留在 `tests/` 下
- 断言读 config.toml 文本，如 `assert!(config.contains("model_catalog_json"))`
- 改行为要同步改/加对应测试

## 改完即构建启动（硬性要求）

每次改动完成、测试通过后，必须构建并启动本地实例，供用户在应用里实测。

推荐一条命令：`node scripts/relaunch-local.mjs`
（它会 `npm run vite:build` → `cargo build --release -p codex-plus-manager` → 原地替换固定 bundle 的二进制
→ `codesign` → `open` → 清理旧构建；`--skip-build` / `--no-open` 可分别跳过构建和启动。）

固定 bundle 的规则：

- 固定使用 `dist/local-build/Codex++.app`，只替换 `Contents/MacOS/CodexPlusPlus`
- 保留 bundle 的 `Info.plist` / `LSEnvironment` 和同级 `state/`，测试配置才能跨构建延续
- 若旧实例在运行，先 `pkill -f 'dist/local-build/Codex++.app/Contents/MacOS'` 再替换
- 交付前清理历史构建：`node scripts/prune-local-builds.mjs --apply`（移入废纸篓，可恢复；relaunch 脚本会自动执行）

**不要再新建 `dist/local-build-<任务名>-<时间戳>` 目录，也不要按任务改名或改 bundle id。**
每个副本都会以独立 bundle id 注册进 LaunchServices，Finder / Launchpad 里就会堆出一排同名 Codex++（已踩过坑）。

`dist/local-build/Codex++.app` 丢失时，从 `/Applications/Codex++.app` 复制一份，补 `LSEnvironment`
（`CODEX_PLUS_STATE_DIR=<仓库>/dist/local-build/state`、`CODEX_PLUS_MANAGER_GUARD_PORT=63122`、
`CODEX_PLUS_LAUNCHER_GUARD_PORT=63123`、`CODEX_PLUS_PROTOCOL_PROXY_PORT=57421`）后按上面流程使用。

开发实例必须用独立的网关端口（`CODEX_PLUS_PROTOCOL_PROXY_PORT=57421`）：它和发行版的状态目录不同、网关 token 不同，
却共用 `~/.codex`。同用默认端口 57321 时，谁占着端口谁就用自己的 token 校验，另一个写进 Codex 的 token 会一直 401。
两个实例最后启动 / 接入的那个接管 Codex；关掉它后，重启另一个实例即可自动接回。

开发实例要和发行版一眼区分：`relaunch-local.mjs` 每次重装都会把固定 bundle 标成开发版——显示名「Codex++ DEV」、
图标叠橙色 DEV 角标（`scripts/dev-badge-icon.swift`）、`LSEnvironment` 写 `CODEX_PLUS_DEV_BUILD=1`（窗口标题和侧栏版本号加 DEV）
及独立端口。只改显示名和图标，bundle id 与目录名保持不变。

不要在只跑完测试就交付；构建启动属于交付的一部分。

## 提交与合入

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
