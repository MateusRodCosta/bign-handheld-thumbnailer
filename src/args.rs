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

impl TryFrom<Arguments> for ThumbnailerFileParams {
    type Error = ThumbnailerError;

    fn try_from(mut args: Arguments) -> Result<Self, Self::Error> {
        let is_dry_run = args.contains("-n");
        let use_small_icon = args.contains("--small");
        let size: Option<u32> = args.opt_value_from_str("-s")?;
        if let Some(s) = size
            && s > MAX_THUMBNAIL_SIZE
        {
            return Err(ThumbnailerError::InvalidThumbnailSize {
                size: s,
                max: MAX_THUMBNAIL_SIZE,
            });
        }

        let mut positional = Vec::with_capacity(2);
        let mut after_double_dash = false;
        for arg in args.finish() {
            if !after_double_dash && arg == "--" {
                after_double_dash = true;
                continue;
            }
            if !after_double_dash && arg.as_encoded_bytes().starts_with(b"-") {
                return Err(ThumbnailerError::UnexpectedArguments(
                    arg.to_string_lossy().into_owned(),
                ));
            }
            positional.push(PathBuf::from(arg));
        }

        let mut iter = positional.into_iter();
        let Some(input_file) = iter.next() else {
            return Err(pico_args::Error::MissingArgument.into());
        };
        let output_file = iter.next();

        let extra: Vec<String> = iter.map(|p| p.to_string_lossy().into_owned()).collect();
        if !extra.is_empty() {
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
