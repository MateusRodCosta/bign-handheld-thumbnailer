use bitflags::bitflags;
use std::io::{Read, Seek, SeekFrom};

use crate::n3ds::errors::{CIAParsingError, CXIParsingError, N3DSParsingError};

use super::{SMDHIcon, SMDHIconSize};

/// Per https://www.3dbrew.org/wiki/CIA#Meta:
/// Known Meta section sizes: 0 (absent), 8 (CVer USA), 0x200 (dummy), 0x3AC0 (0x400 header + 0x36C0 SMDH).
#[derive(Debug, PartialEq, Eq)]
pub enum CIAMetaSize {
    None,
    CVerUSA,
    Dummy,
    Present,
}

impl TryFrom<u32> for CIAMetaSize {
    type Error = CIAParsingError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(CIAMetaSize::None),
            8 => Ok(CIAMetaSize::CVerUSA),
            0x200 => Ok(CIAMetaSize::Dummy),
            0x3AC0 => Ok(CIAMetaSize::Present),
            _ => Err(Self::Error::MetaInvalidSize(value)),
        }
    }
}

/// Per https://www.3dbrew.org/wiki/Title_metadata#Signature_Data:
/// Big-endian 4-byte signature type determining the signature and 64-byte alignment padding sizes.
#[derive(Debug)]
enum CIASignatureType {
    Rsa4096Sha1,
    Rsa2048Sha1,
    EllipticCurveWithSHA1,
    Rsa4096Sha256,
    Rsa2048Sha256,
    EcdsaWithSha256,
}

impl TryFrom<u32> for CIASignatureType {
    type Error = CIAParsingError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            0x0001_0000 => Ok(CIASignatureType::Rsa4096Sha1),
            0x0001_0001 => Ok(CIASignatureType::Rsa2048Sha1),
            0x0001_0002 => Ok(CIASignatureType::EllipticCurveWithSHA1),
            0x0001_0003 => Ok(CIASignatureType::Rsa4096Sha256),
            0x0001_0004 => Ok(CIASignatureType::Rsa2048Sha256),
            0x0001_0005 => Ok(CIASignatureType::EcdsaWithSha256),
            _ => Err(Self::Error::SignatureTypeInvalidValue(value)),
        }
    }
}

impl CIASignatureType {
    pub fn size(&self) -> usize {
        match self {
            CIASignatureType::Rsa4096Sha1 | CIASignatureType::Rsa4096Sha256 => 0x200,
            CIASignatureType::Rsa2048Sha1 | CIASignatureType::Rsa2048Sha256 => 0x100,
            CIASignatureType::EllipticCurveWithSHA1 | CIASignatureType::EcdsaWithSha256 => 0x3C,
        }
    }

    pub fn padding_size(&self) -> usize {
        match self {
            CIASignatureType::Rsa4096Sha1
            | CIASignatureType::Rsa4096Sha256
            | CIASignatureType::Rsa2048Sha1
            | CIASignatureType::Rsa2048Sha256 => 0x3C,
            CIASignatureType::EllipticCurveWithSHA1 | CIASignatureType::EcdsaWithSha256 => 0x40,
        }
    }
}

#[derive(Debug)]
pub struct CIATitleMetadata {
    content_chunk_records: Vec<CIAContentChunkRecord>,
}

