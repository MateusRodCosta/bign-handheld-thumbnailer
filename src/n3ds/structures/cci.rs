use std::io::{Read, Seek, SeekFrom};

use crate::n3ds::{
    errors::{CXIParsingError, N3DSParsingError},
    structures::{SMDHIcon, SMDHIconSize},
};

#[derive(Debug, Clone, Copy)]
pub struct CCIPartition {
    pub offset: u64,
    pub length: u64,
}

impl CCIPartition {
    pub fn from_bytes(partition_bytes: [u8; 8], media_unit_size: u64) -> Option<Self> {
        let offset = u64::from(u32::from_le_bytes(partition_bytes[..4].try_into().unwrap()))
            .checked_mul(media_unit_size)?;
        let length = u64::from(u32::from_le_bytes(partition_bytes[4..].try_into().unwrap()))
            .checked_mul(media_unit_size)?;

        Some(CCIPartition { offset, length })
    }
}

impl SMDHIcon {
    pub fn from_cci<T: Read + Seek>(
        f: &mut T,
        header: &[u8; 512],
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        // Per https://www.3dbrew.org/wiki/NCSD#NCSD_header and #Partition_Flags:
        // Magic "NCSD" is at 0x100; partition table starts at 0x120 (8x {offset, length} in media units,
        // where partition 0 holds the main CXI); flags[6] (0x188 + 6 = 0x18E) gives MediaUnitSize = 0x200 * 2^flags[6].
        const CCI_HEADER_MAGIC_OFFSET: usize = 0x100;
        const CCI_HEADER_PARTITION_TABLE_OFFSET: usize = 0x120;
        const CCI_HEADER_MEDIA_UNIT_SIZE_SHIFT_OFFSET: usize = 0x18E;
        const CCI_MAGIC_STR: &str = "NCSD";
        const MIN_NCSD_HEADER_SIZE: u64 = 512;

        let cci_magic: [u8; 4] = header[CCI_HEADER_MAGIC_OFFSET..CCI_HEADER_MAGIC_OFFSET + 4]
            .try_into()
            .unwrap();
        if CCI_MAGIC_STR.as_bytes() != cci_magic {
            return Err(N3DSParsingError::FileMagicNotFound(
                CCI_MAGIC_STR,
                cci_magic,
            ));
        }

        let unit_shift = header[CCI_HEADER_MEDIA_UNIT_SIZE_SHIFT_OFFSET];
        let media_unit_size = if unit_shift >= 32 {
            return Err(CXIParsingError::InvalidMediaUnitSize(unit_shift).into());
        } else {
            0x200u64 << unit_shift
        };

        let first_partition = CCIPartition::from_bytes(
            header[CCI_HEADER_PARTITION_TABLE_OFFSET..CCI_HEADER_PARTITION_TABLE_OFFSET + 8]
                .try_into()
                .unwrap(),
            media_unit_size,
        )
        .ok_or(CXIParsingError::InvalidMediaUnitSize(unit_shift))?;

        // Partition 0 must start after the NCSD header and hold at least an NCCH + ExeFS header + SMDH.
        let min_partition_len = 0x400 + icon_size.required_smdh_size();
        if first_partition.offset < MIN_NCSD_HEADER_SIZE
            || first_partition.length < min_partition_len
        {
            return Err(CXIParsingError::NoCXIContent.into());
        }

        f.seek(SeekFrom::Start(first_partition.offset))?;
        Self::from_cxi(f, Some(first_partition.length), icon_size)
    }
}
