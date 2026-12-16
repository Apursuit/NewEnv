use std::fmt;

#[derive(Debug)]
pub enum DevHubError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Network(String),
    HttpStatus(String),
    Checksum(String),
    SmokeCheck(String),
    Archive(String),
    InvalidRoot(String),
    NotInitialized(String),
    Unsupported(String),
    Blocked(String),
    NonEmptyDirectory(String),
    NotFound(String),
}

impl fmt::Display for DevHubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Json(err) => write!(f, "JSON error: {err}"),
            Self::Network(message) => write!(f, "network error: {message}"),
            Self::HttpStatus(message) => write!(f, "HTTP error: {message}"),
            Self::Checksum(message) => write!(f, "checksum error: {message}"),
            Self::SmokeCheck(message) => write!(f, "error: {message}"),
            Self::Archive(message) => write!(f, "archive error: {message}"),
            Self::InvalidRoot(message) => write!(f, "invalid install root: {message}"),
            Self::NotInitialized(message) => write!(f, "not initialized: {message}"),
            Self::Unsupported(message) => write!(f, "unsupported: {message}"),
            Self::Blocked(message) => write!(f, "{message}"),
            Self::NonEmptyDirectory(message) => write!(f, "directory is not empty: {message}"),
            Self::NotFound(message) => write!(f, "not found: {message}"),
        }
    }
}

impl std::error::Error for DevHubError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::InvalidRoot(_)
            | Self::NotInitialized(_)
            | Self::Unsupported(_)
            | Self::Blocked(_)
            | Self::NonEmptyDirectory(_) => None,
            Self::Network(_)
            | Self::HttpStatus(_)
            | Self::Checksum(_)
            | Self::SmokeCheck(_)
            | Self::Archive(_)
            | Self::NotFound(_) => None,
        }
    }
}

impl From<std::io::Error> for DevHubError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for DevHubError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

impl From<reqwest::Error> for DevHubError {
    fn from(value: reqwest::Error) -> Self {
        Self::Network(value.to_string())
    }
}

impl From<zip::result::ZipError> for DevHubError {
    fn from(value: zip::result::ZipError) -> Self {
        Self::Archive(value.to_string())
    }
}

pub type Result<T> = std::result::Result<T, DevHubError>;
