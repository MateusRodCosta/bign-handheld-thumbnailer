pub mod rgb888;

use std::path::Path;

use crate::error::ThumbnailerError;

#[derive(Debug)]
pub enum RomFormat {
    Nds,
    N3dsCia,
    N3dsSmdh,
    N3ds3dsx,
    N3dsCxi,
    N3dsCci,
}

impl RomFormat {
    pub fn detect_from_header(data: &[u8; 512]) -> Option<Self> {
        // Per https://www.3dbrew.org/wiki/SMDH#Format and 3DSX_Format:
        // Check deterministic 4-byte magics at offset 0x000 first before inspecting 0x100
        // (which lies inside UTF-16LE title strings in SMDH and code/reloc data in 3DSX).
        match &data[0x000..0x004] {
            b"SMDH" => return Some(Self::N3dsSmdh),
            b"3DSX" => return Some(Self::N3ds3dsx),
            _ => {}
        }

        // Per https://www.3dbrew.org/wiki/NCSD#NCSD_header and https://www.3dbrew.org/wiki/NCCH#NCCH_Header:
        // Both container formats place their 4-byte magic at offset 0x100 (after the 0x100-byte RSA signature).
        match &data[0x100..0x104] {
            b"NCSD" => return Some(Self::N3dsCci),
            b"NCCH" => return Some(Self::N3dsCxi),
            _ => {}
        }

        // Per https://www.3dbrew.org/wiki/CIA:
        // CIA has no magic; standard headers begin with archive_header_size = 0x2020 (u32 LE) and type = 0x0000 (u16 LE).
        if data[0x000..0x006] == [0x20, 0x20, 0x00, 0x00, 0x00, 0x00] {
            return Some(Self::N3dsCia);
        }

        // Per https://problemkaputt.de/gbatek.htm#dscartridgeheader:
        // 0x15C (2B LE) is the Nintendo Logo CRC-16 (fixed 0xCF56);
        // 0x0C0 (0x9C bytes) is the compressed Nintendo Logo bitmap (starts with 24 FF AE 51).
        if data[0x15C..0x15E] == [0x56, 0xCF] && data[0x0C0..0x0C4] == [0x24, 0xFF, 0xAE, 0x51] {
            return Some(Self::Nds);
        }

        None
    }

    pub fn detect_from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;

        if ext.eq_ignore_ascii_case("nds")
            || ext.eq_ignore_ascii_case("srl")
            || ext.eq_ignore_ascii_case("dsi")
        {
            Some(Self::Nds)
        } else if ext.eq_ignore_ascii_case("cia") {
            Some(Self::N3dsCia)
        } else if ext.eq_ignore_ascii_case("smdh") {
            Some(Self::N3dsSmdh)
        } else if ext.eq_ignore_ascii_case("3dsx") {
            Some(Self::N3ds3dsx)
        } else if ext.eq_ignore_ascii_case("cxi")
            || ext.eq_ignore_ascii_case("cfa")
            || ext.eq_ignore_ascii_case("app")
        {
            Some(Self::N3dsCxi)
        } else if ext.eq_ignore_ascii_case("cci") || ext.eq_ignore_ascii_case("3ds") {
            Some(Self::N3dsCci)
        } else {
            None
        }
    }
}

pub fn get_rom_format(path: &Path, data: &[u8; 512]) -> Result<RomFormat, ThumbnailerError> {
    RomFormat::detect_from_header(data)
        .or_else(|| RomFormat::detect_from_path(path))
        .ok_or(ThumbnailerError::RomFormatDetectionFailure)
}
