//! Bounded GIF container and LZW preflight before any image decoder runs.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_DECODED: usize = 64 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub struct Dimensions {
    pub width: u16,
    pub height: u16,
    pub frames: u16,
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8], &'static str> {
        let end = self.offset.checked_add(size).ok_or("GIF offset overflow")?;
        let data = self.bytes.get(self.offset..end).ok_or("Truncated GIF")?;
        self.offset = end;
        Ok(data)
    }
    fn byte(&mut self) -> Result<u8, &'static str> {
        Ok(self.take(1)?[0])
    }
    fn blocks(&mut self) -> Result<Vec<u8>, &'static str> {
        let mut data = Vec::new();
        loop {
            let size = usize::from(self.byte()?);
            if size == 0 {
                return Ok(data);
            }
            data.extend_from_slice(self.take(size)?);
        }
    }
}
fn word(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}
fn colors(packed: u8) -> usize {
    1 << ((packed & 7) + 1)
}

pub fn validate(bytes: &[u8]) -> Result<Dimensions, &'static str> {
    if bytes.len() < 14 || bytes.len() > MAX_BYTES || !matches!(&bytes[..6], b"GIF87a" | b"GIF89a")
    {
        return Err("Invalid GIF signature/size");
    }
    let width = word(&bytes[6..]);
    let height = word(&bytes[8..]);
    if width == 0 || height == 0 || width > 1024 || height > 1024 {
        return Err("GIF dimensions exceed limit");
    }
    let mut reader = Reader { bytes, offset: 13 };
    let global_colors = if bytes[10] & 128 != 0 {
        colors(bytes[10])
    } else {
        0
    };
    reader.take(global_colors * 3)?;
    let mut frames = 0;
    for _ in 0..8192 {
        match reader.byte()? {
            0x3b => {
                if frames == 0 || reader.offset != bytes.len() {
                    return Err("Invalid GIF trailer");
                }
                return Ok(Dimensions {
                    width,
                    height,
                    frames,
                });
            }
            0x21 => match reader.byte()? {
                0xf9 => {
                    if reader.byte()? != 4 {
                        return Err("Invalid GIF control size");
                    }
                    let control = reader.take(4)?;
                    if (control[0] >> 2 & 7) > 3 || control[0] & 0xe0 != 0 || reader.byte()? != 0 {
                        return Err("Invalid GIF control");
                    }
                }
                0xff => {
                    if reader.byte()? != 11 {
                        return Err("Invalid GIF application size");
                    }
                    reader.take(11)?;
                    reader.blocks()?;
                }
                0xfe => {
                    reader.blocks()?;
                }
                _ => return Err("Unsupported GIF extension"),
            },
            0x2c => {
                let frame = reader.take(9)?;
                let (left, top, w, h) = (
                    word(frame),
                    word(&frame[2..]),
                    word(&frame[4..]),
                    word(&frame[6..]),
                );
                if w == 0
                    || h == 0
                    || u32::from(left) + u32::from(w) > u32::from(width)
                    || u32::from(top) + u32::from(h) > u32::from(height)
                    || frame[8] & 0x18 != 0
                {
                    return Err("Invalid GIF frame dimensions");
                }
                frames += 1;
                if frames > 512
                    || usize::from(width) * usize::from(height) * usize::from(frames) * 4
                        > MAX_DECODED
                {
                    return Err("GIF decoded frame budget exceeded");
                }
                let palette = if frame[8] & 128 != 0 {
                    let count = colors(frame[8]);
                    reader.take(count * 3)?;
                    count
                } else {
                    global_colors
                };
                if palette == 0 {
                    return Err("GIF palette missing");
                }
                let minimum = reader.byte()?;
                let data = reader.blocks()?;
                validate_lzw(&data, minimum, usize::from(w) * usize::from(h), palette)?;
            }
            _ => return Err("Invalid GIF block"),
        }
    }
    Err("GIF block budget exceeded")
}

fn validate_lzw(
    data: &[u8],
    minimum: u8,
    pixels: usize,
    palette: usize,
) -> Result<(), &'static str> {
    if !(2..=8).contains(&minimum) {
        return Err("Invalid GIF LZW size");
    }
    let clear = 1usize << minimum;
    let end = clear + 1;
    let mut lengths = [0usize; 4096];
    let mut first = [0usize; 4096];
    for index in 0..clear {
        lengths[index] = 1;
        first[index] = index;
    }
    let mut bits = usize::from(minimum) + 1;
    let mut next = end + 1;
    let mut previous: Option<usize> = None;
    let mut offset = 0;
    let mut count = 0;
    let mut cleared = false;
    while offset + bits <= data.len() * 8 {
        let byte = offset / 8;
        let packed = u32::from(data[byte])
            | (u32::from(*data.get(byte + 1).unwrap_or(&0)) << 8)
            | (u32::from(*data.get(byte + 2).unwrap_or(&0)) << 16);
        let code = ((packed >> (offset % 8)) as usize) & ((1 << bits) - 1);
        offset += bits;
        if code == clear {
            bits = usize::from(minimum) + 1;
            next = end + 1;
            previous = None;
            cleared = true;
            continue;
        }
        if !cleared {
            return Err("Missing GIF LZW clear code");
        }
        if code == end {
            return if count == pixels {
                Ok(())
            } else {
                Err("Incomplete GIF pixels")
            };
        }
        if code > next || code == next && previous.is_none() || code < clear && code >= palette {
            return Err("Invalid GIF LZW code");
        }
        let (length, initial) = if code == next {
            let prev = previous.ok_or("Missing GIF LZW predecessor")?;
            (lengths[prev] + 1, first[prev])
        } else {
            (lengths[code], first[code])
        };
        count += length;
        if length == 0 || count > pixels || initial >= palette {
            return Err("GIF LZW pixel budget exceeded");
        }
        if let Some(prev) = previous.filter(|_| next < 4096) {
            lengths[next] = lengths[prev] + 1;
            first[next] = first[prev];
            next += 1;
            if next == 1 << bits && bits < 12 {
                bits += 1;
            }
        }
        previous = Some(code);
    }
    Err("Missing GIF LZW end code")
}
