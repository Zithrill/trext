//! A small TrueType reader and rasteriser, used to draw headings larger than
//! the terminal's own text. It reads glyph outlines (the `glyf` table), lays
//! a line of text out by advance widths, and fills it with anti-aliasing.
//!
//! It also writes the result as a PNG, uncompressed, since that is the
//! format the rest of the image code hands to the terminal.

use std::path::Path;

pub struct Font {
    data: Vec<u8>,
    cmap: usize,
    glyf: usize,
    loca: usize,
    hmtx: usize,
    units_per_em: f32,
    long_offsets: bool,
    metrics: usize,
    glyphs: usize,
}

type Point = (f32, f32);

impl Font {
    fn u8(&self, at: usize) -> u32 {
        self.data.get(at).copied().unwrap_or(0) as u32
    }
    fn u16(&self, at: usize) -> u32 {
        self.u8(at) << 8 | self.u8(at + 1)
    }
    fn i16(&self, at: usize) -> i32 {
        self.u16(at) as u16 as i16 as i32
    }
    fn u32(&self, at: usize) -> u32 {
        self.u16(at) << 16 | self.u16(at + 2)
    }

    /// Opens a `.ttf` file, or the first face of a `.ttc` collection.
    /// `None` when the file is not a TrueType font with glyph outlines.
    pub fn load(path: &Path) -> Option<Font> {
        let data = std::fs::read(path).ok()?;
        let mut font = Font {
            data,
            cmap: 0,
            glyf: 0,
            loca: 0,
            hmtx: 0,
            units_per_em: 1000.0,
            long_offsets: false,
            metrics: 0,
            glyphs: 0,
        };
        let start = if font.data.starts_with(b"ttcf") { font.u32(12) as usize } else { 0 };
        if !matches!(font.u32(start), 0x0001_0000 | 0x7472_7565) {
            return None;
        }
        let (mut head, mut hhea, mut maxp) = (0, 0, 0);
        for i in 0..font.u16(start + 4) as usize {
            let entry = start + 12 + 16 * i;
            let offset = font.u32(entry + 8) as usize;
            match font.data.get(entry..entry + 4)? {
                b"cmap" => font.cmap = offset,
                b"glyf" => font.glyf = offset,
                b"loca" => font.loca = offset,
                b"hmtx" => font.hmtx = offset,
                b"head" => head = offset,
                b"hhea" => hhea = offset,
                b"maxp" => maxp = offset,
                _ => {}
            }
        }
        if [font.cmap, font.glyf, font.loca, font.hmtx, head, hhea, maxp].contains(&0) {
            return None;
        }
        font.units_per_em = (font.u16(head + 18) as f32).max(16.0);
        font.long_offsets = font.i16(head + 50) != 0;
        font.metrics = font.u16(hhea + 34) as usize;
        font.glyphs = font.u16(maxp + 4) as usize;
        Some(font)
    }

    /// The glyph for a character, or 0 (the "missing" glyph).
    fn glyph(&self, c: char) -> usize {
        let code = c as u32;
        let mut best = None;
        for i in 0..self.u16(self.cmap + 2) as usize {
            let record = self.cmap + 4 + 8 * i;
            let (platform, encoding) = (self.u16(record), self.u16(record + 2));
            let table = self.cmap + self.u32(record + 4) as usize;
            let format = self.u16(table);
            let unicode = platform == 0 || (platform == 3 && matches!(encoding, 1 | 10));
            if unicode && (format == 12 || (format == 4 && best.is_none())) {
                best = Some((format, table));
            }
        }
        match best {
            Some((12, table)) => {
                for g in 0..self.u32(table + 12) as usize {
                    let group = table + 16 + 12 * g;
                    let (first, last) = (self.u32(group), self.u32(group + 4));
                    if code >= first && code <= last {
                        return (self.u32(group + 8) + code - first) as usize;
                    }
                }
                0
            }
            Some((4, table)) if code <= 0xffff => {
                let segments = self.u16(table + 6) as usize / 2;
                let (ends, starts) = (table + 14, table + 16 + 2 * segments);
                let (deltas, ranges) = (starts + 2 * segments, starts + 4 * segments);
                for s in 0..segments {
                    if code > self.u16(ends + 2 * s) {
                        continue;
                    }
                    let first = self.u16(starts + 2 * s);
                    if code < first {
                        return 0;
                    }
                    let range = self.u16(ranges + 2 * s) as usize;
                    let glyph = if range == 0 {
                        code + self.u16(deltas + 2 * s)
                    } else {
                        let g = self.u16(ranges + 2 * s + range + 2 * (code - first) as usize);
                        if g == 0 { 0 } else { g + self.u16(deltas + 2 * s) }
                    };
                    return (glyph & 0xffff) as usize;
                }
                0
            }
            _ => 0,
        }
    }

