//! 多分组自动换 Key（opt-in）。
//!
//! Codex 一份配置只带一个 Key，换到别的分组的模型会被平台拒绝。这里把当前平台每个分组的
//! Key 同步成 Codex++ 网关池里的一个上游，再让 Codex 接入网关：之后在 Codex 里换模型，
//! 网关按模型名选到对应分组的 Key。只复用上游网关的现成能力，不改它的路由。

use codex_plus_core::fastaiapi_platform::{self as panels, Platform};
use codex_plus_core::gateway::apply::{self, ApplyContext, ProviderInput};
use codex_plus_core::gateway::route;
use codex_plus_core::gateway::store::{GatewaySettings, GatewayStore};
use codex_plus_core::settings::{BackendSettings, RelayProtocol, SettingsStore};
use codex_plus_core::tools::ToolId;
use serde_json::{Value, json};

/// 网关供应商的来源标记：`fastaiapi:<平台>:<分组>`，据此识别并更新自己同步进去的上游。
fn source_prefix(platform: Platform) -> String {
    format!("fastaiapi:{}:", platform.id())
}

fn context() -> ApplyContext {
    ApplyContext::default_paths(
        codex_plus_core::resident_helper::resident_helper_port()
            .unwrap_or_else(codex_plus_core::protocol_proxy::protocol_proxy_port),
    )
}

fn text(error: anyhow::Error) -> String {
    format!("{error:#}")
}

/// 当前平台同步进网关的上游 id。
fn synced_ids(gateway: &GatewaySettings, platform: Platform) -> Vec<String> {
    let prefix = source_prefix(platform);
    gateway
        .providers
        .iter()
        .filter(|provider| provider.enabled && provider.source.starts_with(&prefix))
        .map(|provider| provider.relay.id.clone())
        .collect()
}

/// Codex 绑定实际在用的当前平台分组上游。池里有但被绑定排除的不算：
/// 两个平台都同步过时，Codex 同一时间只用其中一个平台的分组。
fn in_use_ids(gateway: &GatewaySettings, platform: Platform) -> Vec<String> {
    let Some(binding) = gateway.active_binding(&ToolId::Codex) else {
        return Vec::new();
    };
    synced_ids(gateway, platform)
        .into_iter()
        .filter(|id| !binding.pool_exclude.contains(id))
        .collect()
}

/// Codex 已接入网关，并且正在用当前平台同步的分组。
pub(crate) fn enabled(platform: Platform) -> bool {
    GatewayStore::default()
        .load()
        .is_ok_and(|gateway| !in_use_ids(&gateway, platform).is_empty())
}

/// 自动换 Key 开着时 Codex 的默认文字模型（网关绑定的主模型）。
pub(crate) fn default_model(platform: Platform) -> Option<String> {
    let gateway = GatewayStore::default().load().ok()?;
    let binding = gateway.active_binding(&ToolId::Codex)?;
    if in_use_ids(&gateway, platform).is_empty() {
        return None;
    }
    Some(route::binding_default_model(&gateway, binding)).filter(|model| !model.is_empty())
}

/// 用户是否关掉了自动换 Key。没有这个文件就是默认开启。
fn preference_path(platform: Platform) -> std::path::PathBuf {
    codex_plus_core::paths::default_app_state_dir().join(format!("account-{}-auto-key", platform.id()))
}
fn wanted(platform: Platform) -> bool {
    std::fs::read_to_string(preference_path(platform)).map_or(true, |value| value.trim() != "off")
}
fn remember(platform: Platform, on: bool) -> Result<(), String> {
    codex_plus_core::settings::atomic_write(
        &preference_path(platform),
        if on { b"on" } else { b"off" },
    )
    .map_err(|_| "无法保存自动换 Key 的开关".to_owned())
}

