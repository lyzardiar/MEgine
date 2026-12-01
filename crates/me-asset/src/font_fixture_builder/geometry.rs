use super::{u16_at, u32_at};

pub(super) type Tables = Vec<([u8; 4], Vec<u8>)>;

pub(super) const CJK: &str = "。中体功回字宽序成按换排文断标测混缺英行认诊试退钮顺题默！，：？";

#[derive(Clone, Copy)]
pub(super) enum Face {
    Latin,
    LatinWide,
    Cjk,
    CollectionNarrow,
    CollectionWide,
    Extra,
}

#[derive(Clone, Copy)]
struct Bounds { left: i16, bottom: i16, right: i16, top: i16 }

impl Bounds {
    fn union(self, other: Self) -> Self {
        Self { left: self.left.min(other.left), bottom: self.bottom.min(other.bottom),
            right: self.right.max(other.right), top: self.top.max(other.top) }
    }

    fn write(self, bytes: &mut [u8], offset: usize) {
        for (i, value) in [self.left, self.bottom, self.right, self.top].into_iter().enumerate() {
            u16_at(bytes, offset + i * 2, value as u16);
        }
    }

    fn points(self) -> [(i16, i16); 4] {
        [(self.left, self.bottom), (self.left, self.top), (self.right, self.top), (self.right, self.bottom)]
    }
}

impl Face {
    fn family(self) -> &'static str {
        match self {
            Self::Latin | Self::LatinWide => "MeTestLatin",
            Self::Cjk => "MeTestCjk",
            Self::CollectionNarrow => "MeTestCollectionNarrow",
            Self::CollectionWide => "MeTestCollectionWide",
            Self::Extra => "MeTestExtra",
        }
    }

    fn codepoints(self) -> Vec<char> {
        let mut codepoints: Vec<_> = match self {
            Self::Cjk => CJK.chars().collect(),
            Self::Extra => (' '..='~').chain(['！', '。']).collect(),
            _ => (' '..='~').collect(),
        };
        codepoints.sort_unstable();
        codepoints
    }

    fn glyph(self, ch: Option<char>) -> (i16, Option<Bounds>) {
        let (advance, bottom, top) = match (self, ch) {
            (_, Some(' ')) => return (250, None),
            (Self::Cjk, _) => (1000, -200, 300),
            (Self::Extra, Some('！' | '。')) => (1500, 400, 800),
            (Self::Extra, _) => (750, -200, 300),
            (Self::CollectionWide, _) => (750, 0, 800),
            (Self::LatinWide, _) => (750, 400, 800),
            _ => (500, 400, 800),
        };
        let bottom = if ch.is_none() { 0 } else { bottom };
        let top = if ch.is_none() { 800 } else { top };
        (advance, Some(Bounds { left: 50, bottom, right: advance - 50, top }))
    }
}

pub(super) fn geometry_tables(face: Face) -> Tables {
    let codepoints = face.codepoints();
    let count = codepoints.len() + 1;
    let mut glyf = Vec::new();
    let mut loca = Vec::with_capacity((count + 1) * 2);
    let mut hmtx = Vec::with_capacity(count * 4);
    let mut bounds = None::<Bounds>;
    let mut advance_sum = 0;
    let mut advance_max = 0;
    let mut min_bearing = i16::MAX;
    let mut min_right_bearing = i16::MAX;
    for ch in std::iter::once(None).chain(codepoints.iter().copied().map(Some)) {
        let (advance, outline) = face.glyph(ch);
        loca.extend_from_slice(&u16::try_from(glyf.len() / 2).unwrap().to_be_bytes());
        let bearing = outline.map_or(0, |rect| rect.left);
        hmtx.extend_from_slice(&advance.to_be_bytes());
        hmtx.extend_from_slice(&bearing.to_be_bytes());
        advance_sum += i32::from(advance);
        advance_max = advance_max.max(advance);
        min_bearing = min_bearing.min(bearing);
        min_right_bearing = min_right_bearing.min(advance - outline.map_or(0, |rect| rect.right));
        if let Some(rect) = outline {
            bounds = Some(bounds.map_or(rect, |combined| combined.union(rect)));
            write_glyph(&mut glyf, rect, ch.is_none());
        }
    }
    loca.extend_from_slice(&u16::try_from(glyf.len() / 2).unwrap().to_be_bytes());
    let bounds = bounds.expect("glyph zero has an outline");

    let mut head = vec![0; 54];
    for (offset, value) in [(0, 0x0001_0000), (4, 0x0001_0000), (12, 0x5f0f_3cf5), (24, 2_082_844_800), (32, 2_082_844_800)] {
        u32_at(&mut head, offset, value);
    }
    u16_at(&mut head, 16, 3);
    u16_at(&mut head, 18, 1000);
    bounds.write(&mut head, 36);
    u16_at(&mut head, 46, 8);
    u16_at(&mut head, 48, 2);

    let mut hhea = vec![0; 36];
    u32_at(&mut hhea, 0, 0x0001_0000);
    for (offset, value) in [(4, 800), (6, -200), (10, advance_max), (12, min_bearing),
        (14, min_right_bearing), (16, bounds.right), (18, 1), (34, count as i16)] {
        u16_at(&mut hhea, offset, value as u16);
    }
    let mut maxp = vec![0; 32];
    u32_at(&mut maxp, 0, 0x0001_0000);
    for (offset, value) in [(4, count as u16), (6, 8), (8, 2), (14, 1)] { u16_at(&mut maxp, offset, value); }

    let mut os2 = vec![0; 96];
    for (offset, value) in [(0, 4), (2, (advance_sum / count as i32) as u16), (4, 400), (6, 5),
        (62, 0x00c0), (64, codepoints[0] as u16), (66, *codepoints.last().unwrap() as u16),
        (68, 800), (70, -200i16 as u16), (74, 800), (76, 200), (94, 1)] {
        u16_at(&mut os2, offset, value);
    }
    os2[58..62].copy_from_slice(b"MENG");
    let mut post = vec![0; 32];
    u32_at(&mut post, 0, 0x0003_0000);
    vec![(*b"OS/2", os2), (*b"cmap", cmap(&codepoints)), (*b"glyf", glyf), (*b"head", head), (*b"hhea", hhea),
        (*b"hmtx", hmtx), (*b"loca", loca), (*b"maxp", maxp), (*b"name", names(face.family())), (*b"post", post)]
}