    /// Whether the font has a glyph for every character of `text`.
    pub fn covers(&self, text: &str) -> bool {
        text.chars().all(|c| c == ' ' || self.glyph(c) != 0)
    }

    fn advance(&self, glyph: usize) -> f32 {
        let index = glyph.min(self.metrics.saturating_sub(1));
        self.u16(self.hmtx + 4 * index) as f32
    }

    /// A glyph's outline as closed contours of (point, on-curve) pairs, in
    /// font units.
    fn outline(&self, glyph: usize, depth: usize) -> Vec<Vec<(Point, bool)>> {
        if glyph >= self.glyphs || depth > 4 {
            return Vec::new();
        }
        let (from, to) = if self.long_offsets {
            (self.u32(self.loca + 4 * glyph) as usize, self.u32(self.loca + 4 * glyph + 4) as usize)
        } else {
            (2 * self.u16(self.loca + 2 * glyph) as usize, 2 * self.u16(self.loca + 2 * glyph + 2) as usize)
        };
        if to <= from {
            return Vec::new();
        }
        let base = self.glyf + from;
        let contours = self.i16(base);
        let mut out = Vec::new();
        if contours < 0 {
            // A glyph made of other glyphs, each moved and scaled.
            let mut at = base + 10;
            loop {
                let flags = self.u16(at);
                let part = self.u16(at + 2) as usize;
                at += 4;
                let (dx, dy) = if flags & 1 != 0 {
                    let v = (self.i16(at), self.i16(at + 2));
                    at += 4;
                    v
                } else {
                    let v = (self.u8(at) as u8 as i8 as i32, self.u8(at + 1) as u8 as i8 as i32);
                    at += 2;
                    v
                };
                let fixed = |v: i32| v as f32 / 16384.0;
                let mut m = [1.0, 0.0, 0.0, 1.0];
                if flags & 0x8 != 0 {
                    m[0] = fixed(self.i16(at));
                    m[3] = m[0];
                    at += 2;
                } else if flags & 0x40 != 0 {
                    m[0] = fixed(self.i16(at));
                    m[3] = fixed(self.i16(at + 2));
                    at += 4;
                } else if flags & 0x80 != 0 {
                    for (k, slot) in m.iter_mut().enumerate() {
                        *slot = fixed(self.i16(at + 2 * k));
                    }
                    at += 8;
                }
                let offset = if flags & 2 != 0 { (dx as f32, dy as f32) } else { (0.0, 0.0) };
                for contour in self.outline(part, depth + 1) {
                    out.push(
                        contour
                            .into_iter()
                            .map(|((x, y), on)| ((m[0] * x + m[2] * y + offset.0, m[1] * x + m[3] * y + offset.1), on))
                            .collect(),
                    );
                }
                if flags & 0x20 == 0 {
                    break;
                }
            }
            return out;
        }

        let contours = contours as usize;
        let ends: Vec<usize> = (0..contours).map(|i| self.u16(base + 10 + 2 * i) as usize).collect();
        let points = ends.last().map(|e| e + 1).unwrap_or(0);
        if points == 0 || points > 4000 {
            return Vec::new();
        }
        let mut at = base + 10 + 2 * contours;
        at += 2 + self.u16(at) as usize;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let flag = self.u8(at);
            at += 1;
            let repeat = if flag & 8 != 0 {
                at += 1;
                self.u8(at - 1)
            } else {
                0
            };
            for _ in 0..=repeat {
                flags.push(flag);
            }
        }
        flags.truncate(points);
        // Coordinates are stored as differences, in one or two bytes each.
        let mut read = |short: u32, same: u32| -> Vec<f32> {
            let mut value = 0i32;
            flags
                .iter()
                .map(|&flag| {
                    if flag & short != 0 {
                        let d = self.u8(at) as i32;
                        at += 1;
                        value += if flag & same != 0 { d } else { -d };
                    } else if flag & same == 0 {
                        value += self.i16(at);
                        at += 2;
                    }
                    value as f32
                })
                .collect()
        };
        let xs = read(2, 16);
        let ys = read(4, 32);
        let mut start = 0;
        for end in ends {
            if end >= points || end < start {
                break;
            }
            out.push((start..=end).map(|i| ((xs[i], ys[i]), flags[i] & 1 != 0)).collect());
            start = end + 1;
        }
        out
    }

    /// Draws one line of text with capital letters about `size * 0.7` pixels
    /// tall. Returns the width, height and one coverage byte per pixel.
    pub fn draw(&self, text: &str, size: f32, height: usize) -> (usize, usize, Vec<u8>) {
        let scale = size / self.units_per_em;
        let glyphs: Vec<usize> = text.chars().map(|c| self.glyph(c)).collect();
        let advance: f32 = glyphs.iter().map(|&g| self.advance(g) * scale).sum();
        let width = advance.ceil() as usize + 4;
        // Capitals are centred in the height, which puts the baseline here.
        let baseline = height as f32 / 2.0 + size * 0.36;
        let mut canvas = Coverage { width, height, cells: vec![0.0; width * height + 2] };
        let mut pen = 1.0;
        for glyph in glyphs {
            for contour in self.outline(glyph, 0) {
                let place = |(x, y): Point| (pen + x * scale, baseline - y * scale);
                trace(&contour, &place, &mut canvas);
            }
            pen += self.advance(glyph) * scale;
        }
        let mut sum = 0.0;
        let pixels = canvas.cells[..width * height]
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                if i % width == 0 {
                    sum = 0.0;
                }
                sum += cell;
                (sum.abs().min(1.0) * 255.0) as u8
            })
            .collect();
        (width, height, pixels)
    }
}

