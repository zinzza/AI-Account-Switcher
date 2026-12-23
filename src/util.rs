//! 파일 · 시각 · 잠금 등 여러 곳에서 쓰는 작은 도구.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::SystemTime;

use sha2::{Digest, Sha256};
use time::{OffsetDateTime, UtcOffset};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData, SHGetKnownFolderPath,
};
use windows_sys::core::GUID;

use crate::error::{Error, Result};

const FILE_SHARE_READ: u32 = 1;

// ───────────── 글 ─────────────

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

pub fn contains_ignore_case(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

pub fn non_empty(text: Option<String>) -> Option<String> {
    text.filter(|t| !t.is_empty())
}

/// 첫 글자를 대문자로 바꾼다.
pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// 계정 이름의 첫 글자. 아이콘과 카드에 그린다.
pub fn first_letter(name: &str) -> String {
    name.trim().chars().next().map_or("?".into(), |c| c.to_uppercase().collect())
}

/// SHA-256 을 소문자 16진수로 적는다.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// 계정 목록에 적는 식별자. 추측할 수 없을 필요는 없고 겹치지만 않으면 된다.
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let part = || {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_i128(OffsetDateTime::now_utc().unix_timestamp_nanos());
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

// ───────────── 시각 ─────────────

pub fn to_local(at: OffsetDateTime) -> OffsetDateTime {
    at.to_offset(UtcOffset::local_offset_at(at).unwrap_or(UtcOffset::UTC))
}

/// 지금. 옛 버전이 읽을 수 있는 자릿수(100ns)까지만 담는다.
pub fn now() -> OffsetDateTime {
    let at = OffsetDateTime::now_utc();
    to_local(at.replace_nanosecond(at.nanosecond() / 100 * 100).unwrap_or(at))
}

pub fn from_unix_ms(ms: i64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000).ok()
}

pub fn format_log_time(at: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

/// 파일 이름에 쓰는 시각. 이름순이 곧 시간순이다.
pub fn format_file_time(at: OffsetDateTime) -> String {
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.millisecond()
    )
}

// ───────────── 파일 ─────────────

/// 파일이 바뀌었는지 가리는 값. 파일이 없으면 None.
pub type FileStamp = Option<(SystemTime, u64)>;

pub fn file_stamp(path: &Path) -> Result<FileStamp> {
    match fs::metadata(path) {
        Ok(m) if m.is_file() => Ok(Some((m.modified().map_err(Error::io(path))?, m.len()))),
        Ok(_) => Ok(None),
        Err(e) if is_missing(&e) => Ok(None),
        Err(e) => Err(Error::io(path)(e)),
    }
}

fn is_missing(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

fn read_all(mut file: File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// 다른 프로그램이 쓰는 중이어도 읽는다. 없으면 None, 잠겨서 못 읽으면 오류다.
pub fn read_shared(path: &Path) -> Result<Option<Vec<u8>>> {
    match File::open(path).and_then(read_all) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if is_missing(&e) => Ok(None),
        Err(e) => Err(Error::io(path)(e)),
    }
}

/// 다른 프로그램이 쓰려고 열어 둔 파일이면 오류다. 없으면 None.
pub fn read_settled(path: &Path) -> Result<Option<Vec<u8>>> {
    match OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).and_then(read_all) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if is_missing(&e) => Ok(None),
        Err(e) => Err(Error::io(path)(e)),
    }
}

/// 있어야 하는 파일을 읽는다.
pub fn read_required(path: &Path) -> Result<Vec<u8>> {
    read_settled(path)?.ok_or_else(|| Error::io(path)(io::ErrorKind::NotFound.into()))
}

pub fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if !is_missing(&e) => Err(Error::io(path)(e)),
        _ => Ok(()),
    }
}

pub fn create_parent(path: &Path) -> Result<()> {
    match path.parent() {
        Some(dir) => fs::create_dir_all(dir).map_err(Error::io(dir)),
        None => Ok(()),
    }
}

pub fn temp_name(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".switcher-tmp");
    name.into()
}

/// 임시 파일에 다 쓴 뒤 이름을 바꿔, 쓰다 만 파일이 남지 않게 한다.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    create_parent(path)?;
    let temp = temp_name(path);
    fs::write(&temp, bytes).map_err(Error::io(&temp))?;
    fs::rename(&temp, path).map_err(Error::io(path))
}

/// parent 바로 아래의 폴더들.
pub fn sub_dirs(parent: &Path) -> Vec<PathBuf> {
    fs::read_dir(parent).map(|dir| dir.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

fn known_folder(id: &GUID) -> PathBuf {
    unsafe {
        let mut raw = null_mut();
        let ok = SHGetKnownFolderPath(id, 0, null_mut(), &mut raw) >= 0;
        let path = if ok && !raw.is_null() {
            let len = (0..).take_while(|i| *raw.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(raw, len)).into()
        } else {
            PathBuf::new()
        };
        CoTaskMemFree(raw as _);
        path
    }
}

pub fn profile_dir() -> PathBuf {
    known_folder(&FOLDERID_Profile)
}

pub fn local_app_data() -> PathBuf {
    known_folder(&FOLDERID_LocalAppData)
}

pub fn roaming_app_data() -> PathBuf {
    known_folder(&FOLDERID_RoamingAppData)
}

/// 비어 있지 않은 환경 변수.
pub fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.to_string_lossy().trim().is_empty()).map(PathBuf::from)
}

// ───────────── Windows 사용자 계정으로 잠그기(DPAPI) ─────────────

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
}

fn dpapi(lock: bool, bytes: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    let input = blob(bytes);
    let mix = blob(entropy);
    let mix_ptr = if entropy.is_empty() { null() } else { &raw const mix };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        let ok = if lock {
            CryptProtectData(&input, null(), mix_ptr, null(), null(), flags, &mut output)
        } else {
            CryptUnprotectData(&input, null_mut(), mix_ptr, null(), null(), flags, &mut output)
        };
        if ok == 0 {
            return Err(Error::Crypto(format!("Windows 사용자 계정의 잠금 처리 실패: {}", io::Error::last_os_error())));
        }

        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        Ok(result)
    }
}

pub fn protect(plain: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    dpapi(true, plain, entropy)
}

pub fn unprotect(locked: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    dpapi(false, locked, entropy)
}
