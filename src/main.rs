mod args;
mod error;
mod n3ds;
mod nds;
mod utils;

use std::fs::File;
use std::hint::black_box;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::ExitCode;

use image::{
    ImageFormat, RgbImage, RgbaImage,
    imageops::{self, FilterType},
};
use pico_args::Arguments;

use crate::args::{MAX_THUMBNAIL_SIZE, ThumbnailerCommand, ThumbnailerFileParams};
use crate::error::ThumbnailerError;
use crate::utils::{RomFormat, get_rom_format};

use crate::n3ds::structures::{SMDH_SMALL_ICON_DIMENSION, SMDHIcon, SMDHIconSize};
use crate::nds::extract_nds_banner;

enum IconImage {
    Rgb(RgbImage),
    Rgba(RgbaImage),
}

impl IconImage {
    fn width(&self) -> u32 {
        match self {
            Self::Rgb(img) => img.width(),
            Self::Rgba(img) => img.width(),
        }
    }

    fn resize(self, target_size: Option<u32>, format: RomFormat) -> Self {
        let Some(size) = target_size else {
            return self;
        };

        let width = self.width(); // Icons are always square (24x24, 32x32, or 48x48)
        if size == width {
            return self;
        }

        // MRC: Please excuse the use of AI here, previously I was always using Lanczos3 when resizing the icons
        // Since it didn't turn out as good and since it may have been using too musch CPU for not enough benefit,
        // I asked Gemini to determine the best way to resize the game icons by making the best usage of the available filters
        // Assume this would be better than anything I could so myself even if the AI output is flawed
        let filter = match (format, size) {
            // NDS is 32x32 pixel art with 1-bit alpha: always use Nearest on integer multiples (64, 128, 256)
            (RomFormat::Nds, s) if s > width && s % width == 0 => FilterType::Nearest,
            // Any format at exact 2x size (e.g., 24->48, 32->64, or 48->96): Nearest keeps crisp edges
            (_, s) if s == width * 2 => FilterType::Nearest,
            // Small non-integer scale (up to 2x) or downscaling: simple bilinear filter
            (_, s) if s <= width * 2 => FilterType::Triangle,
            // Large scale (> 2x, e.g., 48->128 or 48->256): Bicubic preserves quality without Lanczos ringing
            _ => FilterType::CatmullRom,
        };

        match self {
            Self::Rgb(img) => Self::Rgb(imageops::resize(&img, size, size, filter)),
            Self::Rgba(img) => Self::Rgba(imageops::resize(&img, size, size, filter)),
        }
    }

    fn save_png(&self, output: &Path) -> Result<(), ThumbnailerError> {
        match self {
            Self::Rgb(img) => img.save_with_format(output, ImageFormat::Png)?,
            Self::Rgba(img) => img.save_with_format(output, ImageFormat::Png)?,
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    let args = Arguments::from_env();

    if let Err(e) = ThumbnailerCommand::try_from(args).and_then(bign_handheld_thumbnailer) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn bign_handheld_thumbnailer(cmd: ThumbnailerCommand) -> Result<(), ThumbnailerError> {
    match cmd {
        ThumbnailerCommand::ShowHelp => show_help(),
        ThumbnailerCommand::ShowVersion => show_version(),
        ThumbnailerCommand::GenerateThumbnail(file_params) => generate_thumbnail(file_params),
    }
}

fn show_help() -> Result<(), ThumbnailerError> {
    const NAME: &str = env!("CARGO_PKG_NAME");
    const VERSION: &str = env!("CARGO_PKG_VERSION");

    println!(
        "{NAME} v{VERSION}\n\
         Usage: {NAME} -i <INPUT_FILE> [OPTIONS]\n\n\
         Options:\n  \
           -i, --input <FILE>   Input ROM or homebrew file\n  \
           -o, --output <FILE>  Output PNG file\n  \
           -s, --size <SIZE>    Target square thumbnail size in pixels (1-{MAX_THUMBNAIL_SIZE})\n  \
               --small          Extract the 24x24 small icon instead of 48x48 (3DS only)\n  \
           -n, --dry-run        Dry run (extract icon without resizing or saving)\n  \
           -h, --help           Show this help message\n  \
           -V, --version        Show version information"
    );
    Ok(())
}

fn show_version() -> Result<(), ThumbnailerError> {
    const NAME: &str = env!("CARGO_PKG_NAME");
    const VERSION: &str = env!("CARGO_PKG_VERSION");

    println!("{NAME} v{VERSION}");
    Ok(())
}

fn generate_thumbnail(file_params: ThumbnailerFileParams) -> Result<(), ThumbnailerError> {
    if file_params.is_dry_run {
        eprintln!("Dry run mode, extracted icon will not be saved to a file!");
    }

    let path = file_params.input_file.as_path();

    let mut input = File::open(path)?;

    let mut header_bytes = [0u8; 512];
    if let Err(err) = input.read_exact(&mut header_bytes) {
        if err.kind() == ErrorKind::UnexpectedEof {
            return Err(ThumbnailerError::RomFormatDetectionFailure);
        }
        return Err(err.into());
    }

    let rom_format = get_rom_format(path, &header_bytes)?;
    let n3ds_icon_size = if file_params.use_small_icon
        || matches!(file_params.size, Some(1..=SMDH_SMALL_ICON_DIMENSION))
    {
        SMDHIconSize::Small
    } else {
        SMDHIconSize::Large
    };

    let img = match rom_format {
        RomFormat::Nds => IconImage::Rgba(extract_nds_banner(&mut input, &header_bytes)?.icon),
        RomFormat::N3dsCia => {
            IconImage::Rgb(SMDHIcon::from_cia(&mut input, &header_bytes, n3ds_icon_size)?.icon)
        }
        RomFormat::N3dsSmdh => IconImage::Rgb(
            SMDHIcon::from_smdh_with_header(&mut input, &header_bytes, n3ds_icon_size)?.icon,
        ),
        RomFormat::N3ds3dsx => {
            IconImage::Rgb(SMDHIcon::from_n3dsx(&mut input, &header_bytes, n3ds_icon_size)?.icon)
        }
        RomFormat::N3dsCxi => IconImage::Rgb(
            SMDHIcon::from_cxi_with_header(&mut input, &header_bytes, n3ds_icon_size)?.icon,
        ),
        RomFormat::N3dsCci => {
            IconImage::Rgb(SMDHIcon::from_cci(&mut input, &header_bytes, n3ds_icon_size)?.icon)
        }
    };

    // Whether to skip resizing and saving file
    if file_params.is_dry_run {
        black_box(&img);
        return Ok(());
    }
    let Some(output) = file_params.output_file.as_deref() else {
        eprintln!("No output path, not saving any icon.");
        return Ok(());
    };

    let img = img.resize(file_params.size, rom_format);
    img.save_png(output)
}