/// Walks a contour of straight and curved (quadratic) edges, sending each
/// as line segments to the coverage buffer.
fn trace(contour: &[(Point, bool)], place: &dyn Fn(Point) -> Point, canvas: &mut Coverage) {
    let n = contour.len();
    if n < 2 {
        return;
    }
    let mid = |a: Point, b: Point| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    // Start on a point that is on the curve; between two control points
    // there is always an implied one halfway.
    let first = contour.iter().position(|p| p.1);
    let (start, begin) = match first {
        Some(i) => (contour[i].0, i + 1),
        None => (mid(contour[0].0, contour[1].0), 1),
    };
    let mut current = start;
    let mut control: Option<Point> = None;
    for k in 0..n {
        let (point, on) = contour[(begin + k) % n];
        match (control, on) {
            (None, true) => {
                canvas.line(place(current), place(point));
                current = point;
            }
            (None, false) => control = Some(point),
            (Some(c), true) => {
                curve(current, c, point, place, canvas);
                current = point;
                control = None;
            }
            (Some(c), false) => {
                let implied = mid(c, point);
                curve(current, c, implied, place, canvas);
                current = implied;
                control = Some(point);
            }
        }
    }
    match control {
        Some(c) => curve(current, c, start, place, canvas),
        None => canvas.line(place(current), place(start)),
    }
}

fn curve(a: Point, c: Point, b: Point, place: &dyn Fn(Point) -> Point, canvas: &mut Coverage) {
    let (a, c, b) = (place(a), place(c), place(b));
    let bend = ((a.0 - 2.0 * c.0 + b.0).powi(2) + (a.1 - 2.0 * c.1 + b.1).powi(2)).sqrt();
    let steps = ((bend * 0.75).sqrt().ceil() as usize).clamp(1, 24);
    let mut previous = a;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let point = (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1);
        canvas.line(previous, point);
        previous = point;
    }
}

/// Signed area coverage, one value per pixel. Each edge adds how much of
/// each pixel it puts inside the shape; summing along a row gives the fill.
struct Coverage {
    width: usize,
    height: usize,
    cells: Vec<f32>,
}

impl Coverage {
    fn add(&mut self, row: usize, x: i32, amount: f32) {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        self.cells[row * self.width + x] += amount;
    }