/// 没在用本平台分组时，登录后能不能自动接管 Codex。
///
/// 首次登录默认接入本平台，同时初始化文字模型。开关偏好建立后，沿用当前平台连接，
/// 用户后来改用官方账号、其他供应商或另一平台时保留该选择。
fn takeover_allowed(
    platform: Platform,
    gateway: &GatewaySettings,
    settings: &BackendSettings,
    first_login: bool,
) -> bool {
    if first_login {
        return true;
    }
    let active = settings.active_relay_id.trim();
    if active == apply::CODEX_GATEWAY_RELAY_ID {
        // 网关接着 Codex 但没有任何绑定在生效，属于残留状态，可以接管。
        return gateway.active_binding(&ToolId::Codex).is_none();
    }
    active.is_empty()
        || active.starts_with(&platform.profile_prefix())
        || !settings.relay_profiles.iter().any(|profile| profile.id == active)
}

const DEFAULT_TEXT_MODELS: [&str; 2] = ["gpt-6.1-sol", "gpt-5.6-sol"];

/// 首次登录的默认文字选择：按默认模型的优先级找含它的分组（auto、default 排在前面），
/// 都没有时用第一个分组的第一个文字模型。返回 (Key id, Key, 分组模型, 默认模型)。
fn default_text_choice(
    candidates: Vec<(i64, String, Vec<String>)>,
) -> Option<(i64, String, Vec<String>, String)> {
    let index = DEFAULT_TEXT_MODELS
        .iter()
        .find_map(|wanted| {
            candidates
                .iter()
                .position(|(_, _, models)| models.iter().any(|model| model == wanted))
        })
        .unwrap_or(0);
    let (key_id, key, models) = candidates.into_iter().nth(index)?;
    let model = preferred_text_model(&models)?;
    Some((key_id, key, models, model))
}

/// 默认文字模型：优先 `gpt-6.1-sol`，其次 `gpt-5.6-sol`，都没有就用列表里的第一个。
fn preferred_text_model(models: &[String]) -> Option<String> {
    DEFAULT_TEXT_MODELS
        .into_iter()
        .find(|wanted| models.iter().any(|model| model == wanted))
        .map(str::to_owned)
        .or_else(|| models.first().cloned())
}

/// 用户在账户页选了文字模型：Codex 正由网关接着、且自动换 Key 没被关掉时，由网关来承接
/// （必要时先同步本平台分组并切到本平台），返回 true；否则返回 false，调用方按单 Key 直连处理。
pub(crate) async fn use_gateway_for(platform: Platform, model: &str) -> Result<bool, String> {
    let gateway = GatewayStore::default().load().map_err(text)?;
    if gateway.active_binding(&ToolId::Codex).is_none() || !wanted(platform) {
        return Ok(false);
    }
    if !in_use_ids(&gateway, platform).is_empty() {
        set_default_model(model)?;
        return Ok(true);
    }
    if synced_ids(&gateway, platform).is_empty() {
        sync(platform).await?;
    }
    connect(platform, model)?;
    Ok(true)
}

fn status(platform: Platform) -> Result<Value, String> {
    let gateway = GatewayStore::default().load().map_err(text)?;
    let settings = SettingsStore::default().load().map_err(text)?;
    let ids = in_use_ids(&gateway, platform);
    let on = !ids.is_empty();
    let model = gateway
        .binding(&ToolId::Codex)
        .map(|binding| route::binding_default_model(&gateway, binding))
        .unwrap_or_default();
    Ok(json!({"enabled":on,"groups":ids.len(),"model":model,"wanted":wanted(platform),
        "eligible":wanted(platform) && (on || takeover_allowed(platform, &gateway, &settings, !preference_path(platform).exists()))}))
}

/// 将用户显式选中的分组提升到本平台同步上游的最前面：
/// 当多个分组提供同名模型（如 `【claude】max满血` 与 `【claude】max特价` 同含 `claude-opus-5-6`）时，
/// 网关按池内顺序路由，优先命中用户刚选定的分组 Key。
fn preferred_group_order(gateway: &GatewaySettings, platform: Platform, group: &str) -> Option<Vec<String>> {
    let target_source = format!("{}{group}", source_prefix(platform));
    let target_id = gateway
        .providers
        .iter()
        .find(|provider| provider.enabled && provider.source == target_source)?
        .relay
        .id
        .clone();
    let mut order = Vec::with_capacity(gateway.providers.len());
    order.push(target_id.clone());
    for provider in &gateway.providers {
        if provider.relay.id != target_id {
            order.push(provider.relay.id.clone());
        }
    }
    Some(order)
}

