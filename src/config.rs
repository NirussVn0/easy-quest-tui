//! Configuration loading.
//!
//! Supported sources (in priority order):
//! 1. `tokens.txt` — one token per line, optionally `token|proxy`.
//!    `proxies.txt` next to it provides proxies line-by-line.
//! 2. Environment variables: `TOKEN_1`/`PROXY_1`, … (up to 100),
//!    `TOKENS`/`PROXIES` comma-separated lists, legacy `TOKEN`/`PROXY`.
//!
//! Extra settings:
//! - `CONCURRENCY`
//! - `REQUEST_TIMEOUT_SECONDS`
//! - `GATEWAY_TIMEOUT_SECONDS`
//! - `QUEST_TIMEOUT_MINUTES`
//! - `TOKENS_FILE`

pub mod constants;
pub mod quest_db;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// One Discord account with optional proxy.
#[derive(Debug, Clone)]
pub struct AccountConfig {
    pub token: String,
    pub proxy: Option<String>,
}

/// Application configuration.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub accounts: Vec<AccountConfig>,
    pub concurrency: usize,
    pub request_timeout: std::time::Duration,
    pub gateway_timeout: std::time::Duration,
    pub quest_timeout: std::time::Duration,
    pub tokens_file: PathBuf,
}

/// Parse one line: `token` or `token|proxy`.
fn parse_token_line(line: &str) -> Option<(String, Option<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if let Some((token, proxy)) = line.split_once('|') {
        let token = token.trim();
        let proxy = proxy.trim();
        if token.is_empty() {
            return None;
        }
        return Some((
            token.to_string(),
            (!proxy.is_empty()).then(|| proxy.to_string()),
        ));
    }
    Some((line.to_string(), None))
}

/// Load tokens from a file, matching `proxies.txt` in the same directory.
fn load_tokens_from_file(file_path: &Path) -> Vec<AccountConfig> {
    let Ok(content) = std::fs::read_to_string(file_path) else {
        return Vec::new();
    };
    let proxies = load_proxies_from_file(&file_path.with_file_name("proxies.txt"));

    content
        .lines()
        .filter_map(parse_token_line)
        .enumerate()
        .map(|(index, (token, inline_proxy))| AccountConfig {
            token,
            proxy: inline_proxy.or_else(|| proxies.get(index).cloned()),
        })
        .collect()
}

fn load_proxies_from_file(file_path: &Path) -> Vec<String> {
    let Ok(content) = std::fs::read_to_string(file_path) else {
        return Vec::new();
    };
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Load accounts from environment variables, mirroring the JS precedence.
fn load_accounts_from_env(env: &[(String, String)]) -> Vec<AccountConfig> {
    fn get<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
        env.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.trim().is_empty())
    }

    let mut accounts = Vec::new();

    // TOKEN_1/PROXY_1 … TOKEN_100/PROXY_100
    for i in 1..=100u32 {
        let token_key = format!("TOKEN_{i}");
        match get(env, &token_key) {
            Some(token) => {
                let proxy = get(env, &format!("PROXY_{i}"))
                    .map(str::trim)
                    .map(str::to_string);
                accounts.push(AccountConfig {
                    token: token.trim().to_string(),
                    proxy,
                });
            }
            None => break,
        }
    }

    // TOKENS=token1,token2 + PROXIES=proxy1,proxy2
    if accounts.is_empty() {
        if let Some(tokens) = get(env, "TOKENS") {
            let tokens: Vec<String> = tokens
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let proxies: Vec<String> = get(env, "PROXIES")
                .map(|p| {
                    p.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            for (i, token) in tokens.into_iter().enumerate() {
                accounts.push(AccountConfig {
                    token,
                    proxy: proxies.get(i).cloned(),
                });
            }
        }
    }

    // Legacy single TOKEN/PROXY
    if accounts.is_empty() {
        if let Some(token) = get(env, "TOKEN") {
            let proxy = get(env, "PROXY").map(str::trim).map(str::to_string);
            accounts.push(AccountConfig {
                token: token.trim().to_string(),
                proxy,
            });
        }
    }

    accounts
}

/// Read the `.env` file (KEY=VALUE lines, `#` comments) if present.
fn load_dotenv(cwd: &Path) -> Vec<(String, String)> {
    let path = cwd.join(".env");
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    content
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            // Strip optional `export ` prefix.
            let line = line.strip_prefix("export ").unwrap_or(line);
            let (key, value) = line.split_once('=')?;
            Some((key.trim().to_string(), value.trim().to_string()))
        })
        .collect()
}

