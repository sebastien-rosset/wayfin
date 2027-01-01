//! A picture written as PNG: 8 bits of red, green and blue.

use std::io::Write as _;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};

/// The PNG of the pixels, row by row from the top.
pub(crate) fn write(width: u32, height: u32, pixels: &[[u8; 3]]) -> std::io::Result<Vec<u8>> {
    let mut data = ZlibEncoder::new(Vec::new(), Compression::fast());
    for row in pixels.chunks_exact((width as usize).max(1)) {
        // No filter.
        data.write_all(&[0])?;
        data.write_all(row.as_flattened())?;
    }
    let mut header = Vec::new();
    for side in [width, height] {
        header.extend(side.to_be_bytes());
    }
    // 8 bits, red green and blue, and the only compression, filtering and order.
    header.extend([8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, *b"IHDR", &header);
    chunk(&mut png, *b"IDAT", &data.finish()?);
    chunk(&mut png, *b"IEND", &[]);
    Ok(png)
}

fn chunk(to: &mut Vec<u8>, name: [u8; 4], data: &[u8]) {
    to.extend(u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    let mut check = Crc::new();
    check.update(&name);
    check.update(data);
    to.extend(name);
    to.extend(data);
    to.extend(check.sum().to_be_bytes());
}