pub(crate) fn prefer_group(platform: Platform, group: &str) -> Result<(), String> {
    let store = GatewayStore::default();
    let gateway = store.load().map_err(text)?;
    if let Some(order) = preferred_group_order(&gateway, platform, group) {
        apply::reorder_providers(&store, &order).map_err(text)?;
    }
    Ok(())
}

/// 自动换 Key 开着时切换默认文字模型：只改网关绑定的主模型，Codex 仍走网关。
pub(crate) fn set_default_model(model: &str) -> Result<(), String> {
    let ctx = context();
    let gateway = ctx.gateway.load().map_err(text)?;
    let mut binding = gateway
        .active_binding(&ToolId::Codex)
        .cloned()
        .ok_or("Codex 尚未接入网关")?;
    if !route::model_is_routable(&gateway, &binding, model) {
        return Err("所选模型不在已同步的分组里，请先重新同步分组 Key。".into());
    }
    binding.model = model.to_owned();
    apply::enable_binding(&ctx, &ToolId::Codex, binding).map_err(text)?;
    Ok(())
}

/// 平台目录没标类型、通用规则也认不出的图片 / 视频模型（Gemini 生图的 nano-banana、
/// 魔法视频的 mx-h3）。它们不能对话，不放进 Codex 的模型列表。
fn media_by_name(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    lower.contains("banana") || lower.starts_with("mx-h3")
}

/// 分组目录里的文字模型：优先用平台列出的 `model_ids`，没有时退回价格表里的模型名。
fn group_text_models(catalog: &Value) -> Vec<String> {
    let mut models: Vec<String> = match catalog["model_ids"].as_array() {
        Some(ids) => ids.iter().filter_map(|id| id.as_str()).map(str::to_owned).collect(),
        None => catalog["models"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| row["model"].as_str())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    };
    // 类型以平台目录标注为准（「香蕉分组」「魔法视频分组」的模型名看不出是图片 / 视频），没标注再按名字猜。
    let kind = |model: &str| {
        catalog["models"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["model"] == model))
            .and_then(|row| row["kind"].as_str())
            .unwrap_or_else(|| codex_plus_core::fastaiapi::model_kind(model))
            .to_owned()
    };
    models.retain(|model| kind(model) == "text" && !media_by_name(model));
    models.sort();
    models.dedup();
    models
}