fn write_glyph(glyf: &mut Vec<u8>, bounds: Bounds, hollow: bool) {
    let start = glyf.len();
    glyf.resize(start + 10, 0);
    let contours = if hollow { 2 } else { 1 };
    u16_at(glyf, start, contours);
    bounds.write(glyf, start + 2);
    let mut points = bounds.points().to_vec();
    glyf.extend_from_slice(&3u16.to_be_bytes());
    if hollow {
        let hole = Bounds { left: 150, bottom: 100, right: bounds.right - 100, top: 700 };
        points.extend(hole.points().into_iter().rev());
        glyf.extend_from_slice(&7u16.to_be_bytes());
    }
    glyf.extend_from_slice(&0u16.to_be_bytes()); // No hinting program.
    glyf.resize(glyf.len() + points.len(), 1); // Every point is on-curve, deltas use i16.
    for axis in [|(x, _)| x, |(_, y)| y] as [fn((i16, i16)) -> i16; 2] {
        let mut previous = 0i16;
        for next in points.iter().copied().map(axis) {
            glyf.extend_from_slice(&(next - previous).to_be_bytes());
            previous = next;
        }
    }
    glyf.resize(glyf.len().next_multiple_of(2), 0);
}

fn cmap(codepoints: &[char]) -> Vec<u8> {
    let mut bytes = vec![0; 36 + codepoints.len() * 12];
    for (offset, value) in [(2, 2), (6, 4), (12, 3), (14, 10), (20, 12)] { u16_at(&mut bytes, offset, value); }
    for (offset, value) in [(8, 20), (16, 20), (24, 16 + codepoints.len() * 12), (32, codepoints.len())] {
        u32_at(&mut bytes, offset, value as u32);
    }
    for (i, &ch) in codepoints.iter().enumerate() {
        u32_at(&mut bytes, 36 + i * 12, ch as u32);
        u32_at(&mut bytes, 40 + i * 12, ch as u32);
        u32_at(&mut bytes, 44 + i * 12, (i + 1) as u32);
    }
    bytes
}

fn names(family: &str) -> Vec<u8> {
    let full = format!("{family} Regular");
    let postscript = format!("{family}-Regular");
    let records = [(1, family), (2, "Regular"), (3, &postscript), (4, &full), (5, "Version 1.000"), (6, &postscript), (16, family), (17, "Regular")];
    let storage = 6 + records.len() * 12;
    let mut bytes = vec![0; storage];
    u16_at(&mut bytes, 2, records.len() as u16);
    u16_at(&mut bytes, 4, storage as u16);
    for (i, (id, text)) in records.into_iter().enumerate() {
        let length = (text.encode_utf16().count() * 2) as u16;
        let offset = (bytes.len() - storage) as u16;
        for (field, value) in [3, 1, 0x0409, id, length, offset].into_iter().enumerate() {
            u16_at(&mut bytes, 6 + i * 12 + field * 2, value);
        }
        bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    }
    bytes
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

pub(super) fn pack_sfnt(mut tables: Tables, base: usize) -> Vec<u8> {
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    let count = tables.len() as u16;
    let selector = count.ilog2() as u16;
    let range = (1 << selector) * 16;
    let mut out = vec![0; 12 + usize::from(count) * 16];
    u32_at(&mut out, 0, 0x0001_0000);
    for (offset, value) in [(4, count), (6, range), (8, selector), (10, count * 16 - range)] { u16_at(&mut out, offset, value); }
    let mut head = 0;
    for (i, (tag, bytes)) in tables.into_iter().enumerate() {
        let row = 12 + i * 16;
        let offset = out.len();
        if tag == *b"head" { head = offset; }
        out[row..row + 4].copy_from_slice(&tag);
        u32_at(&mut out, row + 4, checksum(&bytes));
        u32_at(&mut out, row + 8, (base + offset) as u32);
        u32_at(&mut out, row + 12, bytes.len() as u32);
        out.extend(bytes);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    // TTC table offsets are absolute and each face leaves checkSumAdjustment at zero.
    if base == 0 {
        let adjustment = 0xb1b0_afbau32.wrapping_sub(checksum(&out));
        u32_at(&mut out, head + 8, adjustment);
    }
    out
}

pub(super) fn pack_collection<const N: usize>(faces: [Tables; N]) -> Vec<u8> {
    let mut out = vec![0; 12 + N * 4];
    out[..4].copy_from_slice(b"ttcf");
    u32_at(&mut out, 4, 0x0001_0000);
    u32_at(&mut out, 8, N as u32);
    for (i, tables) in faces.into_iter().enumerate() {
        let offset = out.len();
        u32_at(&mut out, 12 + i * 4, offset as u32);
        out.extend(pack_sfnt(tables, offset));
    }
    out
}
