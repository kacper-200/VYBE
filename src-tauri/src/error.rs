use serde::{Serialize, Serializer};

/// Application-wide error type. Serialised to the frontend as a plain string.
#[derive(Debug)]
pub enum AppError {
    Db(rusqlite::Error),
    Tauri(tauri::Error),
    Json(serde_json::Error),
    Msg(String),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Db(e) => write!(f, "Database error: {e}"),
            AppError::Tauri(e) => write!(f, "Window error: {e}"),
            AppError::Json(e) => write!(f, "Data error: {e}"),
            AppError::Msg(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for AppError {}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Db(e)
    }
}
impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError::Tauri(e)
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Json(e)
    }
}
impl From<String> for AppError {
    fn from(e: String) -> Self {
        AppError::Msg(e)
    }
}
impl From<&str> for AppError {
    fn from(e: &str) -> Self {
        AppError::Msg(e.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// Recover the inner value of a poisoned mutex instead of panicking:
/// a panic in one handler must never take the whole player down.
pub trait LockExt<T> {
    fn lock_safe(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> LockExt<T> for std::sync::Mutex<T> {
    fn lock_safe(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|p| p.into_inner())
    }
}
