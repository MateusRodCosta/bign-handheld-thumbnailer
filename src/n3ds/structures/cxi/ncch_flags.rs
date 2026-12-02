use bitflags::bitflags;

use crate::n3ds::errors::CXIParsingError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NCCHFlags {
    pub crypto_method: NCCHCryptoMethodFlags,
    pub content_type: NCCHContentTypeFlags,
    pub content_unit_size_shift: u8,
    pub security: NCCHSecurityFlags,
}

impl TryFrom<[u8; 8]> for NCCHFlags {
    type Error = CXIParsingError;

    fn try_from(value: [u8; 8]) -> Result<Self, Self::Error> {
        // Per https://www.3dbrew.org/wiki/NCCH#NCCH_Flags:
        // flags[3]: Crypto Method
        // flags[5]: Content Form Type (bits 0-1) & Content Type (bits 2-7)
        // flags[6]: Content Unit Size = 0x200 * 2^flags[6]
        // flags[7]: Security bit-masks (NoCrypto = 0x4)
        Ok(NCCHFlags {
            crypto_method: NCCHCryptoMethodFlags::try_from(value[3])?,
            content_type: NCCHContentTypeFlags::from_bits_truncate(value[5]),
            content_unit_size_shift: value[6],
            security: NCCHSecurityFlags::from_bits_truncate(value[7]),
        })
    }
}

impl NCCHFlags {
    pub fn media_unit_size(&self) -> Result<u64, CXIParsingError> {
        if self.content_unit_size_shift >= 32 {
            return Err(CXIParsingError::InvalidMediaUnitSize(
                self.content_unit_size_shift,
            ));
        }
        Ok(0x200u64 << self.content_unit_size_shift)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NCCHCryptoMethodFlags {
    Initial = 0x00,
    KeyY = 0x01,
    New3DSArm9Loader = 0x0A,
    New3DSArmLoaderChanged = 0x0B,
}

impl TryFrom<u8> for NCCHCryptoMethodFlags {
    type Error = CXIParsingError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0x00 => Ok(Self::Initial),
            0x01 => Ok(Self::KeyY),
            0x0A => Ok(Self::New3DSArm9Loader),
            0x0B => Ok(Self::New3DSArmLoaderChanged),
            _ => Err(Self::Error::InvalidNCCHCryptoMethodFlags(value)),
        }
    }
}

bitflags! {
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct NCCHContentTypeFlags: u8 {
        const DATA = 0x01;
        const EXECUTABLE = 0x02;
        const SYSTEM_UPDATE = 0x04;
        const MANUAL = 0x08;
        const TRIAL = 0x10;

        const CHILD = NCCHContentTypeFlags::SYSTEM_UPDATE.bits() | NCCHContentTypeFlags::MANUAL.bits();
    }
}

impl NCCHContentTypeFlags {
    #[expect(dead_code)]
    pub fn is_cfa(&self) -> bool {
        self.contains(Self::DATA) && !self.contains(Self::EXECUTABLE)
    }

    #[expect(dead_code)]
    pub fn is_cxi(&self) -> bool {
        self.contains(Self::EXECUTABLE)
    }
}

bitflags! {
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct NCCHSecurityFlags: u8 {
        const FIXED_CRYPTO_KEY = 0x1;
        const NO_MOUNT_ROM_FS = 0x2;
        const NO_CRYPTO = 0x4;
        const NEW_KEY_Y_GENERATOR = 0x20;
    }
}

impl NCCHSecurityFlags {
    pub fn is_not_encrypted(&self) -> bool {
        self.contains(Self::NO_CRYPTO)
    }
}
