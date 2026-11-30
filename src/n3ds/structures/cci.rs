use std::io::{Read, Seek, SeekFrom};

use crate::n3ds::{errors::N3DSParsingError, structures::SMDHIcon};

#[derive(Debug, Clone, Copy)]
pub struct CCIPartition {
    pub offset: u64,
    pub length: u64,
}

impl CCIPartition {
    pub fn from_bytes(partition_bytes: [u8; 8]) -> Self {
        const MEDIA_UNIT_SIZE: u64 = 0x200;

        let offset = u64::from(u32::from_le_bytes(partition_bytes[..4].try_into().unwrap()));
        let offset = offset * MEDIA_UNIT_SIZE;

        let length = u64::from(u32::from_le_bytes(partition_bytes[4..].try_into().unwrap()));
        let length = length * MEDIA_UNIT_SIZE;

        CCIPartition { offset, length }
    }
}

impl SMDHIcon {
    pub fn from_cci<T: Read + Seek>(
        f: &mut T,
        header: &[u8; 512],
    ) -> Result<Self, N3DSParsingError> {
        const CCI_HEADER_MAGIC_OFFSET: usize = 0x100;
        const CCI_HEADER_PARTITION_TABLE_OFFSET: usize = 0x120;
        const CCI_MAGIC_STR: &str = "NCSD";

        let cci_magic: [u8; 4] = header[CCI_HEADER_MAGIC_OFFSET..CCI_HEADER_MAGIC_OFFSET + 4]
            .try_into()
            .unwrap();
        if CCI_MAGIC_STR.as_bytes() != cci_magic {
            return Err(N3DSParsingError::FileMagicNotFound(
                CCI_MAGIC_STR,
                cci_magic,
            ));
        }

        let first_partition = CCIPartition::from_bytes(
            header[CCI_HEADER_PARTITION_TABLE_OFFSET..CCI_HEADER_PARTITION_TABLE_OFFSET + 8]
                .try_into()
                .unwrap(),
        );

        f.seek(SeekFrom::Start(first_partition.offset))?;
        Self::from_cxi(f)
    }
}
