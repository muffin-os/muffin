//! This module is a client of the QEMU VNC server. Tests use it to capture
//! the screen, because QMP `screendump` has no surface with virgl.

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::ops::Range;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// This is the wait between a serial line and the capture of the frame that shows
/// it. An egui guest prints the line before it draws the frame. The wait is
/// about eight times the slowest frame after a command in the frame time
/// table of `docs/egui-port.md`. This factor gives a margin for a busy host.
pub const FRAME_SETTLE: Duration = Duration::from_millis(500);

/// This is the minimum number of distinct colors in a window that shows text. Flat
/// fills give few colors. Each anti-aliased glyph edge adds shades between
/// the text and the panel, so a window with text has more.
pub const MIN_WINDOW_COLOURS: usize = 16;

/// `socket_path` returns a VNC socket path in `/tmp`. A unix socket path has a
/// limit of 107 bytes, and the bazel work directory is longer. The function
/// removes an old file at the path.
pub fn socket_path(test: &str) -> PathBuf {
    let socket = Path::new("/tmp").join(format!("muffin-vnc-{test}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    socket
}

/// `qemu_args` returns the `-vnc` argument that makes QEMU serve `socket`.
pub fn qemu_args(socket: &Path) -> [String; 2] {
    ["-vnc".to_owned(), format!("unix:{}", socket.display())]
}

pub(crate) fn test_outputs_dir() -> PathBuf {
    env::var_os("TEST_UNDECLARED_OUTPUTS_DIR").map_or_else(env::temp_dir, PathBuf::from)
}

/// This is an RGB image. Its rows start at the top.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Image {
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// This function returns `None` when (`x`, `y`) is outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y * self.width + x) * 3) as usize;
        Some([self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]])
    }

    /// This function counts the distinct colors of the pixels in columns `x` and rows `y`.
    /// Pixels outside the image do not count.
    pub fn distinct_colours(&self, x: Range<u32>, y: Range<u32>) -> usize {
        y.flat_map(|row| x.clone().filter_map(move |column| self.pixel(column, row)))
            .collect::<HashSet<_>>()
            .len()
    }

    /// This function writes the image as the PNG file `file_name` into the
    /// undeclared test outputs of Bazel, or into the temporary directory
    /// outside Bazel. It returns the path of the file.
    pub fn save(&self, file_name: &str) -> io::Result<PathBuf> {
        let path = test_outputs_dir().join(file_name);
        self.save_as(&path)?;
        Ok(path)
    }

    pub fn save_as(&self, path: &Path) -> io::Result<()> {
        fs::write(path, self.png())
    }

    /// This function encodes the image as a PNG with stored (uncompressed)
    /// deflate blocks, so that the tests need no compression crate.
    fn png(&self) -> Vec<u8> {
        let mut raw = Vec::new();
        for row in self.rgb.chunks_exact(self.width as usize * 3) {
            // Filter type 0 does not change the row.
            raw.push(0);
            raw.extend_from_slice(row);
        }
        let mut zlib = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(0xFFFF).collect();
        for (i, block) in blocks.iter().enumerate() {
            zlib.push(u8::from(i + 1 == blocks.len()));
            let len = block.len() as u16;
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in &raw {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        };
        let mut header = Vec::new();
        header.extend_from_slice(&self.width.to_be_bytes());
        header.extend_from_slice(&self.height.to_be_bytes());
        // The header sets 8 bits per channel, color type 2 (RGB), deflate,
        // no filter and no interlace.
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &header);
        chunk(b"IDAT", &zlib);
        chunk(b"IEND", &[]);
        out
    }
}

fn read_exact<const N: usize>(stream: &mut UnixStream) -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    stream
        .read_exact(&mut bytes)
        .map_err(|e| format!("vnc read: {e}"))?;
    Ok(bytes)
}

