//! Codex · Claude 앱이 쓰는 것과 같은 주소에 사용량을 묻는다. 토큰은 그 서비스의 주소 밖으로 나가지 않는다.
//! Windows 의 WinHTTP 를 써서 시스템의 프록시 설정과 인증서를 따른다.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::Networking::WinHttp::*;

use crate::auth_file::BearerToken;
use crate::util::{from_wide, wide};

const CODEX_HOST: &str = "chatgpt.com";
const CODEX_USAGE: &str = "/backend-api/wham/usage";
const CLAUDE_HOST: &str = "api.anthropic.com";
const CLAUDE_USAGE: &str = "/api/oauth/usage";
const CLAUDE_PROFILE: &str = "/api/oauth/profile";
const CLAUDE_BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");

const USER_AGENT: &str = "AIAccountSwitcher/1.0";
const TIMEOUT_MS: i32 = 15_000;

// 사용량 응답은 몇 KB 다. 이보다 크면 다른 응답으로 보고 버린다.
const MAX_BODY: usize = 4 * 1024 * 1024;

/// 조회 응답. status 0 은 서버에 닿지 못했다는 뜻이다.
#[derive(Clone, Default)]
pub struct Response {
    pub status: u32,
    pub body: Option<Vec<u8>>,
    pub retry_after: Option<Duration>,
}

pub fn fetch_codex(bearer: &BearerToken) -> Response {
    let account = bearer.account_id.as_deref().filter(|id| !id.is_empty());
    get(CODEX_HOST, CODEX_USAGE, bearer, account.map(|id| ("chatgpt-account-id", id)))
}

pub fn fetch_claude(bearer: &BearerToken) -> Response {
    get(CLAUDE_HOST, CLAUDE_USAGE, bearer, Some(CLAUDE_BETA))
}

/// 토큰이 누구 것인지(이메일 · 요금제) 묻는다.
pub fn fetch_claude_profile(bearer: &BearerToken) -> Response {
    get(CLAUDE_HOST, CLAUDE_PROFILE, bearer, Some(CLAUDE_BETA))
}

struct Handle(*mut c_void);

// WinHTTP 의 세션 핸들은 여러 스레드가 함께 써도 된다
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Handle {
    fn new(raw: *mut c_void) -> Option<Handle> {
        (!raw.is_null()).then_some(Handle(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn session() -> Option<&'static Handle> {
    static SESSION: OnceLock<Option<Handle>> = OnceLock::new();
    SESSION
        .get_or_init(|| unsafe {
            let agent = wide(USER_AGENT);
            let session =
                Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
            WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
            Some(session)
        })
        .as_ref()
}

fn get(host: &str, path: &str, bearer: &BearerToken, extra: Option<(&str, &str)>) -> Response {
    // 줄바꿈이 섞인 값을 그대로 실으면 머리글이 하나 더 생긴다
    let safe = |value: &str| value.bytes().all(|b| (0x20..0x7F).contains(&b));
    if !safe(&bearer.token) || !extra.is_none_or(|(_, value)| safe(value)) {
        return Response::default();
    }

    let mut headers = format!("Authorization: Bearer {}\r\n", bearer.token);
    if let Some((name, value)) = extra {
        headers += &format!("{name}: {value}\r\n");
    }
    unsafe { send(host, path, &headers) }.unwrap_or_default()
}

unsafe fn send(host: &str, path: &str, headers: &str) -> Option<Response> {
    unsafe {
        // #01. 다른 주소로 넘기는 응답을 따라가지 않는다. 토큰이 다른 곳에 실리지 않게 한다.
        let host = wide(host);
        let connection = Handle::new(WinHttpConnect(session()?.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let (verb, path) = (wide("GET"), wide(path));
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let disable: u32 = WINHTTP_DISABLE_REDIRECTS;
        if WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, &raw const disable as _, 4) == 0 {
            return None;
        }

        // #02. 보내고 답을 받는다
        let headers = wide(headers);
        if WinHttpSendRequest(request.0, headers.as_ptr(), headers.len() as u32 - 1, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return None;
        }

        let mut status = 0u32;
        let mut size = 4u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &raw mut status as _,
            &mut size,
            null_mut(),
        ) == 0
        {
            return None;
        }

        // 날짜로 적은 Retry-After 는 쓰지 않는다
        let mut text = [0u16; 64];
        let mut size = size_of_val(&text) as u32;
        let found = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_RETRY_AFTER,
            null(),
            text.as_mut_ptr() as _,
            &mut size,
            null_mut(),
        ) != 0;
        let retry_after = found.then(|| from_wide(&text).trim().parse::<u32>().ok()).flatten();

        // #03. 본문을 끝까지 읽는다
        let mut body = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let mut read = 0;
            if WinHttpReadData(request.0, chunk.as_mut_ptr() as _, chunk.len() as u32, &mut read) == 0
                || body.len() > MAX_BODY
            {
                return None;
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
        Some(Response { status, body: Some(body), retry_after: retry_after.map(|s| Duration::from_secs(s.into())) })
    }
}