/// Assemble the full configuration from files and environment.
pub fn read_config() -> Result<AppConfig> {
    let cwd = std::env::current_dir().context("failed to determine working directory")?;

    let file_env = load_dotenv(&cwd);
    let process_env: Vec<(String, String)> = std::env::vars().collect();

    // Process env wins over .env (matches Node dotenv semantics).
    let mut env = process_env.clone();
    for (k, v) in file_env {
        if !env.iter().any(|(ek, _)| ek == &k) {
            env.push((k, v));
        }
    }

    let tokens_file = env
        .iter()
        .find(|(k, _)| k == "TOKENS_FILE")
        .map(|(_, v)| PathBuf::from(v))
        .unwrap_or_else(|| cwd.join("tokens.txt"));

    let accounts_from_file = load_tokens_from_file(&tokens_file);
    let accounts_from_env = load_accounts_from_env(&env);

    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for acc in accounts_from_file.into_iter().chain(accounts_from_env) {
        if seen.insert(acc.token.clone()) {
            unique.push(acc);
        }
    }

    anyhow::ensure!(
        !unique.is_empty(),
        "❌ No accounts found.\n  Add accounts via:\n    \
         1. tokens.txt (one per line, optionally with |proxy)\n    \
         2. proxies.txt containing proxies corresponding to tokens.txt lines\n    \
         3. TOKEN_1=..., PROXY_1=... in .env\n    \
         4. TOKENS=token1,token2 and PROXIES=proxy1,proxy2 in .env\n    \
         5. TOKEN=..., PROXY=... in .env"
    );

    let parse_num = |key: &str, default: u64| -> u64 {
        env.iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.trim().parse().ok())
            .unwrap_or(default)
    };

    let concurrency = parse_num("CONCURRENCY", 3).clamp(1, 10) as usize;
    let request_timeout =
        std::time::Duration::from_secs(parse_num("REQUEST_TIMEOUT_SECONDS", 30).clamp(5, 300));
    let gateway_timeout =
        std::time::Duration::from_secs(parse_num("GATEWAY_TIMEOUT_SECONDS", 90).clamp(30, 300));
    let quest_timeout =
        std::time::Duration::from_secs(parse_num("QUEST_TIMEOUT_MINUTES", 30).clamp(1, 180) * 60);

    Ok(AppConfig {
        accounts: unique,
        concurrency,
        request_timeout,
        gateway_timeout,
        quest_timeout,
        tokens_file,
    })
}

/// Append an account (token, optional proxy) to the tokens file.
pub fn save_account(file_path: &Path, token: &str, proxy: Option<&str>) -> Result<()> {
    let mut line = token.trim().to_string();
    if let Some(proxy) = proxy.map(str::trim).filter(|p| !p.is_empty()) {
        line.push('|');
        line.push_str(proxy);
    }
    line.push('\n');

    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file_path)
        .with_context(|| format!("failed to open {}", file_path.display()))?;
    f.write_all(line.as_bytes())
        .with_context(|| format!("failed to append to {}", file_path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn parse_token_line_variants() {
        assert_eq!(parse_token_line("  abc  "), Some(("abc".into(), None)));
        assert_eq!(
            parse_token_line("abc|http://u:p@h:1"),
            Some(("abc".into(), Some("http://u:p@h:1".into())))
        );
        assert_eq!(parse_token_line("# comment"), None);
        assert_eq!(parse_token_line(""), None);
        assert_eq!(parse_token_line("  |proxy"), None);
        assert_eq!(parse_token_line("abc|"), Some(("abc".into(), None)));
    }

    #[test]
    fn load_tokens_from_file_with_proxies() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("tokens.txt"),
            "a\nb|socks5://localhost:1080\n#c\n",
        )
        .unwrap();
        fs::write(dir.path().join("proxies.txt"), "http://p1:1\nhttp://p2:2\n").unwrap();
        let accounts = load_tokens_from_file(&dir.path().join("tokens.txt"));
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].token, "a");
        assert_eq!(accounts[0].proxy.as_deref(), Some("http://p1:1"));
        assert_eq!(accounts[1].token, "b");
        assert_eq!(
            accounts[1].proxy.as_deref(),
            Some("socks5://localhost:1080")
        );
    }

    #[test]
    fn load_accounts_from_env_precedence() {
        let env = vec![
            ("TOKEN_1".into(), "t1".into()),
            ("PROXY_1".into(), "p1".into()),
            ("TOKEN_2".into(), "t2".into()),
        ];
        let accounts = load_accounts_from_env(&env);
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].proxy.as_deref(), Some("p1"));
        assert_eq!(accounts[1].proxy, None);

        let env = vec![
            ("TOKENS".into(), "a, b".into()),
            ("PROXIES".into(), "px".into()),
        ];
        let accounts = load_accounts_from_env(&env);
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].proxy.as_deref(), Some("px"));
        assert_eq!(accounts[1].proxy, None);

        let env = vec![
            ("TOKEN".into(), "legacy".into()),
            ("PROXY".into(), "px".into()),
        ];
        let accounts = load_accounts_from_env(&env);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].token, "legacy");
    }

    #[test]
    fn save_account_appends() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("tokens.txt");
        save_account(&path, "tok1", None).unwrap();
        save_account(&path, "tok2", Some("socks5://h:1")).unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, "tok1\ntok2|socks5://h:1\n");
    }

    #[test]
    fn read_config_errors_without_accounts() {
        // No tokens in env; make sure error message is helpful.
        let orig = std::env::current_dir().unwrap();
        let dir = tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        // Ensure the temp dir has no .env/tokens.txt.
        let result = read_config();
        std::env::set_current_dir(&orig).unwrap();
        let err = result.unwrap_err();
        assert!(err.to_string().contains("No accounts found"));
    }
}
