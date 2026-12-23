//! 임시 폴더와 가짜 응답만 쓴다. 실제 로그인 파일 · 레지스트리 · 서버는 건드리지 않는다.

mod account_store;
mod claude;
mod claude_code;
mod panel;
mod usage;

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use time::OffsetDateTime;

/// 끝나면 지워지는 임시 폴더.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> TempDir {
        let dir = std::env::temp_dir().join("ai-account-switcher-tests").join(crate::util::new_id());
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn make(&self, name: &str) -> PathBuf {
        let dir = self.path(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}

/// 가짜 토큰으로 만든 auth.json.
pub struct Auth<'a> {
    pub email: &'a str,
    pub account_id: &'a str,
    pub refresh: &'a str,
    pub plan: &'a str,
    pub access_expiry: Option<OffsetDateTime>,
}

pub fn auth<'a>(email: &'a str, account_id: &'a str) -> Auth<'a> {
    Auth { email, account_id, refresh: "refresh-1", plan: "plus", access_expiry: None }
}

impl Auth<'_> {
    pub fn bytes(&self) -> Vec<u8> {
        let encode = |text: String| URL_SAFE_NO_PAD.encode(text);
        let header = encode(json!({ "alg": "none" }).to_string());
        let payload = json!({
            "email": self.email,
            "sub": format!("auth0|{}", self.email),
            "https://api.openai.com/auth": {
                "chatgpt_plan_type": self.plan,
                "chatgpt_user_id": format!("user-{}", self.email),
                "chatgpt_account_id": self.account_id,
            },
        });

        // 기한을 주면 access token 도 exp 를 가진 JWT 모양으로 만든다
        let access = match self.access_expiry {
            Some(at) => {
                format!("{header}.{}.access-{}", encode(json!({ "exp": at.unix_timestamp() }).to_string()), self.email)
            }
            None => format!("access-{}", self.email),
        };
        json!({
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {
                "id_token": format!("{header}.{}.signature", encode(payload.to_string())),
                "access_token": access,
                "refresh_token": self.refresh,
                "account_id": self.account_id,
            },
            "last_refresh": "2026-01-01T00:00:00Z",
        })
        .to_string()
        .into_bytes()
    }
}