    fn line(&mut self, from: Point, to: Point) {
        if from.1 == to.1 {
            return;
        }
        let (direction, top, bottom) = if from.1 < to.1 { (1.0, from, to) } else { (-1.0, to, from) };
        let slope = (bottom.0 - top.0) / (bottom.1 - top.1);
        let mut x = top.0;
        if top.1 < 0.0 {
            x -= top.1 * slope;
        }
        let first = top.1.max(0.0) as usize;
        let last = (bottom.1.ceil().max(0.0) as usize).min(self.height);
        for row in first..last {
            let dy = ((row + 1) as f32).min(bottom.1) - (row as f32).max(top.1);
            let next = x + slope * dy;
            let d = dy * direction;
            let (x0, x1) = if x < next { (x, next) } else { (next, x) };
            let left = x0.floor();
            let (li, ri) = (left as i32, x1.ceil() as i32);
            if ri <= li + 1 {
                // The edge stays inside one pixel column on this row.
                let across = 0.5 * (x + next) - left;
                self.add(row, li, d - d * across);
                self.add(row, li + 1, d * across);
            } else {
                let s = (x1 - x0).recip();
                let fl = x0 - left;
                let a0 = 0.5 * s * (1.0 - fl) * (1.0 - fl);
                let fr = x1 - x1.ceil() + 1.0;
                let am = 0.5 * s * fr * fr;
                self.add(row, li, d * a0);
                if ri == li + 2 {
                    self.add(row, li + 1, d * (1.0 - a0 - am));
                } else {
                    let a1 = s * (1.5 - fl);
                    self.add(row, li + 1, d * (a1 - a0));
                    for xi in li + 2..ri - 1 {
                        self.add(row, xi, d * s);
                    }
                    let a2 = a1 + (ri - li - 3) as f32 * s;
                    self.add(row, ri - 1, d * (1.0 - a2 - am));
                }
                self.add(row, ri, d * am);
            }
            x = next;
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Encodes coverage as a PNG in one colour, with the coverage as alpha.
/// The image is padded with transparency to `width` pixels.
pub fn png(coverage: &[u8], from_width: usize, height: usize, width: usize, color: (u8, u8, u8)) -> Vec<u8> {
    let mut raw = Vec::with_capacity(height * (1 + width * 4));
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            let alpha = if x < from_width { coverage[y * from_width + x] } else { 0 };
            raw.extend_from_slice(&[color.0, color.1, color.2, alpha]);
        }
    }
    // A zlib stream of stored blocks: valid, just not compressed.
    let mut stream = vec![0x78, 0x01];
    let mut blocks = raw.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        stream.push(if blocks.peek().is_none() { 1 } else { 0 });
        stream.extend_from_slice(&(block.len() as u16).to_le_bytes());
        stream.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        stream.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    stream.extend_from_slice(&(b << 16 | a).to_be_bytes());

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut tagged = kind.to_vec();
        tagged.extend_from_slice(body);
        out.extend_from_slice(&tagged);
        out.extend_from_slice(&crc32(&tagged).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &stream);
    chunk(b"IEND", &[]);
    out
}

/// The first font on this system that headings can be drawn with.
pub fn find(configured: Option<&str>) -> Option<Font> {
    const CANDIDATES: &[&str] = &[
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/System/Library/Fonts/Supplemental/Verdana Bold.ttf",
        "/Library/Fonts/Arial Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
    ];
    configured.into_iter().chain(CANDIDATES.iter().copied()).find_map(|path| Font::load(Path::new(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_png_shape() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        let image = png(&[255, 0, 0, 255], 2, 2, 3, (1, 2, 3));
        assert_eq!(crate::image::png_size(&image), Some((3, 2)));
        assert!(image.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82]));
    }

    #[test]
    fn fills_a_square() {
        let mut canvas = Coverage { width: 6, height: 6, cells: vec![0.0; 38] };
        let corners = [(1.0, 1.0), (4.0, 1.0), (4.0, 4.0), (1.0, 4.0)];
        for i in 0..4 {
            canvas.line(corners[i], corners[(i + 1) % 4]);
        }
        let mut filled = 0;
        for row in 0..6 {
            let mut sum = 0.0f32;
            for x in 0..6 {
                sum += canvas.cells[row * 6 + x];
                if sum.abs() > 0.5 {
                    filled += 1;
                }
            }
        }
        assert_eq!(filled, 9);
    }

    #[test]
    fn draws_text_when_a_font_is_present() {
        // Skipped on systems without one of the known fonts.
        let Some(font) = find(None) else { return };
        let (width, height, pixels) = font.draw("Hi", 40.0, 48);
        assert!(width > 20 && height == 48);
        let inked = pixels.iter().filter(|&&p| p > 128).count();
        assert!(inked > 100 && inked < width * height / 2, "{inked} of {}", width * height);
        assert!(font.glyph('H') != 0 && font.glyph('H') != font.glyph('i'));
    }
}
