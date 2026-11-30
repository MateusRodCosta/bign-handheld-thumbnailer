mod ncch_flags;

use std::io::{Read, Seek, SeekFrom};

use crate::n3ds::{
    errors::{CXIParsingError, N3DSParsingError},
    structures::{SMDHIcon, SMDHIconSize, cxi::ncch_flags::NCCHFlags},
};

#[derive(Debug)]
pub struct ExeFSFileHeader {
    file_name: [u8; 8],
    pub file_offset: u32,
    pub file_size: u32,
}

impl ExeFSFileHeader {
    pub fn from_bytes(file_headers_bytes: &[u8; 16]) -> Option<Self> {
        // Each header is composed of 16 bytes, if the header is empty it will be filled with zeroes
        if *file_headers_bytes == [0u8; 16] {
            return None;
        }

        let file_name: [u8; 8] = file_headers_bytes[..8].try_into().unwrap();
        let file_offset = u32::from_le_bytes(file_headers_bytes[8..8 + 4].try_into().unwrap());
        let file_size = u32::from_le_bytes(file_headers_bytes[8 + 4..].try_into().unwrap());

        let exefs_file_header = ExeFSFileHeader {
            file_name,
            file_offset,
            file_size,
        };
        Some(exefs_file_header)
    }

    pub fn file_name(&self) -> &[u8] {
        let len = self.file_name.iter().position(|p| *p == b'\0').unwrap_or(8);
        &self.file_name[..len]
    }
}

fn parse_cxi_exefs_offset(header: &[u8; 512]) -> Result<u64, N3DSParsingError> {
    // Per https://www.3dbrew.org/wiki/NCCH#NCCH_Header:
    // Magic "NCCH" is at 0x100, flags at 0x188, ExeFS offset/size at 0x1A0/0x1A4 (in media units).
    // Both CXI and CFA may contain an optional ExeFS; absence is indicated by offset/size == 0.
    // Media unit size is 0x200 * 2^flags[6].
    const CXI_HEADER_MAGIC_OFFSET: usize = 0x100;
    const CXI_HEADER_FLAGS_OFFSET: usize = 0x188;
    const CXI_HEADER_EXEFS_OFFSET_VALUE: usize = 0x1A0;
    const CXI_HEADER_EXEFS_SIZE_VALUE: usize = 0x1A4;
    const CXI_MAGIC_STR: &str = "NCCH";

    let cxi_magic: [u8; 4] = header[CXI_HEADER_MAGIC_OFFSET..CXI_HEADER_MAGIC_OFFSET + 4]
        .try_into()
        .unwrap();
    if CXI_MAGIC_STR.as_bytes() != cxi_magic {
        return Err(N3DSParsingError::FileMagicNotFound(
            CXI_MAGIC_STR,
            cxi_magic,
        ));
    }

    let flags: [u8; 8] = header[CXI_HEADER_FLAGS_OFFSET..CXI_HEADER_FLAGS_OFFSET + 8]
        .try_into()
        .unwrap();
    let flags = NCCHFlags::try_from(flags)?;
    if !flags.security.is_not_encrypted() {
        return Err(CXIParsingError::FileEncrypted.into());
    }

    let media_unit_size = flags.media_unit_size()?;
    let exefs_offset_units = u32::from_le_bytes(
        header[CXI_HEADER_EXEFS_OFFSET_VALUE..CXI_HEADER_EXEFS_OFFSET_VALUE + 4]
            .try_into()
            .unwrap(),
    );
    let exefs_size_units = u32::from_le_bytes(
        header[CXI_HEADER_EXEFS_SIZE_VALUE..CXI_HEADER_EXEFS_SIZE_VALUE + 4]
            .try_into()
            .unwrap(),
    );

    if exefs_offset_units == 0 || exefs_size_units == 0 {
        return Err(CXIParsingError::ExeFSIconFileNotFound.into());
    }

    let exefs_offset = u64::from(exefs_offset_units)
        .checked_mul(media_unit_size)
        .ok_or(CXIParsingError::InvalidMediaUnitSize(
            flags.content_unit_size_shift,
        ))?;

    if exefs_offset < 512 {
        return Err(CXIParsingError::ExeFSIconFileNotFound.into());
    }

    Ok(exefs_offset)
}

impl SMDHIcon {
    pub fn from_cxi_with_header<T: Read + Seek>(
        f: &mut T,
        header: &[u8; 512],
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        let exefs_offset = parse_cxi_exefs_offset(header)?;
        f.seek(SeekFrom::Start(exefs_offset))?;
        Self::from_exefs(f, icon_size)
    }

    pub fn from_cxi<T: Read + Seek>(
        f: &mut T,
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        let mut header = [0u8; 512];
        f.read_exact(&mut header)?;

        let exefs_offset = parse_cxi_exefs_offset(&header)?;
        let skip = i64::try_from(exefs_offset - 512)
            .map_err(|_| CXIParsingError::ExeFSIconFileNotFound)?;
        f.seek(SeekFrom::Current(skip))?;
        Self::from_exefs(f, icon_size)
    }

    pub fn from_exefs<T: Read + Seek>(
        f: &mut T,
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        // Per https://www.3dbrew.org/wiki/ExeFS#Format:
        // Total header is 0x200 bytes: up to 10 file headers (16B each) at 0x00..0xA0,
        // followed by 0x20B reserved and 0x140B SHA-256 hashes. File offsets are relative to 0x200.
        const EXEFS_FILE_HEADERS_BLOCK_SIZE: usize = 0xA0;
        const EXEFS_HEADER_TOTAL_SIZE: u64 = 0x200;
        const ICON_FILENAME_STR: &str = "icon";

        let mut file_headers = [0u8; EXEFS_FILE_HEADERS_BLOCK_SIZE];
        f.read_exact(&mut file_headers)?;

        let icon_file = file_headers
            .chunks_exact(16)
            .filter_map(|chunk| ExeFSFileHeader::from_bytes(chunk.try_into().unwrap()))
            .find(|item| item.file_name() == ICON_FILENAME_STR.as_bytes())
            .ok_or(CXIParsingError::ExeFSIconFileNotFound)?;

        let skip = (EXEFS_HEADER_TOTAL_SIZE - EXEFS_FILE_HEADERS_BLOCK_SIZE as u64)
            + u64::from(icon_file.file_offset);
        f.seek(SeekFrom::Current(i64::try_from(skip).unwrap()))?;
        Self::from_smdh(f, icon_size)
    }
}
