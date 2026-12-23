//! Codex 의 auth.json 을 읽어 어느 계정의 로그인인지 가려낸다.

use base64::Engine;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde_json::Value;
use time::OffsetDateTime;

use crate::util::sha256_hex;

// id_token 안에서 ChatGPT 계정 정보를 담는 claim 이름
const AUTH_CLAIM: &str = "https://api.openai.com/auth";

// API 키 계정을 구분하는 해시 길이(16진수 글자 수)
const KEY_HASH_LENGTH: usize = 16;

// 화면에 보여 주는 API 키 끝자리 수
const KEY_TAIL_LENGTH: usize = 4;

const JWT_BASE64: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// auth.json 에서 읽어 낸 계정 식별 정보. 토큰 값은 담지 않는다.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthInfo {
    pub identity: String,
    pub label: String,
    pub email: Option<String>,
    pub plan: Option<String>,
}

/// 사용량 조회에 싣는 토큰. 로그와 화면에 내보내지 않는다. 실수로 찍히지 않게 Debug 를 두지 않는다.
#[derive(Clone)]
pub struct BearerToken {
    pub token: String,
    pub account_id: Option<String>,
    pub expires_at: Option<OffsetDateTime>,
}

impl BearerToken {
    pub fn is_expired(&self, now: OffsetDateTime) -> bool {
        self.expires_at.is_some_and(|at| at <= now)
    }
}

/// 계정을 알아낼 수 없으면 None.
pub fn parse(json: &[u8]) -> Option<AuthInfo> {
    let root: Value = serde_json::from_slice(json).ok()?;

    // #01. ChatGPT 로그인
    if let Some(info) = root.get("tokens").filter(|t| t.is_object()).and_then(from_tokens) {
        return Some(info);
    }

    // #02. API 키 로그인
    let key = text(&root, "OPENAI_API_KEY").filter(|k| !k.trim().is_empty())?;
    let hash = sha256_hex(key.as_bytes()).to_uppercase();
    let chars: Vec<char> = key.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(KEY_TAIL_LENGTH)..].iter().collect();
    Some(AuthInfo {
        identity: format!("apikey:{}", &hash[..KEY_HASH_LENGTH]),
        label: format!("API 키 …{tail}"),
        email: None,
        plan: Some("api key".into()),
    })
}

/// 사용량 조회에 쓸 access token 을 꺼낸다. API 키 로그인이면 None.
pub fn read_bearer(json: &[u8]) -> Option<BearerToken> {
    let root: Value = serde_json::from_slice(json).ok()?;
    let tokens = root.get("tokens")?;
    let token = text(tokens, "access_token").filter(|t| !t.is_empty())?;
    Some(BearerToken { expires_at: read_expiry(&token), account_id: text(tokens, "account_id"), token })
}

// access token 의 exp claim. JWT 가 아니거나 못 읽으면 None 이고, 그때는 서버 응답으로 판단한다.
fn read_expiry(jwt: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp(jwt_payload(jwt)?.get("exp")?.as_i64()?).ok()
}

fn from_tokens(tokens: &Value) -> Option<AuthInfo> {
    let mut account_id = text(tokens, "account_id");
    let (mut email, mut plan, mut user_id) = (None, None, None);

    // #01. id_token 의 payload 에서 이메일 · 요금제 · 사용자 ID 를 읽는다. 못 읽어도 account_id 만으로 구분한다.
    if let Some(payload) = text(tokens, "id_token").and_then(|t| jwt_payload(&t)) {
        email = text(&payload, "email");
        user_id = text(&payload, "sub");
        if let Some(auth) = payload.get(AUTH_CLAIM) {
            plan = text(auth, "chatgpt_plan_type");
            user_id = text(auth, "chatgpt_user_id").or(user_id);
            account_id = account_id.or_else(|| text(auth, "chatgpt_account_id"));
        }
    }

    // #02. 같은 사람의 개인 · 팀 작업 공간은 account_id 로 갈린다
    let who = user_id.or_else(|| email.clone());
    let label = email.clone().or_else(|| account_id.clone()).or_else(|| who.clone())?;
    let identity = format!("chatgpt:{}:{}", who.unwrap_or_default().to_lowercase(), account_id.unwrap_or_default());
    Some(AuthInfo { identity, label, email, plan })
}

fn jwt_payload(jwt: &str) -> Option<Value> {
    let bytes = JWT_BASE64.decode(jwt.split('.').nth(1)?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// 값이 문자열이 아니거나 항목이 없으면 None.
pub fn text(obj: &Value, name: &str) -> Option<String> {
    obj.get(name)?.as_str().map(str::to_owned)
}
