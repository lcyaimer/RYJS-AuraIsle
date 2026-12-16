//! Developer-only DeepSeek balance lookup.
//!
//! Compiled only with the `dev-ai-balance` Cargo feature. Normal user builds
//! omit this module entirely, along with the matching frontend chunk.
//! The API key is protected with Windows DPAPI before it is written to the
//! app data directory and is never sent back to the frontend.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::secure_store::{protect, unprotect};

const BALANCE_URL: &str = "https://api.deepseek.com/user/balance";
const KEY_FILE_NAME: &str = "deepseek-key.dat";
const ENV_KEY: &str = "DEEPSEEK_API_KEY";

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekKeyStatus {
    pub configured: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekBalance {
    pub available: bool,
    pub currency: String,
    pub total_balance: f64,
    pub granted_balance: f64,
    pub topped_up_balance: f64,
}

fn key_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(KEY_FILE_NAME))
        .map_err(|error| format!("无法确定应用数据目录：{error}"))
}

/// Accepts a pasted key with an optional `Bearer ` prefix and strips outer
/// whitespace. An empty result means "clear the stored key".
fn normalize_key(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    let without_bearer = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim();
    if without_bearer.is_empty() {
        return Ok(String::new());
    }
    if without_bearer.len() > 512 {
        return Err("API Key 过长".to_string());
    }
    if !without_bearer.is_ascii()
        || without_bearer
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("API Key 格式不正确：请不要包含空格、换行或其他多余字符".to_string());
    }
    Ok(without_bearer.to_string())
}

fn env_key() -> Option<String> {
    std::env::var(ENV_KEY)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn read_stored_key(app: &AppHandle) -> Result<Option<String>, String> {
    let path = key_path(app)?;
    if !path.exists() {
        return Ok(None);
    }
    let encrypted =
        fs::read(&path).map_err(|error| format!("读取 DeepSeek API Key 失败：{error}"))?;
    if encrypted.is_empty() {
        return Ok(None);
    }
    let plain = unprotect(&encrypted)?;
    let key = String::from_utf8(plain)
        .map_err(|_| "DeepSeek API Key 文件内容无效".to_string())?
        .trim()
        .to_string();
    if key.is_empty() {
        Ok(None)
    } else {
        Ok(Some(key))
    }
}

fn load_key(app: &AppHandle) -> Result<Option<String>, String> {
    if let Some(key) = read_stored_key(app)? {
        return Ok(Some(key));
    }
    Ok(env_key())
}

fn is_configured(app: &AppHandle) -> Result<bool, String> {
    if env_key().is_some() {
        return Ok(true);
    }
    Ok(read_stored_key(app)?.is_some())
}

#[tauri::command]
pub fn get_deepseek_key_status(app: AppHandle) -> Result<DeepSeekKeyStatus, String> {
    Ok(DeepSeekKeyStatus {
        configured: is_configured(&app)?,
    })
}

#[tauri::command]
pub fn save_deepseek_api_key(app: AppHandle, key: String) -> Result<DeepSeekKeyStatus, String> {
    let normalized = normalize_key(&key)?;
    let path = key_path(&app)?;
    if normalized.is_empty() {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("清除 DeepSeek API Key 失败：{error}")),
        }
        return Ok(DeepSeekKeyStatus {
            configured: is_configured(&app)?,
        });
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("创建配置目录失败：{error}"))?;
    }
    let encrypted = protect(normalized.as_bytes())?;
    let tmp = path.with_extension("dat.tmp");
    fs::write(&tmp, &encrypted).map_err(|error| format!("保存 DeepSeek API Key 失败：{error}"))?;
    if let Err(error) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("保存 DeepSeek API Key 失败：{error}"));
    }
    Ok(DeepSeekKeyStatus {
        configured: is_configured(&app)?,
    })
}

fn number_field(value: Option<&serde_json::Value>) -> Option<f64> {
    let parsed = match value? {
        serde_json::Value::Number(number) => number.as_f64(),
        serde_json::Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }?;
    parsed.is_finite().then_some(parsed)
}