impl CIATitleMetadata {
    pub fn from_file<T: Read + Seek>(f: &mut T) -> Result<Self, N3DSParsingError> {
        // Per https://www.3dbrew.org/wiki/Title_metadata:
        // Signature Data = 4B type + X signature + padding (aligned to 0x40).
        // Header follows Signature Data: Content Count is at +0x9E (2B BE).
        // Content Chunk Records start at Header + 0x9C4 (0x30 bytes each).
        const TITLE_METADATA_HEADER_CONTENT_COUNT_OFFSET: u64 = 0x9E;
        const CONTENT_CHUNK_RECORDS_OFFSET: u64 = 0x9C4;
        const CONTENT_CHUNK_RECORD_SIZE: usize = 0x30;

        let mut signature_type = [0u8; 4];
        f.read_exact(&mut signature_type)?;
        let signature_type = u32::from_be_bytes(signature_type);
        let signature_type = CIASignatureType::try_from(signature_type)?;

        // Cursor is right after the 4-byte signature_type; skip signature + padding + header fields before content_count.
        let signature_body_size = (signature_type.size() + signature_type.padding_size()) as u64;
        let skip_to_content_count =
            i64::try_from(signature_body_size + TITLE_METADATA_HEADER_CONTENT_COUNT_OFFSET)
                .unwrap();
        f.seek(SeekFrom::Current(skip_to_content_count))?;

        let mut content_count = [0u8; 2];
        f.read_exact(&mut content_count)?;
        let content_count = u16::from_be_bytes(content_count);

        const SKIP_TO_CHUNK_RECORDS: i64 =
            (CONTENT_CHUNK_RECORDS_OFFSET - TITLE_METADATA_HEADER_CONTENT_COUNT_OFFSET - 2) as i64;
        f.seek(SeekFrom::Current(SKIP_TO_CHUNK_RECORDS))?;

        let mut chunk_bytes = vec![0u8; usize::from(content_count) * CONTENT_CHUNK_RECORD_SIZE];
        f.read_exact(&mut chunk_bytes)?;

        let content_chunk_records = chunk_bytes
            .chunks_exact(CONTENT_CHUNK_RECORD_SIZE)
            .map(|chunk| CIAContentChunkRecord::from_bytes(chunk.try_into().unwrap()))
            .collect();

        Ok(CIATitleMetadata {
            content_chunk_records,
        })
    }

    pub fn content_chunk_records(&self) -> &[CIAContentChunkRecord] {
        &self.content_chunk_records
    }
}

/// Per https://www.3dbrew.org/wiki/Title_metadata#Content_Index:
/// 0 = Main Content, 1 = Home Menu Manual, 2 = DLP Child Container.
/// DLC titles may use arbitrary higher indices.
#[derive(Debug, PartialEq, Eq)]
pub enum CIAContentIndex {
    MainContent,
    HomeMenuManual,
    DlpChildContainer,
    Other(u16),
}

impl From<u16> for CIAContentIndex {
    fn from(value: u16) -> Self {
        match value {
            0 => CIAContentIndex::MainContent,
            1 => CIAContentIndex::HomeMenuManual,
            2 => CIAContentIndex::DlpChildContainer,
            other => CIAContentIndex::Other(other),
        }
    }
}

bitflags! {
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CIAContentType: u16 {
        const ENCRYPTED = 0x0001;
        const DISC = 0x0002;
        const CFM = 0x0004;
        const OPTIONAL = 0x4000;
        const SHARED = 0x8000;
    }
}

impl CIAContentType {
    pub fn is_encrypted(&self) -> bool {
        self.contains(Self::ENCRYPTED)
    }
}

#[derive(Debug)]
pub struct CIAContentChunkRecord {
    pub content_id: u32,
    pub content_index: CIAContentIndex,
    pub content_type: CIAContentType,
    pub content_size: u64,
    pub sha256_hash: [u8; 0x20],
}

impl CIAContentChunkRecord {
    pub fn from_bytes(content_chunk_record_bytes: &[u8; 0x30]) -> Self {
        let content_id = u32::from_be_bytes(content_chunk_record_bytes[..4].try_into().unwrap());
        let content_index =
            u16::from_be_bytes(content_chunk_record_bytes[0x4..0x4 + 2].try_into().unwrap());
        let content_type =
            u16::from_be_bytes(content_chunk_record_bytes[0x6..0x6 + 2].try_into().unwrap());
        let content_size =
            u64::from_be_bytes(content_chunk_record_bytes[0x8..0x8 + 8].try_into().unwrap());
        let sha256_hash: [u8; 0x20] = content_chunk_record_bytes[0x10..].try_into().unwrap();

        let content_index = CIAContentIndex::from(content_index);
        let content_type = CIAContentType::from_bits_truncate(content_type);

        CIAContentChunkRecord {
            content_id,
            content_index,
            content_type,
            content_size,
            sha256_hash,
        }
    }
}