async fn sync(platform: Platform) -> Result<Value, String> {
    let route_before = panels::route(platform).await;
    let origin = panels::origin(platform).await;
    let groups = panels::account(platform, "groups", "", Value::Null).await?;
    let mut groups: Vec<(String, String)> = groups
        .as_array()
        .ok_or("无法读取模型分组")?
        .iter()
        .filter_map(|group| {
            let id = group["id"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| group["id"].as_i64().map(|id| id.to_string()))?;
            Some((id.clone(), group["name"].as_str().unwrap_or(&id).to_owned()))
        })
        .collect();
    // 同一模型多个分组都有时，网关按池内顺序优先用靠前的：New API 的 auto Key 会跨分组路由，排最前，
    // 其次 default。
    groups.sort_by_key(|(_, name)| match name.as_str() {
        "auto" if platform == Platform::NewApi => 0,
        "default" => 1,
        _ => 2,
    });
    // 模型以分组目录为准：New API 的 /v1/models 不按 Key 的分组过滤，每把 Key 都返回同一份列表。
    let catalogs = panels::account(platform, "group_model_catalogs", "", Value::Null).await?;
    let store = GatewayStore::default();
    let prefix = source_prefix(platform);
    let (mut synced, mut models_total, mut skipped) = (0usize, 0usize, Vec::new());
    let mut kept: Vec<String> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    // 同步成功的分组：首次登录还没选过文字模型时，从中挑含默认模型的分组建立账户页的默认选择。
    let mut candidates: Vec<(i64, String, Vec<String>)> = Vec::new();
    for (group, name) in groups {
        // 目录这次没取到（平台接口瞬时失败）不等于分组没有文字模型：保留上次同步的上游，不动它。
        // New API 的分组模型以 `model_ids` 为准，缺了它说明这次没列出来，价格表里的模型不完整。
        let catalog = catalogs["catalogs"].get(&group);
        if catalog.is_none()
            || (platform == Platform::NewApi
                && !catalog.is_some_and(|catalog| catalog["model_ids"].is_array()))
        {
            kept.push(format!("{prefix}{group}"));
            skipped.push(format!("{name}：分组模型目录暂时取不到，沿用上次同步的结果"));
            continue;
        }
        let models = group_text_models(&catalogs["catalogs"][&group]);
        if models.is_empty() {
            // 没有文字模型的分组（纯图片 / 视频）不需要进 Codex，也不为它建 Key。
            continue;
        }
        // 复用分组自己的可用 Key，没有才创建一把。必须是该分组的 Key（`exact`）：
        // New API 的 auto Key 只能用 auto 覆盖的模型，拿它调其它分组的模型会被平台拒绝。
        let key = match panels::account(
            platform,
            "ensure_group_key",
            "",
            json!({"group_id":group,"name":format!("Codex++ {}", platform.name()),"exact":true}),
        )
        .await
        {
            Ok(key) => key,
            Err(error) => {
                skipped.push(format!("{name}：{error}"));
                continue;
            }
        };
        let Some(id) = key["id"].as_i64() else {
            skipped.push(format!("{name}：无法读取分组 Key"));
            continue;
        };
        // 只要 Key 明文：模型以分组目录为准，不再逐个分组请求 /v1/models。
        let secret = match panels::key_secret(platform, id).await {
            Ok(secret) => secret,
            Err(error) => {
                skipped.push(format!("{name}：{error}"));
                continue;
            }
        };
        if panels::route(platform).await != route_before {
            return Err("路线已切换，请重新开启".into());
        }
        let input = ProviderInput {
            name: format!("{} {name}", platform.name()),
            base_url: format!("{origin}/v1"),
            protocol: RelayProtocol::Responses,
            keys: vec![secret],
            model: preferred_text_model(&models).unwrap_or_default(),
            model_list: models.join("\n"),
            ..Default::default()
        };
        let source = format!("{prefix}{group}");
        kept.push(source.clone());
        let existing = store.load().map_err(text)?.providers.iter().find_map(|p| {
            (p.source == source).then(|| p.relay.id.clone())
        });
        order.push(match existing {
            Some(id) => {
                apply::update_provider(&store, &id, &input).map_err(text)?;
                id
            }
            None => apply::create_provider(&store, &input, &source, None).map_err(text)?.1,
        });
        candidates.push((id, input.keys[0].clone(), models.clone()));
        synced += 1;
        models_total += models.len();
    }
    // 上次同步过、这次已不在（分组下线或不再有文字模型）的上游要清掉，否则换模型会选到无效的 Key。
    if synced > 0 {
        let stale: Vec<String> = store
            .load()
            .map_err(text)?
            .providers
            .iter()
            .filter(|p| p.source.starts_with(&prefix) && !kept.contains(&p.source))
            .map(|p| p.relay.id.clone())
            .collect();
        for id in stale {
            if let Err(error) = apply::delete_provider(&store, &id) {
                skipped.push(format!("{id}：{}", text(error)));
            }
        }
    }
    // 已存在的上游更新后位置不变，这里按本次顺序（auto、default 在前）重排。
    apply::reorder_providers(&store, &order).map_err(text)?;
    if synced == 0 {
        return Err(format!(
            "没有可同步的分组。{}",
            skipped.first().cloned().unwrap_or_default()
        ));
    }
    // 首次登录：账户页还没有文字模型选择时，用第一个分组的 Key 和默认模型建一个，
    // 这样文本测试和「文字模型」卡片登录后就可用，不用先手动选一次。
    if !super::fastaiapi_commands::has_text_choice(platform)
        && let Some((key_id, key, models, model)) = default_text_choice(candidates)
    {
        super::fastaiapi_commands::remember_text_choice(platform, key_id, model, key, models)
            .await?;
    }
    Ok(json!({"groups":synced,"models":models_total,"skipped":skipped}))
}