/// `capture` gets one full frame from the VNC server at `socket` with the raw
/// encoding of RFB 3.8 and no authentication.
pub fn capture(socket: &Path) -> Result<Image, String> {
    let mut vnc = UnixStream::connect(socket).map_err(|e| format!("vnc connect: {e}"))?;
    vnc.set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let write = |vnc: &mut UnixStream, bytes: &[u8]| {
        vnc.write_all(bytes).map_err(|e| format!("vnc write: {e}"))
    };
    let version = read_exact::<12>(&mut vnc)?;
    if !version.starts_with(b"RFB ") {
        return Err(format!("not a VNC server: {version:?}"));
    }
    write(&mut vnc, b"RFB 003.008\n")?;
    let [count] = read_exact::<1>(&mut vnc)?;
    let mut types = vec![0; usize::from(count)];
    vnc.read_exact(&mut types).map_err(|e| e.to_string())?;
    const SECURITY_NONE: u8 = 1;
    if !types.contains(&SECURITY_NONE) {
        return Err(format!("no security type None in {types:?}"));
    }
    write(&mut vnc, &[SECURITY_NONE])?;
    if read_exact::<4>(&mut vnc)? != [0; 4] {
        return Err("vnc security handshake failed".to_owned());
    }
    // ClientInit asks the server to share the desktop.
    write(&mut vnc, &[1])?;
    let init = read_exact::<24>(&mut vnc)?;
    let width = u16::from_be_bytes([init[0], init[1]]);
    let height = u16::from_be_bytes([init[2], init[3]]);
    let name_len = u32::from_be_bytes([init[20], init[21], init[22], init[23]]);
    let mut name = vec![0; name_len as usize];
    vnc.read_exact(&mut name).map_err(|e| e.to_string())?;

    // SetPixelFormat asks for 32 bits per pixel, little endian and true color
    // with 8 bits per channel. Red is at bit 16, so each pixel arrives as B, G,
    // R, X.
    let mut set_pixel_format = vec![0, 0, 0, 0, 32, 24, 0, 1];
    set_pixel_format.extend_from_slice(&[0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
    write(&mut vnc, &set_pixel_format)?;
    // SetEncodings allows only the raw encoding.
    write(&mut vnc, &[2, 0, 0, 1, 0, 0, 0, 0])?;
    // FramebufferUpdateRequest asks for the full screen, not for an update.
    let [w0, w1] = width.to_be_bytes();
    let [h0, h1] = height.to_be_bytes();
    write(&mut vnc, &[3, 0, 0, 0, 0, 0, w0, w1, h0, h1])?;

    let mut image = Image {
        width: u32::from(width),
        height: u32::from(height),
        rgb: vec![0; usize::from(width) * usize::from(height) * 3],
    };
    const FRAMEBUFFER_UPDATE: u8 = 0;
    const BELL: u8 = 2;
    const SERVER_CUT_TEXT: u8 = 3;
    loop {
        let [message] = read_exact::<1>(&mut vnc)?;
        match message {
            FRAMEBUFFER_UPDATE => break,
            BELL => {}
            SERVER_CUT_TEXT => {
                let header = read_exact::<7>(&mut vnc)?;
                let len = u32::from_be_bytes([header[3], header[4], header[5], header[6]]);
                let mut text = vec![0; len as usize];
                vnc.read_exact(&mut text).map_err(|e| e.to_string())?;
            }
            other => return Err(format!("unexpected vnc message {other}")),
        }
    }
    let header = read_exact::<3>(&mut vnc)?;
    let rects = u16::from_be_bytes([header[1], header[2]]);
    for _ in 0..rects {
        let rect = read_exact::<12>(&mut vnc)?;
        let field = |i: usize| u32::from(u16::from_be_bytes([rect[i], rect[i + 1]]));
        let (x, y, w, h) = (field(0), field(2), field(4), field(6));
        let encoding = i32::from_be_bytes([rect[8], rect[9], rect[10], rect[11]]);
        if encoding != 0 {
            return Err(format!("unexpected vnc encoding {encoding}"));
        }
        let mut bgrx = vec![0; (w * h * 4) as usize];
        vnc.read_exact(&mut bgrx).map_err(|e| e.to_string())?;
        for (i, pixel) in bgrx.as_chunks::<4>().0.iter().enumerate() {
            let (px, py) = (x + i as u32 % w, y + i as u32 / w);
            if px < image.width && py < image.height {
                let at = ((py * image.width + px) * 3) as usize;
                image.rgb[at..at + 3].copy_from_slice(&[pixel[2], pixel[1], pixel[0]]);
            }
        }
    }
    Ok(image)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
