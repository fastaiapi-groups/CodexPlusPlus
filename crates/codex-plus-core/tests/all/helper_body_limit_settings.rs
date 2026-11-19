// 本地协议代理请求体上限设置：默认值、落盘/读取、部分更新白名单与范围夹取。
//
// 背景：带大量截图历史的长会话请求体会超过 128 MiB 直接收到 413 并中断对话，
// 因此默认值改为允许的最大值 512 MiB（旧默认 128 一次性迁移），设置项范围 32~512 MiB。
// 与 proxy_auto_retry_settings.rs 一样，这里同时覆盖 `store.save()`（管理器整份保存）
// 和 `store.update()`（`/settings/set` 部分更新白名单）：漏登记
// merge_known_setting_fields 的键会 HTTP 200 但值不变，必须由测试守住。
use codex_plus_core::settings::{BackendSettings, SettingsStore};
use serde_json::json;

#[test]
fn helper_body_limit_defaults_to_512_mib_for_old_settings() {
    let defaults = BackendSettings::default();
    assert_eq!(defaults.helper_max_request_body_mib, 512);
    assert_eq!(defaults.helper_max_request_body_bytes(), 512 * 1024 * 1024);

    let raw = serde_json::to_value(&defaults).unwrap();
    assert_eq!(raw["helperMaxRequestBodyMib"], json!(512));

    // 旧 settings.json 没有该键时必须补默认值，而不是落成 0 或报错。
    let settings: BackendSettings = serde_json::from_value(json!({
        "enhancementsEnabled": true,
        "codexAppThreadIdBadge": true,
    }))
    .unwrap();
    assert_eq!(settings.helper_max_request_body_mib, 512);
    assert_eq!(settings.helper_max_request_body_bytes(), 512 * 1024 * 1024);
    assert!(settings.codex_app_thread_id_badge);
}

#[test]
fn legacy_default_128_mib_is_upgraded_once_and_later_choices_stick() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    let store = SettingsStore::new(path.clone());
    // 旧版本写下的设置：当时的默认 128，没有迁移标记。
    let mut raw = serde_json::to_value(BackendSettings::default()).unwrap();
    raw["helperMaxRequestBodyMib"] = json!(128);
    raw.as_object_mut().unwrap().remove("helperMaxRequestBodyMibMigrated");
    std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded.helper_max_request_body_mib, 512);
    store.save(&loaded).unwrap();

    // 迁移之后用户再手动选 128：保留，不再被改回 512。
    store.update(json!({"helperMaxRequestBodyMib": 128})).unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 128);

    // 旧版本里用户自己改过的值（不是旧默认）不动。
    raw["helperMaxRequestBodyMib"] = json!(256);
    std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 256);
}

#[test]
fn helper_body_limit_round_trips_and_clamps() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    let store = SettingsStore::new(path.clone());

    let mut settings = BackendSettings::default();
    settings.helper_max_request_body_mib = 256;
    store.save(&settings).unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 256);

    // 只改这一个键：必须命中 merge_known_setting_fields 白名单。
    store
        .update(json!({"helperMaxRequestBodyMib": 300}))
        .unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 300);
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(raw["helperMaxRequestBodyMib"], json!(300));

    // 写入路径：超范围值夹取到 32~512。
    store
        .update(json!({"helperMaxRequestBodyMib": 9999}))
        .unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 512);
    store.update(json!({"helperMaxRequestBodyMib": 1})).unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 32);

    // 手改 settings.json 写入超范围值，读取时同样夹取。
    let mut raw = serde_json::to_value(BackendSettings::default()).unwrap();
    raw["helperMaxRequestBodyMib"] = json!(4096);
    std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
    assert_eq!(store.load().unwrap().helper_max_request_body_mib, 512);
}

#[test]
fn helper_body_limit_bytes_never_overflow() {
    // 极端值（手改配置 / 未来字段类型变化）换算字节时不能溢出或回绕。
    let mut settings = BackendSettings::default();
    settings.helper_max_request_body_mib = u32::MAX;
    assert_eq!(settings.helper_max_request_body_bytes(), 512 * 1024 * 1024);

    settings.helper_max_request_body_mib = 0;
    assert_eq!(settings.helper_max_request_body_bytes(), 32 * 1024 * 1024);
}