/// Codex 绑定里要排除的上游：当前平台同步的分组一律放行，另一个平台同步的分组一律排除
/// （两个平台的同名模型不能混着用）。首次接入时连池里其它供应商也排除，不悄悄带进 Codex；
/// 已接入时保留用户原来对其它供应商的选择。
fn scoped_excludes(
    gateway: &GatewaySettings,
    platform: Platform,
    current: &[String],
    already_enabled: bool,
) -> Vec<String> {
    let ours = source_prefix(platform);
    gateway
        .providers
        .iter()
        .filter(|provider| {
            if provider.source.starts_with(&ours) {
                false
            } else if provider.source.starts_with("fastaiapi:") {
                true
            } else {
                !already_enabled || current.contains(&provider.relay.id)
            }
        })
        .map(|provider| provider.relay.id.clone())
        .collect()
}

fn connect(platform: Platform, preferred: &str) -> Result<(), String> {
    // 先确保本机网关在监听，再改 Codex 配置：网关起不来（端口被别的程序或另一个 Codex++ 占着）时
    // 不能先把 Codex 指过去，否则 Codex 拿着这边的 token 打到别人的网关上，只会 401 或连不上。
    let port = codex_plus_core::resident_helper::resident_helper_port()
        .unwrap_or_else(codex_plus_core::protocol_proxy::protocol_proxy_port);
    codex_plus_core::resident_helper::ensure_resident_helper(port).map_err(|error| {
        format!("本地网关没能在端口 {port} 启动，Codex 未做改动：{error:#}")
    })?;
    let ctx = ApplyContext::default_paths(port);
    // 接入网关要写 Codex 配置；「只用增强功能」模式留下的总开关关闭状态在这里打开，登录后才能直接用。
    let mut settings = ctx.settings.load().map_err(|_| "无法读取本地配置")?;
    if !settings.relay_profiles_enabled {
        settings.relay_profiles_enabled = true;
        ctx.settings.save(&settings).map_err(|_| "无法打开供应商配置开关")?;
        crate::gateway_commands::notify_settings_changed();
    }
    let gateway = ctx.gateway.load().map_err(text)?;
    let mut binding = gateway.binding(&ToolId::Codex).cloned().unwrap_or_default();
    binding.pool_exclude = scoped_excludes(&gateway, platform, &binding.pool_exclude, binding.enabled);
    if !preferred.is_empty() && route::model_is_routable(&gateway, &binding, preferred) {
        binding.model = preferred.to_owned();
    } else if binding.model.is_empty() || !route::model_is_routable(&gateway, &binding, &binding.model) {
        // 没有可沿用的选择：用默认文字模型，池里没有它时留空交给网关取第一个供应商的默认模型。
        binding.model = DEFAULT_TEXT_MODELS
            .into_iter()
            .find(|model| route::model_is_routable(&gateway, &binding, model))
            .unwrap_or_default()
            .to_owned();
    }
    apply::enable_binding(&ctx, &ToolId::Codex, binding).map_err(text)?;
    crate::gateway_commands::register_shared_tokens();
    ensure_default_login_identity();
    // Codex 当前连接已改为网关：让主界面重读配置，不再显示「当前 Codex 使用官方账号」。
    crate::gateway_commands::notify_settings_changed();
    if crate::commands::sync_resident_helper().is_none() {
        return Err("已写入网关配置，但本地网关没能启动，请查看诊断日志".into());
    }
    Ok(())
}