fn parse_balance(payload: &serde_json::Value) -> Result<DeepSeekBalance, String> {
    let infos = payload
        .get("balance_infos")
        .and_then(|value| value.as_array())
        .ok_or_else(|| "DeepSeek 接口未返回余额信息".to_string())?;
    if infos.is_empty() {
        return Err("DeepSeek 接口未返回余额信息".to_string());
    }
    // Prefer the CNY wallet when DeepSeek returns more than one currency.
    let info = infos
        .iter()
        .find(|item| {
            item.get("currency")
                .and_then(|value| value.as_str())
                .is_some_and(|currency| currency.eq_ignore_ascii_case("CNY"))
        })
        .unwrap_or(&infos[0]);
    let currency = info
        .get("currency")
        .and_then(|value| value.as_str())
        .unwrap_or("CNY")
        .trim()
        .to_uppercase();
    let total_balance = number_field(info.get("total_balance"))
        .ok_or_else(|| "DeepSeek 接口返回的余额格式无效".to_string())?;
    let granted_balance = number_field(info.get("granted_balance")).unwrap_or(0.0);
    let topped_up_balance = number_field(info.get("topped_up_balance")).unwrap_or(0.0);
    let available = payload
        .get("is_available")
        .and_then(|value| value.as_bool())
        .unwrap_or(true);
    Ok(DeepSeekBalance {
        available,
        currency,
        total_balance,
        granted_balance,
        topped_up_balance,
    })
}

fn fetch_balance(key: &str) -> Result<DeepSeekBalance, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("AuraIsle-Dev/0.3.2 (Windows)")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|error| format!("无法创建网络请求：{error}"))?;
    let response = client
        .get(BALANCE_URL)
        .header("Authorization", format!("Bearer {key}"))
        .header("Accept", "application/json")
        .send()
        .map_err(|error| {
            if error.is_timeout() {
                "连接 DeepSeek 超时，请检查网络后重试".to_string()
            } else {
                format!("无法连接 DeepSeek：{error}")
            }
        })?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("DeepSeek API Key 无效或已失效".to_string());
    }
    if status.as_u16() == 429 {
        return Err("DeepSeek 请求过于频繁，请稍后再试".to_string());
    }
    if !status.is_success() {
        return Err(format!("DeepSeek 接口返回 HTTP {}", status.as_u16()));
    }
    let payload: serde_json::Value = response
        .json()
        .map_err(|error| format!("解析 DeepSeek 余额响应失败：{error}"))?;
    parse_balance(&payload)
}

#[tauri::command]
pub async fn get_deepseek_balance(app: AppHandle) -> Result<DeepSeekBalance, String> {
    let key = load_key(&app)?
        .ok_or_else(|| "未配置 DeepSeek API Key，请在 设置 → 系统 中填写".to_string())?;
    tauri::async_runtime::spawn_blocking(move || fetch_balance(&key))
        .await
        .map_err(|error| format!("查询 DeepSeek 余额失败：{error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_cny_balance_payload() {
        let payload = json!({
            "is_available": true,
            "balance_infos": [{
                "currency": "CNY",
                "total_balance": "12.34",
                "granted_balance": "2.00",
                "topped_up_balance": "10.34"
            }]
        });
        let balance = parse_balance(&payload).unwrap();
        assert_eq!(
            balance,
            DeepSeekBalance {
                available: true,
                currency: "CNY".to_string(),
                total_balance: 12.34,
                granted_balance: 2.0,
                topped_up_balance: 10.34,
            }
        );
    }

    #[test]
    fn prefers_cny_and_accepts_numeric_fields() {
        let payload = json!({
            "is_available": false,
            "balance_infos": [
                { "currency": "USD", "total_balance": 3.5 },
                { "currency": "cny", "total_balance": 0, "topped_up_balance": "0.00" }
            ]
        });
        let balance = parse_balance(&payload).unwrap();
        assert_eq!(balance.currency, "CNY");
        assert_eq!(balance.total_balance, 0.0);
        assert!(!balance.available);
    }

    #[test]
    fn rejects_empty_balance_infos() {
        let payload = json!({ "is_available": true, "balance_infos": [] });
        assert!(parse_balance(&payload).is_err());
    }

    #[test]
    fn normalizes_pasted_api_key() {
        assert_eq!(normalize_key("  sk-abc123  ").unwrap(), "sk-abc123");
        assert_eq!(normalize_key("Bearer sk-abc123").unwrap(), "sk-abc123");
        assert_eq!(normalize_key("   ").unwrap(), "");
        assert!(normalize_key("sk-abc 123").is_err());
        assert!(normalize_key("密钥").is_err());
    }
}
