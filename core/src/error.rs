use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    Unsupported,
    Encrypted,
    Malformed(String),
    Io(io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unsupported => f.write_str("unsupported file type"),
            Error::Encrypted => f.write_str("file is encrypted"),
            Error::Malformed(msg) => write!(f, "can't read file: {msg}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<img_parts::Error> for Error {
    fn from(e: img_parts::Error) -> Self {
        Error::Malformed(e.to_string())
    }
}

impl From<lopdf::Error> for Error {
    fn from(e: lopdf::Error) -> Self {
        Error::Malformed(e.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Malformed(e.to_string())
    }
}
