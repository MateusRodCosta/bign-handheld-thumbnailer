pub mod errors;
mod structures;

use crate::utils::rgb888::{Bgr555, Rgb888};

use self::errors::NDSParsingError;
use image::RgbaImage;
use std::io::{Read, Seek, SeekFrom};
use structures::{NDSBannerDetails, NDSIconVersion, PaletteColor};

/*
 * Consider the following links for more info about the .nds file structure:
 *
 * NDS header: https://problemkaputt.de/gbatek.htm#dscartridgeheader
 * NDS banner: https://problemkaputt.de/gbatek.htm#dscartridgeicontitle
 *
 * Do note that while animated icons might be available if the version of the icon
 * matches the NDSIconVersion::DSi version, the static icon will be used instead
 * as the thumbnailer specification doesn't support animations.
 */

pub fn extract_nds_banner<T: Read + Seek>(
    f: &mut T,
    header: &[u8; 512],
) -> Result<NDSBannerDetails, NDSParsingError> {
    // Per https://problemkaputt.de/gbatek.htm#dscartridgeheader and #dscartridgeicontitle:
    // Header 0x068 (4B LE) is the Icon/Title banner offset (0 = no banner).
    // Banner starts with version at 0x000 (2B LE), 32x32 4bpp icon bitmap at 0x020 (0x200B),
    // and 16-color BGR555 palette at 0x220 (0x20B).
    const NDS_HEADER_BANNER_OFFSET_OFFSET: usize = 0x068;
    const NDS_BANNER_SIZE: usize = 0x240;

    let banner_offset = u32::from_le_bytes(
        header[NDS_HEADER_BANNER_OFFSET_OFFSET..NDS_HEADER_BANNER_OFFSET_OFFSET + 4]
            .try_into()
            .unwrap(),
    );

    if banner_offset == 0 {
        return Err(NDSParsingError::NoBanner);
    }

    f.seek(SeekFrom::Start(banner_offset.into()))?;
    let mut banner_bytes = [0u8; NDS_BANNER_SIZE];
    f.read_exact(&mut banner_bytes)?;

    let icon_version = u16::from_le_bytes(banner_bytes[..2].try_into().unwrap());
    let icon_version = NDSIconVersion::try_from(icon_version)?;

    let logo_bytes: &[u8; 0x200] = &banner_bytes[0x020..0x220].try_into().unwrap();
    let palette_bytes: &[u8; 0x20] = &banner_bytes[0x220..0x240].try_into().unwrap();
    let palette = extract_palette_colors(palette_bytes);

    let banner_details =
        NDSBannerDetails::new(icon_version, generate_nds_icon(logo_bytes, &palette));
    Ok(banner_details)
}

fn extract_palette_colors(palette_raw: &[u8; 0x20]) -> [PaletteColor; 16] {
    // Per GBATEK (#dscartridgeicontitle): 16x BGR555 colors; index 0 is transparent and ignored.
    // Zero RGB on index 0 as well so placeholder palette[0] colors cannot bleed during resizing.
    std::array::from_fn(|i| {
        if i == 0 {
            return PaletteColor {
                r: 0x00,
                g: 0x00,
                b: 0x00,
                a: 0x00,
            };
        }

        let bytes = [palette_raw[i * 2], palette_raw[i * 2 + 1]];
        let rgb = Rgb888::from(Bgr555::from(bytes));
        PaletteColor {
            r: rgb.r,
            g: rgb.g,
            b: rgb.b,
            a: 0xFF,
        }
    })
}

fn generate_nds_icon(logo_data: &[u8; 0x200], palette: &[PaletteColor; 16]) -> RgbaImage {
    /*
     * The NDS icon is 32x32 px divided into 4x4 tiles of 8x8 pixels (4bpp = 0x20 bytes/tile).
     * Each byte in the logo data represents the color data for 2 pixels:
     * The lower 4 bits represent the palette index for the left pixel,
     * the higher 4 bits for the right pixel.
     */

    /*
     * The following code is oxided from the existing gnome-nds-thumbnailer at
     * https://gitlab.gnome.org/GNOME/gnome-nds-thumbnailer/-/blob/master/gnome-nds-thumbnailer.c?ref_type=heads#L73
     */

    const NDS_ICON_DIM: usize = 32;
    let mut buf = vec![0u8; NDS_ICON_DIM * NDS_ICON_DIM * 4];

    let mut pos = 0;
    for j in 0..4 {
        for i in 0..4 {
            for y in 0..8 {
                let row_offset = (y + 8 * j) * NDS_ICON_DIM + 8 * i;
                for x in 0..4 {
                    let byte = logo_data[pos];
                    let lower = &palette[usize::from(byte & 0x0F)];
                    let upper = &palette[usize::from(byte >> 4)];

                    let dst = (row_offset + x * 2) * 4;
                    buf[dst..dst + 8].copy_from_slice(&[
                        lower.r, lower.g, lower.b, lower.a, upper.r, upper.g, upper.b, upper.a,
                    ]);

                    pos += 1;
                }
            }
        }
    }

    RgbaImage::from_raw(NDS_ICON_DIM as u32, NDS_ICON_DIM as u32, buf).unwrap()
}