impl SMDHIcon {
    pub fn from_cia<T: Read + Seek>(
        f: &mut T,
        header: &[u8; 512],
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        /*
         * Per https://www.3dbrew.org/wiki/CIA:
         * Header fields occupy 0x00..0x20 (standard archive header size is 0x2020 including the
         * 0x2000-byte Content Index bitmap). Each section is aligned to 64-byte (0x40) blocks.
         * Optional Meta section (0x3AC0 bytes) stores SMDH Icon Data at offset 0x400.
         */

        const CIA_MIN_HEADER_SIZE: u32 = 0x20;
        const CIA_PADDING_SIZE: u64 = 0x40;
        const CIA_META_SMDH_OFFSET: u64 = 0x400;

        let archive_header_size_raw = u32::from_le_bytes(header[0x00..0x04].try_into().unwrap());
        if archive_header_size_raw < CIA_MIN_HEADER_SIZE {
            return Err(CIAParsingError::HeaderInvalidSize(archive_header_size_raw).into());
        }

        let archive_header_size: u64 = archive_header_size_raw.into();
        let certificate_chain_size: u64 =
            u32::from_le_bytes(header[0x08..0x0C].try_into().unwrap()).into();
        let ticket_size: u64 = u32::from_le_bytes(header[0x0C..0x10].try_into().unwrap()).into();
        let tmd_size: u64 = u32::from_le_bytes(header[0x10..0x14].try_into().unwrap()).into();
        let meta_size = u32::from_le_bytes(header[0x14..0x18].try_into().unwrap());
        let meta_size = CIAMetaSize::try_from(meta_size)?;
        let content_size = u64::from_le_bytes(header[0x18..0x20].try_into().unwrap());

        let header_size_with_padding = archive_header_size
            .checked_next_multiple_of(CIA_PADDING_SIZE)
            .ok_or(CIAParsingError::OffsetOverflow)?;
        let certificate_chain_size_with_padding = certificate_chain_size
            .checked_next_multiple_of(CIA_PADDING_SIZE)
            .ok_or(CIAParsingError::OffsetOverflow)?;
        let ticket_size_with_padding = ticket_size
            .checked_next_multiple_of(CIA_PADDING_SIZE)
            .ok_or(CIAParsingError::OffsetOverflow)?;
        let tmd_size_with_padding = tmd_size
            .checked_next_multiple_of(CIA_PADDING_SIZE)
            .ok_or(CIAParsingError::OffsetOverflow)?;
        let content_size_with_padding = content_size
            .checked_next_multiple_of(CIA_PADDING_SIZE)
            .ok_or(CIAParsingError::OffsetOverflow)?;

        let offset_tmd = header_size_with_padding
            .checked_add(certificate_chain_size_with_padding)
            .and_then(|v| v.checked_add(ticket_size_with_padding))
            .ok_or(CIAParsingError::OffsetOverflow)?;
        let offset_content = offset_tmd
            .checked_add(tmd_size_with_padding)
            .ok_or(CIAParsingError::OffsetOverflow)?;

        if meta_size == CIAMetaSize::Present {
            let offset_meta_smdh = offset_content
                .checked_add(content_size_with_padding)
                .and_then(|v| v.checked_add(CIA_META_SMDH_OFFSET))
                .ok_or(CIAParsingError::OffsetOverflow)?;

            f.seek(SeekFrom::Start(offset_meta_smdh))?;
            return Self::from_smdh(f, icon_size);
        }
        eprintln!("CIA Meta section not present, attempting CIA's CXI..");

        f.seek(SeekFrom::Start(offset_tmd))?;
        Self::from_cia_tmd(f, offset_content, icon_size).inspect_err(|_| {
            eprintln!("Failed to parse SMDH from CIA's CXI");
        })
    }

    pub fn from_cia_tmd<T: Read + Seek>(
        f: &mut T,
        content_offset: u64,
        icon_size: SMDHIconSize,
    ) -> Result<Self, N3DSParsingError> {
        let title_metadata = CIATitleMetadata::from_file(f)?;

        let mut cxi_offset = content_offset;
        let mut cxi_content = None;
        for item in title_metadata.content_chunk_records() {
            if item.content_index == CIAContentIndex::MainContent {
                cxi_content = Some(item);
                break;
            }
            cxi_offset = cxi_offset
                .checked_add(item.content_size)
                .ok_or(CIAParsingError::OffsetOverflow)?;
        }

        let Some(cxi_content) = cxi_content else {
            return Err(CIAParsingError::NoIconAvailable(CXIParsingError::NoCXIContent).into());
        };

        if cxi_content.content_type.is_encrypted() {
            return Err(CIAParsingError::NoIconAvailable(CXIParsingError::FileEncrypted).into());
        }

        f.seek(SeekFrom::Start(cxi_offset))?;
        Self::from_cxi(f, icon_size)
    }
}
