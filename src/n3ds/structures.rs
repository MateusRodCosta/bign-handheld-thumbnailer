mod cci;
mod cia;
mod cxi;

use image::RgbImage;
use std::io::{Read, Seek, SeekFrom};

use crate::n3ds::errors::N3DSParsingError;
use crate::utils::rgb888::{Rgb565, Rgb888};

/*
 * Intially SMDH, 3DSX and CIA files were supported.
 * Later on, support for CCI and CXI (including parsing contents of ExeFS) was added.
 *
 * Consider the following links for more info about the CIA, SMDH and 3DSX structure:
 *
 * On GBATEK:
 * SMDH: https://problemkaputt.de/gbatek.htm#3dsfilesvideoiconssmdh
 * 3DSX: https://problemkaputt.de/gbatek.htm#3dsfilestitlehomebrewexecutables3dsx
 * CIA: https://problemkaputt.de/gbatek.htm#3dsfilestitleinstallationarchivecia
 * CCI (scpecialization of NCSD): https://problemkaputt.de/gbatek.htm#3dsfilesncsdformat
 * CXI (specialization of NCCH):https://problemkaputt.de/gbatek.htm#3dsfilesncchformat
 * ExeFS (internal to CXI): https://problemkaputt.de/gbatek.htm#3dsfilesncchexefs
 *
 * On 3dbrew:
 * SMDH: https://www.3dbrew.org/wiki/SMDH
 * 3DSX: https://www.3dbrew.org/wiki/3DSX_Format
 * CIA: https://www.3dbrew.org/wiki/CIA
 * CCI: https://www.3dbrew.org/wiki/CCI
 * CXI: https://www.3dbrew.org/wiki/NCCH#CXI
 * ExeFS: https://www.3dbrew.org/wiki/ExeFS
 *
 * Do note that the Meta section containing a SMHD might or might not be present on .cia files.
 * If the Meta section isn't present in a CIA, the tool tries to extract the icon from the CXI
 * located inside the CIA.
 *
 * Do also note that the extended header with a SMHD is optional for the .3dsx file format.
 */

// Per https://www.3dbrew.org/wiki/SMDH#Icon_graphics:
// 0x2040 (0x480 bytes): Small 24x24 RGB565 tiled icon
// 0x24C0 (0x1200 bytes): Large 48x48 RGB565 tiled icon
pub const SMDH_SMALL_ICON_DIMENSION: u32 = 24;
pub const SMDH_LARGE_ICON_DIMENSION: u32 = 48;

const SMDH_SMALL_ICON_OFFSET: u64 = 0x2040;
const SMDH_SMALL_ICON_BYTE_SIZE: usize = 0x480;

const SMDH_LARGE_ICON_OFFSET: u64 = 0x24C0;
const SMDH_LARGE_ICON_BYTE_SIZE: usize = 0x1200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SMDHIconSize {
    Small,
    Large,
}

impl SMDHIconSize {
    const fn smdh_offset(self) -> u64 {
        match self {
            Self::Small => SMDH_SMALL_ICON_OFFSET,
            Self::Large => SMDH_LARGE_ICON_OFFSET,
        }
    }

    const fn byte_size(self) -> usize {
        match self {
            Self::Small => SMDH_SMALL_ICON_BYTE_SIZE,
            Self::Large => SMDH_LARGE_ICON_BYTE_SIZE,
        }
    }

    pub(super) const fn required_smdh_size(self) -> u64 {
        self.smdh_offset() + (self.byte_size() as u64)
    }
}

#[derive(Debug)]
pub struct SMDHIcon {
    pub icon: RgbImage,
}

impl SMDHIcon {
    fn generate_icon_from_bytes(icon_bytes: &[u8], icon_dimension: u32) -> RgbImage {
        /*
         * 3DS icons are 24x24 (small) or 48x48 (large) px and divided into 8x8 tiles
         * according to Morton order. Each pixel is opaque RGB565 (16bpp).
         */

        debug_assert!(icon_dimension.is_multiple_of(8));
        debug_assert_eq!(
            icon_bytes.len(),
            (icon_dimension as usize) * (icon_dimension as usize) * 2
        );

        let dim = icon_dimension as usize;
        let tiles_per_row = dim >> 3;
        let mut buf = vec![0u8; dim * dim * 3];

        /*
         * Due to the Morton order, the code for the coordinates of the pixels is oxided from
         * https://github.com/ihaveamac/pyctr/blob/master/pyctr/type/smdh.py
         * Many thanks to ihaveamac from the Nintendo Homebrew Discord for the help
         */

        let mut dst = 0;
        for y in 0..dim {
            let tile_y_row = (y >> 3) * tiles_per_row;
            let y_bits = ((y & 1) << 1) | ((y & 2) << 2) | ((y & 4) << 3);
            for x in 0..dim {
                let morton_index = ((tile_y_row + (x >> 3)) << 6)
                    + ((x & 1) | ((x & 2) << 1) | ((x & 4) << 2) | y_bits);

                let byte_offset = morton_index * 2;
                let raw_pixel = [icon_bytes[byte_offset], icon_bytes[byte_offset + 1]];
                let pixel = Rgb888::from(Rgb565::from(raw_pixel));

                buf[dst] = pixel.r;
                buf[dst + 1] = pixel.g;
                buf[dst + 2] = pixel.b;
                dst += 3;
            }
        }

        RgbImage::from_raw(icon_dimension, icon_dimension, buf).unwrap()
    }

