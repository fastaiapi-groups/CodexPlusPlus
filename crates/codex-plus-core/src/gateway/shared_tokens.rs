//! 本机各 Codex++ 实例签发过的网关 token 登记表。
//!
//! 开发实例和发行版用不同的状态目录，各自生成网关 token，却共用 `~/.codex`。Codex 只在启动时读一次配置，
//! 之后另一个实例改写配置、或换了监听端口的实例，都会让正在跑的 Codex 拿着「别人」的 token
//! 打到「这边」的网关上，一直 401。每个实例把自己签发的 token 登记到共享目录，网关遇到对不上的 token
//! 时查这里，是本机 Codex++ 签发的就放行。能读到这份文件的进程同样能读到网关自己的 token，
//! 放行不降低安全性：拦的仍是浏览器页面、局域网等拿不到本机文件的来源。

use std::path::{Path, PathBuf};

use super::store::{CLIENT_TOKEN_PREFIX, token_matches};

const FILE_NAME: &str = "gateway-shared-tokens.txt";
/// 只留最近的若干把，避免反复重新生成后无限增长。
const KEEP: usize = 64;

pub fn default_path() -> PathBuf {
    crate::paths::shared_state_dir().join(FILE_NAME)
}

/// 登记 token（去重，新的在后，超出上限丢最旧的）。失败只记日志：登记不上最多是跨实例时回到 401。
pub fn register(tokens: &[String]) {
    if let Err(error) = register_in(&default_path(), tokens) {
        let _ = crate::diagnostic_log::append_diagnostic_log(
            "gateway.shared_tokens_write_failed",
            serde_json::json!({ "message": format!("{error:#}") }),
        );
    }
}

pub fn register_in(path: &Path, tokens: &[String]) -> anyhow::Result<()> {
    let mut known = read(path);
    let before = known.clone();
    for token in tokens {
        let token = token.trim();
        if !token.starts_with(CLIENT_TOKEN_PREFIX) {
            continue;
        }
        known.retain(|item| item != token);
        known.push(token.to_owned());
    }
    if known.len() > KEEP {
        known.drain(..known.len() - KEEP);
    }
    if known == before {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut text = known.join("\n");
    text.push('\n');
    crate::settings::atomic_write(path, text.as_bytes())
}

/// `provided` 是本机某个 Codex++ 给 `agent` 签发过的 token。
/// 除登记表外，也认默认状态目录里 `gateway.json` 当前给该 Agent 的 token：
/// 旧版本发行版不会登记，但它的 token 就在那里（开发实例读的是自己的状态目录，看不到它）。
pub fn is_known(agent: &str, provided: &str) -> bool {
    is_known_in(&default_path(), agent, provided)
        || default_instance_token(agent).is_some_and(|token| token_matches(&token, provided.trim()))
}

fn default_instance_token(agent: &str) -> Option<String> {
    let path = crate::paths::shared_state_dir().join("gateway.json");
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    value["bindings"][agent]["token"]
        .as_str()
        .filter(|token| token.starts_with(CLIENT_TOKEN_PREFIX))
        .map(str::to_owned)
}

pub fn is_known_in(path: &Path, agent: &str, provided: &str) -> bool {
    let provided = provided.trim();
    provided.starts_with(&format!("{CLIENT_TOKEN_PREFIX}{agent}-"))
        && read(path).iter().any(|token| token_matches(token, provided))
}

fn read(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with(CLIENT_TOKEN_PREFIX))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_from_other_instances_are_recognised_per_agent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        assert!(!is_known_in(&path, "codex", "cpx-gw-codex-aaa"));
        register_in(&path, &["cpx-gw-codex-aaa".into(), "not-a-token".into()]).unwrap();
        register_in(&path, &["cpx-gw-claude-bbb".into(), "cpx-gw-codex-aaa".into()]).unwrap();
        assert!(is_known_in(&path, "codex", "cpx-gw-codex-aaa"));
        assert!(is_known_in(&path, "claude", "cpx-gw-claude-bbb"));
        // 只认同一个 Agent 的 token，也不认没登记过的。
        assert!(!is_known_in(&path, "codex", "cpx-gw-claude-bbb"));
        assert!(!is_known_in(&path, "codex", "cpx-gw-codex-zzz"));
        assert!(!is_known_in(&path, "codex", ""));
        assert_eq!(read(&path), ["cpx-gw-claude-bbb", "cpx-gw-codex-aaa"]);
        let many: Vec<String> = (0..100).map(|i| format!("cpx-gw-codex-{i}")).collect();
        register_in(&path, &many).unwrap();
        assert_eq!(read(&path).len(), KEEP);
        assert!(is_known_in(&path, "codex", "cpx-gw-codex-99"));
        assert!(!is_known_in(&path, "codex", "cpx-gw-codex-aaa"));
    }
}
