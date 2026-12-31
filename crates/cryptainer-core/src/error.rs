use serde::ser::SerializeStruct;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Wrong password.")]
    WrongPassword,
    #[error("This container is damaged. Some of its data can't be read.")]
    Damaged,
    #[error("Unlock this container first.")]
    Locked,
    #[error("This container is busy. Try again when the current job finishes.")]
    Busy,
    #[error("Stopped.")]
    Stopped,
    #[error("There isn't enough free space.")]
    DiskFull,
    #[error("That item no longer exists.")]
    NotFound,
    #[error("Cryptainer is already open.")]
    AlreadyOpen,
    #[error("{0}")]
    Invalid(String),
    #[error("Could not read or write a file: {0}")]
    Io(std::io::Error),
    #[error("Could not update the container list: {0}")]
    Database(String),
}

impl Error {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::WrongPassword => "wrong_password",
            Self::Damaged => "damaged",
            Self::Locked => "locked",
            Self::Busy => "busy",
            Self::Stopped => "stopped",
            Self::DiskFull => "disk_full",
            Self::NotFound => "not_found",
            Self::AlreadyOpen => "already_open",
            Self::Invalid(_) => "invalid",
            Self::Io(_) => "io",
            Self::Database(_) => "database",
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => Self::DiskFull,
            // One of ours, passed through a reader.
            _ => e.downcast().unwrap_or_else(Self::Io),
        }
    }
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e.to_string())
    }
}

/// The interface gets a stable code to act on and a sentence to show.
impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut out = s.serialize_struct("Error", 2)?;
        out.serialize_field("code", self.code())?;
        out.serialize_field("message", &self.to_string())?;
        out.end()
    }
}