    fn read_icon_from_stream<T: Read>(
        f: &mut T,
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        let icon = match icon_size {
            SMDHIconSize::Small => {
                let mut bytes = [0u8; SMDH_SMALL_ICON_BYTE_SIZE];
                f.read_exact(&mut bytes)?;
                Self::generate_icon_from_bytes(&bytes, SMDH_SMALL_ICON_DIMENSION)
            }
            SMDHIconSize::Large => {
                let mut bytes = [0u8; SMDH_LARGE_ICON_BYTE_SIZE];
                f.read_exact(&mut bytes)?;
                Self::generate_icon_from_bytes(&bytes, SMDH_LARGE_ICON_DIMENSION)
            }
        };

        Ok(Self { icon })
    }
}

impl SMDHIcon {
    pub fn from_smdh<T: Read + Seek>(
        f: &mut T,
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        let mut smdh_magic = [0u8; 4];
        f.read_exact(&mut smdh_magic)?;
        if b"SMDH" != &smdh_magic {
            return Err(N3DSParsingError::FileMagicNotFound("SMDH", smdh_magic));
        }

        let icon_skip = (icon_size.smdh_offset() - 4) as i64;
        f.seek(SeekFrom::Current(icon_skip))?;
        Self::read_icon_from_stream(f, icon_size)
    }

    pub fn from_smdh_with_header<T: Read + Seek>(
        f: &mut T,
        header: &[u8; 512],
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        let smdh_magic: [u8; 4] = header[..4].try_into().unwrap();
        if b"SMDH" != &smdh_magic {
            return Err(N3DSParsingError::FileMagicNotFound("SMDH", smdh_magic));
        }

        f.seek(SeekFrom::Start(icon_size.smdh_offset()))?;
        Self::read_icon_from_stream(f, icon_size)
    }

    pub fn from_n3dsx<T: Read + Seek>(
        f: &mut T,
        header: &[u8; 512],
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        // Per https://www.3dbrew.org/wiki/3DSX_Format:
        // Base header is 32 bytes; extended header starts at 0x20 with smdh_offset (4B) and smdh_size (4B).
        const N3DSX_EXTENDED_HEADER_OFFSET: usize = 0x20;
        const N3DSX_MIN_EXTENDED_HEADER_SIZE: u16 = 0x20 + 8;

        let n3dsx_magic: [u8; 4] = header[..4].try_into().unwrap();
        if b"3DSX" != &n3dsx_magic {
            return Err(N3DSParsingError::FileMagicNotFound("3DSX", n3dsx_magic));
        }

        let header_size = u16::from_le_bytes(header[4..6].try_into().unwrap());
        if header_size < N3DSX_MIN_EXTENDED_HEADER_SIZE {
            return Err(N3DSParsingError::N3DSXParsingError3DSXNoExtendedHeader(
                header_size,
            ));
        }

        let smdh_offset = u32::from_le_bytes(
            header[N3DSX_EXTENDED_HEADER_OFFSET..N3DSX_EXTENDED_HEADER_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        let smdh_size = u32::from_le_bytes(
            header[N3DSX_EXTENDED_HEADER_OFFSET + 4..N3DSX_EXTENDED_HEADER_OFFSET + 8]
                .try_into()
                .unwrap(),
        );

        if smdh_offset == 0 || smdh_size == 0 || u64::from(smdh_offset) < u64::from(header_size) {
            return Err(N3DSParsingError::N3DSXNoSMDH);
        }

        let required_size = icon_size.required_smdh_size();
        if u64::from(smdh_size) < required_size {
            return Err(N3DSParsingError::SMDHTooSmall {
                found: u64::from(smdh_size),
                required: required_size,
            });
        }

        f.seek(SeekFrom::Start(smdh_offset.into()))?;
        Self::from_smdh(f, icon_size)
    }
}
