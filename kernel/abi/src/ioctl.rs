use crate::{
    ENOTTY, Errno, GpuFenceInfo, GpuFlush, GpuImport, GpuInfo, GpuRelease, GpuSetScanout,
    GpuTransfer, GpuWaitFence, InputDeviceInfo, InputSupportedCodes,
};

/// A device control request, the typed form of the raw request number
/// passed to the ioctl syscall.
#[repr(usize)]
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum IoctlRequest {
    /// Fills an [`FbScreenInfo`] with the framebuffer geometry.
    FbGetScreenInfo = 1,
    /// Fills a [`GpuInfo`].
    GpuGetInfo = 2,
    /// Imports a file as a GPU resource, see [`GpuImport`].
    GpuImport = 3,
    /// Copies between guest memory and a resource, see [`GpuTransfer`].
    GpuTransfer = 4,
    /// Fills a [`GpuFenceInfo`].
    GpuFenceInfo = 5,
    /// Waits for a fence, see [`GpuWaitFence`].
    GpuWaitFence = 6,
    /// Shows a resource on the scanout, see [`GpuSetScanout`].
    GpuSetScanout = 7,
    /// Updates a rectangle of the scanout, see [`GpuFlush`].
    GpuFlush = 8,
    /// Fills an [`InputDeviceInfo`].
    InputGetInfo = 9,
    /// Fills the codes of one event type, see [`InputSupportedCodes`].
    InputGetSupportedCodes = 10,
    /// This request ends the import of a resource. See [`GpuRelease`].
    GpuRelease = 11,
}

impl IoctlRequest {
    /// All requests, in the order of their numbers.
    pub const ALL: [Self; 11] = [
        Self::FbGetScreenInfo,
        Self::GpuGetInfo,
        Self::GpuImport,
        Self::GpuTransfer,
        Self::GpuFenceInfo,
        Self::GpuWaitFence,
        Self::GpuSetScanout,
        Self::GpuFlush,
        Self::InputGetInfo,
        Self::InputGetSupportedCodes,
        Self::GpuRelease,
    ];
}

impl IoctlRequest {
    /// Returns the size in bytes of the argument buffer this request
    /// reads and writes.
    #[must_use]
    pub const fn arg_size(self) -> usize {
        match self {
            Self::FbGetScreenInfo => FbScreenInfo::SIZE,
            Self::GpuGetInfo => GpuInfo::SIZE,
            Self::GpuImport => GpuImport::SIZE,
            Self::GpuTransfer => GpuTransfer::SIZE,
            Self::GpuFenceInfo => GpuFenceInfo::SIZE,
            Self::GpuWaitFence => GpuWaitFence::SIZE,
            Self::GpuSetScanout => GpuSetScanout::SIZE,
            Self::GpuFlush => GpuFlush::SIZE,
            Self::InputGetInfo => InputDeviceInfo::SIZE,
            Self::InputGetSupportedCodes => InputSupportedCodes::SIZE,
            Self::GpuRelease => GpuRelease::SIZE,
        }
    }

    /// Returns the raw request number for the syscall register.
    #[must_use]
    pub const fn number(self) -> usize {
        self as usize
    }
}

impl TryFrom<usize> for IoctlRequest {
    type Error = Errno;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::FbGetScreenInfo),
            2 => Ok(Self::GpuGetInfo),
            3 => Ok(Self::GpuImport),
            4 => Ok(Self::GpuTransfer),
            5 => Ok(Self::GpuFenceInfo),
            6 => Ok(Self::GpuWaitFence),
            7 => Ok(Self::GpuSetScanout),
            8 => Ok(Self::GpuFlush),
            9 => Ok(Self::InputGetInfo),
            10 => Ok(Self::InputGetSupportedCodes),
            11 => Ok(Self::GpuRelease),
            _ => Err(ENOTTY),
        }
    }
}

/// Screen geometry of a framebuffer device, all fields in pixels except
/// `pitch` (bytes per scanline) and `bpp` (bits per pixel).
#[repr(C)]
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct FbScreenInfo {
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u32,
}

impl FbScreenInfo {
    pub const SIZE: usize = size_of::<Self>();

    /// Returns the size in bytes of the whole framebuffer, scanline padding
    /// included.
    #[must_use]
    pub const fn len_bytes(self) -> usize {
        self.pitch as usize * self.height as usize
    }

    #[must_use]
    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        bytes[0..4].copy_from_slice(&self.width.to_ne_bytes());
        bytes[4..8].copy_from_slice(&self.height.to_ne_bytes());
        bytes[8..12].copy_from_slice(&self.pitch.to_ne_bytes());
        bytes[12..16].copy_from_slice(&self.bpp.to_ne_bytes());
        bytes
    }

    #[must_use]
    pub fn from_bytes(bytes: &[u8; Self::SIZE]) -> Self {
        Self {
            width: u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            height: u32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            pitch: u32::from_ne_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
            bpp: u32::from_ne_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_request_number_round_trips() {
        for request in IoctlRequest::ALL {
            assert_eq!(
                IoctlRequest::try_from(request.number()),
                Ok(request),
                "request number should round-trip through TryFrom"
            );
        }
    }

    #[test]
    fn gpu_import_invalid_kind_is_none() {
        let import = GpuImport {
            fd: crate::FdNum::from(3),
            kind: crate::GpuResourceKind::Texture,
            width: 4,
            height: 4,
            resource: 0,
        };
        assert_eq!(GpuImport::from_bytes(import.to_bytes()), Some(import));
        let mut bytes = import.to_bytes();
        bytes[4..8].copy_from_slice(&7u32.to_ne_bytes());
        assert_eq!(
            GpuImport::from_bytes(bytes),
            None,
            "an invalid kind discriminant should not decode"
        );
    }

    #[test]
    fn ioctl_request_unknown_is_enotty() {
        assert_eq!(
            IoctlRequest::try_from(999),
            Err(ENOTTY),
            "unknown request number should map to ENOTTY"
        );
    }

    #[test]
    fn fb_screen_info_bytes_round_trip() {
        let info = FbScreenInfo {
            width: 1280,
            height: 720,
            pitch: 5120,
            bpp: 32,
        };
        assert_eq!(
            FbScreenInfo::from_bytes(&info.to_bytes()),
            info,
            "screen info should survive a to_bytes/from_bytes round-trip"
        );
    }

    #[test]
    fn fb_screen_info_len_bytes_follows_pitch_not_pixel_size() {
        let padded_16bpp = FbScreenInfo {
            width: 100,
            height: 10,
            pitch: 512,
            bpp: 16,
        };
        let tight_32bpp = FbScreenInfo {
            width: 100,
            height: 10,
            pitch: 400,
            bpp: 32,
        };
        assert_eq!(
            padded_16bpp.len_bytes(),
            5120,
            "a padded scanline counts its padding, not width * bytes per pixel"
        );
        assert_eq!(
            tight_32bpp.len_bytes(),
            4000,
            "a tight scanline is exactly width * bytes per pixel"
        );
    }
}