/// 是否应为 FastAiApi / TuMeiAPI 接入自动套用默认登录身份（「纯 API + 解锁更多入口」）。
///
/// 仅当用户从未显式选过「Codex 登录身份」（`native_auth_selection == None`）且未开启解锁，
/// 同时当前 Codex 正通过本平台网关或本平台单 Key 供应商连接时返回 true。
/// 一旦自动设置完成（写入 `NativeAuthSelection::None`）或用户后续手动改选 ChatGPT 账号 / 关闭解锁，
/// `native_auth_selection` 变为 `Some(...)`，不再覆写用户选择。
fn should_apply_default_login_identity(
    settings: &BackendSettings,
    gateway: &GatewaySettings,
) -> bool {
    if settings.native_auth_selection.is_some() || settings.chatgpt_compat_enabled {
        return false;
    }
    let on_our_gateway = settings.active_relay_id == apply::CODEX_GATEWAY_RELAY_ID
        && (!in_use_ids(gateway, Platform::NewApi).is_empty()
            || !in_use_ids(gateway, Platform::SubApi).is_empty());
    let on_our_direct = settings
        .active_relay_id
        .starts_with(&Platform::NewApi.profile_prefix())
        || settings
            .active_relay_id
            .starts_with(&Platform::SubApi.profile_prefix());
    on_our_gateway || on_our_direct
}

/// 首次接入或升级后，自动将 Codex 登录身份设为「纯 API + 解锁更多入口」：
/// 备份并移除 live `auth.json` 中可能失效的旧 ChatGPT OAuth，切换为自定义供应商并启用内存虚拟登录，
/// 让用户登录平台后无需任何额外设置即可直接启动 Codex 使用。
/// 失败仅记录诊断日志，不阻断主连接流程。
pub(crate) fn ensure_default_login_identity() {
    let Ok(settings) = SettingsStore::default().load() else {
        return;
    };
    let Ok(gateway) = GatewayStore::default().load() else {
        return;
    };
    if !should_apply_default_login_identity(&settings, &gateway) {
        return;
    }
    let result = crate::gateway_commands::set_codex_login_identity("local".to_string(), None);
    if result.status != "ok" {
        let _ = codex_plus_core::diagnostic_log::append_diagnostic_log(
            "fastaiapi.default_login_identity_skipped",
            json!({ "message": result.message }),
        );
    }
}

