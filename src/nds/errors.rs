use thiserror::Error;

#[derive(Error, Debug)]
pub enum NDSParsingError {
    #[error("NDS ROM has no icon/title banner (banner offset is 0).")]
    NoBanner,
    #[error("Unknown Or Invalid NDS icon version. Found {0:#06x}")]
    UnknownOrInvalidNDSIconVersion(u16),
    #[error(transparent)]
    IoError(#[from] std::io::Error),
}
