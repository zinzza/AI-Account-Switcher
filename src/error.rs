use std::fmt;
use std::io;
use std::path::Path;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// 사용자에게 그대로 보여 주는 까닭.
    Refused(String),
    /// 전환을 그만둔 경우. Claude 의 파일은 바꾸지 않았거나, 되돌리면 안 되는 상태다.
    Abort(String),
    /// 전환이 실패했고 파일을 되돌리지도 못한 경우. Claude 를 다시 켜면 안 된다.
    Broken(String),
    Io(String, io::Error),
    Json(String),
    Crypto(String),
}

impl Error {
    pub fn refused(text: impl Into<String>) -> Self {
        Error::Refused(text.into())
    }

    /// 파일 이름을 붙인 입출력 오류로 바꾼다.
    pub fn io(path: &Path) -> impl FnOnce(io::Error) -> Error {
        let path = path.display().to_string();
        move |e| Error::Io(path, e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Refused(text) | Error::Abort(text) | Error::Broken(text) | Error::Crypto(text) => f.write_str(text),
            Error::Io(path, e) => write!(f, "{e}\n{path}"),
            Error::Json(text) => write!(f, "JSON 을 읽지 못했습니다: {text}"),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e.to_string())
    }
}
