use std::convert::Infallible;
use std::ffi::OsStr;
use std::path::PathBuf;

use pico_args::Arguments;

use crate::error::ThumbnailerError;

pub const MAX_THUMBNAIL_SIZE: u32 = 4096;

#[derive(Debug)]
pub enum ThumbnailerCommand {
    ShowHelp,
    ShowVersion,
    GenerateThumbnail(ThumbnailerFileParams),
}

impl TryFrom<Arguments> for ThumbnailerCommand {
    type Error = ThumbnailerError;

    fn try_from(mut args: Arguments) -> Result<Self, Self::Error> {
        if args.contains(["-h", "--help"]) {
            return Ok(Self::ShowHelp);
        }

        if args.contains(["-V", "--version"]) {
            return Ok(Self::ShowVersion);
        }

        Ok(Self::GenerateThumbnail(ThumbnailerFileParams::try_from(
            args,
        )?))
    }
}

#[derive(Debug)]
pub struct ThumbnailerFileParams {
    pub is_dry_run: bool,
    pub use_small_icon: bool,
    pub size: Option<u32>,
    pub input_file: PathBuf,
    pub output_file: Option<PathBuf>,
}

fn parse_path(value: &OsStr) -> Result<PathBuf, Infallible> {
    Ok(PathBuf::from(value))
}

impl TryFrom<Arguments> for ThumbnailerFileParams {
    type Error = ThumbnailerError;

    fn try_from(mut args: Arguments) -> Result<Self, Self::Error> {
        let is_dry_run = args.contains(["-n", "--dry-run"]);
        let use_small_icon = args.contains("--small");
        let size: Option<u32> = args.opt_value_from_str(["-s", "--size"])?;
        if let Some(s) = size
            && (s == 0 || s > MAX_THUMBNAIL_SIZE)
        {
            return Err(ThumbnailerError::InvalidThumbnailSize {
                size: s,
                max: MAX_THUMBNAIL_SIZE,
            });
        }

        let input_file = args.value_from_os_str(["-i", "--input"], parse_path)?;
        let output_file = args.opt_value_from_os_str(["-o", "--output"], parse_path)?;

        let remaining = args.finish();
        if !remaining.is_empty() {
            let extra: Vec<String> = remaining
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            return Err(ThumbnailerError::UnexpectedArguments(extra.join(" ")));
        }

        Ok(Self {
            is_dry_run,
            use_small_icon,
            size,
            input_file,
            output_file,
        })
    }
}