/// `action`：`status` 查询、`enable` 同步分组 Key 并接入网关、`disable` 断开并恢复直连。
#[tauri::command]
pub async fn fastaiapi_auto_key(
    action: String,
    platform: Option<String>,
    model: Option<String>,
) -> Result<Value, String> {
    let platform = panels::resolve(platform.as_deref())?;
    match action.as_str() {
        "status" => status(platform),
        "enable" => {
            panels::ensure_current(platform).await?;
            let mut result = sync(platform).await?;
            connect(platform, model.as_deref().unwrap_or_default())?;
            remember(platform, true)?;
            result["status"] = status(platform)?;
            Ok(result)
        }
        "disable" => {
            let settings = SettingsStore::default()
                .load()
                .map_err(|_| "无法读取本地配置")?;
            remember(platform, false)?;
            if GatewayStore::default()
                .load()
                .is_ok_and(|gateway| gateway.active_binding(&ToolId::Codex).is_some())
            {
                apply::disable_binding(&context(), &settings, &ToolId::Codex).map_err(text)?;
                // 走网关期间切过线路的话，恢复出来的直连配置还指着旧线路，这里对齐到当前线路。
                super::fastaiapi_commands::update_account_route(
                    platform,
                    panels::origin(platform).await,
                )?;
            }
            status(platform)
        }
        _ => Err("未知操作".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_login_initializes_even_with_an_existing_official_connection() {
        let settings = BackendSettings {
            active_relay_id: "official-account".into(),
            relay_profiles: vec![codex_plus_core::settings::RelayProfile {
                id: "official-account".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let gateway = GatewaySettings::default();
        assert!(takeover_allowed(Platform::SubApi, &gateway, &settings, true));
        assert!(!takeover_allowed(Platform::SubApi, &gateway, &settings, false));
        assert!(takeover_allowed(Platform::NewApi, &gateway, &settings, true));
        assert!(!takeover_allowed(Platform::NewApi, &gateway, &settings, false));
    }

    #[test]
    fn group_text_models_follow_the_catalog_and_drop_media_models() {
        let catalog = json!({
            "model_ids": ["gpt-6-sol", "sd-2-c1", "gemini-nano-banana-2.1", "mx-h3", "claude-opus-5"],
            "models": [{"model":"sd-2-c1","kind":"video"},{"model":"gpt-6-sol","kind":"text"}]
        });
        assert_eq!(group_text_models(&catalog), ["claude-opus-5", "gpt-6-sol"]);
        // 没有 model_ids 时退回价格表里的模型名。
        let priced = json!({"models":[{"model":"glm-5.3-flash","kind":"text"},{"model":"gpt-image-2","kind":"image"}]});
        assert_eq!(group_text_models(&priced), ["glm-5.3-flash"]);
        assert!(group_text_models(&Value::Null).is_empty());
    }

    #[test]
    fn default_text_choice_uses_the_group_that_has_the_default_model() {
        let group = |id: i64, items: &[&str]| {
            (id, format!("sk-{id}"), items.iter().map(|item| item.to_string()).collect::<Vec<_>>())
        };
        // 第一个分组没有 gpt-6.1-sol 时，不能拿它的第一个模型当默认。
        let choice = default_text_choice(vec![
            group(1, &["claude-opus-5", "gpt-5.6-sol"]),
            group(2, &["glm-5.3"]),
            group(3, &["gpt-6.1-sol", "gpt-6-sol"]),
        ])
        .unwrap();
        assert_eq!((choice.0, choice.3.as_str()), (3, "gpt-6.1-sol"));
        let fallback = default_text_choice(vec![group(1, &["glm-5.3"]), group(2, &["claude-opus-5", "gpt-5.6-sol"])]).unwrap();
        assert_eq!((fallback.0, fallback.3.as_str()), (2, "gpt-5.6-sol"));
        let other = default_text_choice(vec![group(1, &["glm-5.3"])]).unwrap();
        assert_eq!((other.0, other.3.as_str()), (1, "glm-5.3"));
        assert!(default_text_choice(Vec::new()).is_none());
    }

    #[test]
    fn default_text_model_prefers_the_house_defaults() {
        let list = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
        assert_eq!(
            preferred_text_model(&list(&["claude-opus-5", "gpt-5.6-sol", "gpt-6.1-sol"])).as_deref(),
            Some("gpt-6.1-sol")
        );
        assert_eq!(
            preferred_text_model(&list(&["claude-opus-5", "gpt-5.6-sol"])).as_deref(),
            Some("gpt-5.6-sol")
        );
        assert_eq!(preferred_text_model(&list(&["glm-5.3"])).as_deref(), Some("glm-5.3"));
        assert_eq!(preferred_text_model(&[]), None);
    }

    #[test]
    fn binding_only_uses_the_current_platform_groups() {
        let provider = |source: &str, id: &str| {
            let relay = codex_plus_core::settings::RelayProfile {
                id: id.into(),
                ..Default::default()
            };
            json!({"source":source,"relay":relay})
        };
        let gateway: GatewaySettings = serde_json::from_value(json!({"providers":[
            provider("fastaiapi:newapi:auto", "tumei-auto"),
            provider("fastaiapi:subapi:2", "fast-gpt"),
            provider("codex:x", "other"),
            provider("", "mine"),
        ]}))
        .unwrap();
        // 首次接入：只留当前平台。
        assert_eq!(
            scoped_excludes(&gateway, Platform::SubApi, &[], false),
            ["tumei-auto", "other", "mine"]
        );
        // 池里有另一个平台的分组但被绑定排除时，不算那个平台「已开启」。
        let mut bound = gateway.clone();
        bound.bindings.insert(
            "codex".into(),
            codex_plus_core::gateway::store::AgentBinding {
                enabled: true,
                pool_exclude: vec!["tumei-auto".into()],
                ..Default::default()
            },
        );
        assert!(in_use_ids(&bound, Platform::NewApi).is_empty());
        assert_eq!(in_use_ids(&bound, Platform::SubApi), ["fast-gpt"]);
        // 已接入后换平台：另一个平台的分组排除，用户原来放行的供应商继续放行。
        assert_eq!(
            scoped_excludes(&gateway, Platform::NewApi, &["tumei-auto".into(), "other".into()], true),
            ["fast-gpt", "other"]
        );
    }

    #[test]
    fn default_login_identity_applies_only_to_unconfigured_fastaiapi_connections() {
        use codex_plus_core::gateway::store::AgentBinding;
        use codex_plus_core::settings::NativeAuthSelection;

        let provider = |source: &str, id: &str| {
            let relay = codex_plus_core::settings::RelayProfile {
                id: id.into(),
                ..Default::default()
            };
            json!({"source": source, "relay": relay})
        };
        let mut gateway: GatewaySettings = serde_json::from_value(json!({"providers": [
            provider("fastaiapi:newapi:auto", "tumei-auto"),
            provider("codex:other", "other"),
        ]}))
        .unwrap();
        gateway.bindings.insert(
            "codex".into(),
            AgentBinding {
                enabled: true,
                pool_exclude: vec!["other".into()],
                ..Default::default()
            },
        );

        let gateway_settings = BackendSettings {
            active_relay_id: apply::CODEX_GATEWAY_RELAY_ID.into(),
            ..Default::default()
        };
        assert!(should_apply_default_login_identity(&gateway_settings, &gateway));

        // 直连单 Key（TuMeiAPI / FastAiAPI）未配置登录身份时同样默认套用。
        let direct_newapi = BackendSettings {
            active_relay_id: Platform::NewApi.profile_id(12),
            ..Default::default()
        };
        assert!(should_apply_default_login_identity(&direct_newapi, &GatewaySettings::default()));
        let direct_subapi = BackendSettings {
            active_relay_id: Platform::SubApi.profile_id(8),
            ..Default::default()
        };
        assert!(should_apply_default_login_identity(&direct_subapi, &GatewaySettings::default()));

        // 非本平台供应商（官方账号或第三方中转）不自动改写登录身份。
        let official = BackendSettings {
            active_relay_id: "official-account".into(),
            ..Default::default()
        };
        assert!(!should_apply_default_login_identity(&official, &gateway));

        // 网关里排除本平台、只用第三方供应商时，不自动改写。
        let mut other_only_gateway = gateway.clone();
        other_only_gateway.bindings.get_mut("codex").unwrap().pool_exclude =
            vec!["tumei-auto".into()];
        assert!(!should_apply_default_login_identity(&gateway_settings, &other_only_gateway));

        // 用户已显式选择纯 API（关解锁）或真实 ChatGPT 账号，或解锁已开时，不再覆写。
        let explicit_none = BackendSettings {
            native_auth_selection: Some(NativeAuthSelection::None),
            ..gateway_settings.clone()
        };
        assert!(!should_apply_default_login_identity(&explicit_none, &gateway));

        let explicit_account = BackendSettings {
            native_auth_selection: Some(NativeAuthSelection::Account {
                account_ref: "acct-1".into(),
            }),
            ..gateway_settings.clone()
        };
        assert!(!should_apply_default_login_identity(&explicit_account, &gateway));

        let already_unlocked = BackendSettings {
            chatgpt_compat_enabled: true,
            ..gateway_settings
        };
        assert!(!should_apply_default_login_identity(&already_unlocked, &gateway));
    }

    #[test]
    fn preferred_group_order_promotes_selected_group_ahead_of_siblings() {
        let provider = |source: &str, id: &str| {
            let relay = codex_plus_core::settings::RelayProfile {
                id: id.into(),
                ..Default::default()
            };
            json!({"source": source, "relay": relay})
        };
        let gateway: GatewaySettings = serde_json::from_value(json!({"providers": [
            provider("fastaiapi:newapi:default", "p-default"),
            provider("fastaiapi:newapi:【claude】max特价", "p-cheap"),
            provider("fastaiapi:newapi:【claude】max满血", "p-full"),
            provider("codex:other", "p-other"),
        ]}))
        .unwrap();
        assert_eq!(
            preferred_group_order(&gateway, Platform::NewApi, "【claude】max满血"),
            Some(vec!["p-full".into(), "p-default".into(), "p-cheap".into(), "p-other".into()])
        );
        assert_eq!(preferred_group_order(&gateway, Platform::NewApi, "missing"), None);
    }
}
