//! Archivo, the launcher's typeface: measuring, wrapping and drawing.
//! Self-contained pure-Rust TrueType reader & analytical coverage rasterizer.

use crate::canvas::Canvas;
use crate::geometry::Point;
use crate::theme::Rgb;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

/// The instances of Archivo the overlays use (weight, width).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// 500, 100%: running text.
    Regular,
    /// 600, 100%: values.
    SemiBold,
    /// 700, 100%: group titles.
    Bold,
    /// 800, 108%: headings.
    Heading,
    /// Italic 800, 112%: tabs and units.
    ItalicBold,
    /// Italic 900, 118%: the mark and the large figures.
    ItalicBlack,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub face: Face,
    /// The em size, in design units.
    pub size: f32,
}

impl TextStyle {
    pub const fn new(face: Face, size: f32) -> Self {
        Self { face, size }
    }
}

// Verified against every instance by make-fonts.py.
const EM: f32 = 1000.0;
const CAP_HEIGHT: f32 = 686.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphId(u16);

#[inline]
fn u16_be(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

#[inline]
fn i16_be(b: &[u8], at: usize) -> i16 {
    i16::from_be_bytes([b[at], b[at + 1]])
}

#[inline]
fn u32_be(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

struct TrueTypeFont {
    data: &'static [u8],
    cmap: usize,
    hmtx: usize,
    num_hmetrics: usize,
    kern: Option<usize>,
    kern_pairs: usize,
    loca: usize,
    loca_long: bool,
    glyf: usize,
}

impl TrueTypeFont {
    fn parse(data: &'static [u8]) -> Self {
        let num_tables = u16_be(data, 4) as usize;
        let find = |tag: &[u8; 4]| -> Option<usize> {
            (0..num_tables)
                .map(|i| 12 + i * 16)
                .find(|&rec| &data[rec..rec + 4] == tag)
                .map(|rec| u32_be(data, rec + 8) as usize)
        };
        let head = find(b"head").expect("head table");
        let hhea = find(b"hhea").expect("hhea table");
        let hmtx = find(b"hmtx").expect("hmtx table");
        let cmap_tbl = find(b"cmap").expect("cmap table");
        let loca = find(b"loca").expect("loca table");
        let glyf = find(b"glyf").expect("glyf table");
        let loca_long = i16_be(data, head + 50) != 0;
        let num_hmetrics = u16_be(data, hhea + 34) as usize;

        // Locate Unicode format-4 cmap subtable.
        let cmap_subtables = u16_be(data, cmap_tbl + 2) as usize;
        let mut cmap = None;
        for i in 0..cmap_subtables {
            let rec = cmap_tbl + 4 + i * 8;
            let pid = u16_be(data, rec);
            let eid = u16_be(data, rec + 2);
            let sub = cmap_tbl + u32_be(data, rec + 4) as usize;
            if (pid == 3 && eid == 1 || pid == 0) && u16_be(data, sub) == 4 {
                cmap = Some(sub);
                break;
            }
        }
        let cmap = cmap.expect("format 4 cmap subtable");

        // Locate format-0 kern subtable.
        let mut kern = None;
        let mut kern_pairs = 0usize;
        if let Some(kern_tbl) = find(b"kern") {
            let sub_count = u16_be(data, kern_tbl + 2) as usize;
            let mut off = kern_tbl + 4;
            for _ in 0..sub_count {
                let len = u16_be(data, off + 2) as usize;
                let cov = u16_be(data, off + 4);
                if (cov >> 8) == 0 && (cov & 1) != 0 {
                    kern_pairs = u16_be(data, off + 6) as usize;
                    kern = Some(off + 14);
                    break;
                }
                off += len;
            }
        }

        Self { data, cmap, hmtx, num_hmetrics, kern, kern_pairs, loca, loca_long, glyf }
    }

    fn glyph_id(&self, c: char) -> GlyphId {
        let cp = c as u32;
        if cp > 0xFFFF {
            return GlyphId(0);
        }
        let code = cp as u16;
        let seg_count = (u16_be(self.data, self.cmap + 6) / 2) as usize;
        let ends = self.cmap + 14;
        let starts = ends + seg_count * 2 + 2;
        let deltas = starts + seg_count * 2;
        let ranges = deltas + seg_count * 2;
        let mut lo = 0usize;
        let mut hi = seg_count;
        while lo < hi {
            let mid = (lo + hi) / 2;
            if u16_be(self.data, ends + mid * 2) < code {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= seg_count {
            return GlyphId(0);
        }
        let start = u16_be(self.data, starts + lo * 2);
        if code < start {
            return GlyphId(0);
        }
        let delta = i16_be(self.data, deltas + lo * 2);
        let range_off = u16_be(self.data, ranges + lo * 2) as usize;
        if range_off == 0 {
            GlyphId(code.wrapping_add_signed(delta))
        } else {
            let glyph_addr = ranges + lo * 2 + range_off + usize::from(code - start) * 2;
            let raw = u16_be(self.data, glyph_addr);
            if raw == 0 { GlyphId(0) } else { GlyphId(raw.wrapping_add_signed(delta)) }
        }
    }

    fn h_advance_unscaled(&self, id: GlyphId) -> f32 {
        let idx = usize::from(id.0).min(self.num_hmetrics - 1);
        f32::from(u16_be(self.data, self.hmtx + idx * 4))
    }

    fn kern_unscaled(&self, left: GlyphId, right: GlyphId) -> f32 {
        let Some(base) = self.kern else { return 0.0 };
        let key = (u32::from(left.0) << 16) | u32::from(right.0);
        let mut lo = 0usize;
        let mut hi = self.kern_pairs;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let rec = base + mid * 6;
            let pair = u32_be(self.data, rec);
            match pair.cmp(&key) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return f32::from(i16_be(self.data, rec + 4)),
            }
        }
        0.0
    }

    fn glyph_range(&self, id: GlyphId) -> Option<(usize, usize)> {
        let idx = usize::from(id.0);
        let (a, b) = if self.loca_long {
            (
                u32_be(self.data, self.loca + idx * 4) as usize,
                u32_be(self.data, self.loca + (idx + 1) * 4) as usize,
            )
        } else {
            (
                u16_be(self.data, self.loca + idx * 2) as usize * 2,
                u16_be(self.data, self.loca + (idx + 1) * 2) as usize * 2,
            )
        };
        (a < b).then_some((self.glyf + a, self.glyf + b))
    }

    fn collect_segments(&self, id: GlyphId, m: [f32; 6], out: &mut Vec<([f32; 2], [f32; 2])>) {
        let Some((start, _end)) = self.glyph_range(id) else {
            return;
        };
        let n_contours = i16_be(self.data, start);
        if n_contours < 0 {
            let mut at = start + 10;
            loop {
                let flags = u16_be(self.data, at);
                let sub = GlyphId(u16_be(self.data, at + 2));
                at += 4;
                let (dx, dy) = if flags & 0x0001 != 0 {
                    let x = i16_be(self.data, at) as f32;
                    let y = i16_be(self.data, at + 2) as f32;
                    at += 4;
                    (x, y)
                } else {
                    let x = (self.data[at] as i8) as f32;
                    let y = (self.data[at + 1] as i8) as f32;
                    at += 2;
                    (x, y)
                };
                let (a, b, c, d) = if flags & 0x0008 != 0 {
                    let s = f32::from(i16_be(self.data, at)) / 16384.0;
                    at += 2;
                    (s, 0.0, 0.0, s)
                } else if flags & 0x0040 != 0 {
                    let sx = f32::from(i16_be(self.data, at)) / 16384.0;
                    let sy = f32::from(i16_be(self.data, at + 2)) / 16384.0;
                    at += 4;
                    (sx, 0.0, 0.0, sy)
                } else if flags & 0x0080 != 0 {
                    let a = f32::from(i16_be(self.data, at)) / 16384.0;
                    let b = f32::from(i16_be(self.data, at + 2)) / 16384.0;
                    let c = f32::from(i16_be(self.data, at + 4)) / 16384.0;
                    let d = f32::from(i16_be(self.data, at + 6)) / 16384.0;
                    at += 8;
                    (a, b, c, d)
                } else {
                    (1.0, 0.0, 0.0, 1.0)
                };
                // ARGS_ARE_XY_VALUES (0x0002): translate component in parent font space.
                let (tx, ty) = if flags & 0x0002 != 0 { (dx, dy) } else { (0.0, 0.0) };
                let sub_m = [
                    m[0] * a + m[2] * b,
                    m[1] * a + m[3] * b,
                    m[0] * c + m[2] * d,
                    m[1] * c + m[3] * d,
                    m[0] * tx + m[2] * ty + m[4],
                    m[1] * tx + m[3] * ty + m[5],
                ];
                self.collect_segments(sub, sub_m, out);
                if flags & 0x0020 == 0 {
                    break;
                }
            }
            return;
        }
        let n_contours = n_contours as usize;
        if n_contours == 0 {
            return;
        }
        let ends_at = start + 10;
        let end_pts: Vec<usize> = (0..n_contours)
            .map(|i| u16_be(self.data, ends_at + i * 2) as usize)
            .collect();
        let n_pts = end_pts[n_contours - 1] + 1;
        let insn_len = u16_be(self.data, ends_at + n_contours * 2) as usize;
        let mut at = ends_at + n_contours * 2 + 2 + insn_len;

        let mut flags = Vec::with_capacity(n_pts);
        while flags.len() < n_pts {
            let f = self.data[at];
            at += 1;
            flags.push(f);
            if f & 0x08 != 0 {
                let repeat = self.data[at] as usize;
                at += 1;
                flags.extend(std::iter::repeat_n(f, repeat));
            }
        }
        let mut xs = Vec::with_capacity(n_pts);
        let mut x = 0i32;
        for &f in &flags {
            let dx = if f & 0x02 != 0 {
                let d = i32::from(self.data[at]);
                at += 1;
                if f & 0x10 != 0 { d } else { -d }
            } else if f & 0x10 != 0 {
                0
            } else {
                let d = i32::from(i16_be(self.data, at));
                at += 2;
                d
            };
            x += dx;
            xs.push(x as f32);
        }
        let mut ys = Vec::with_capacity(n_pts);
        let mut y = 0i32;
        for &f in &flags {
            let dy = if f & 0x04 != 0 {
                let d = i32::from(self.data[at]);
                at += 1;
                if f & 0x20 != 0 { d } else { -d }
            } else if f & 0x20 != 0 {
                0
            } else {
                let d = i32::from(i16_be(self.data, at));
                at += 2;
                d
            };
            y += dy;
            ys.push(y as f32);
        }

        let xform = |px: f32, py: f32| -> [f32; 2] {
            [m[0] * px + m[2] * py + m[4], m[1] * px + m[3] * py + m[5]]
        };

        let mut contour_start = 0usize;
        for contour_end in end_pts {
            let len = contour_end - contour_start + 1;
            if len >= 2 {
                let pt = |k: usize| -> ([f32; 2], bool) {
                    let i = contour_start + (k % len);
                    (xform(xs[i], ys[i]), flags[i] & 0x01 != 0)
                };
                let (mut cur, first_on) = pt(0);
                let mut idx = 1usize;
                if !first_on {
                    let (last, last_on) = pt(len - 1);
                    if last_on {
                        cur = last;
                        idx = 0;
                    } else {
                        cur = [(cur[0] + last[0]) * 0.5, (cur[1] + last[1]) * 0.5];
                        idx = 0;
                    }
                }
                let start_pt = cur;
                while idx < len {
                    let (p1, on1) = pt(idx);
                    if on1 {
                        out.push((cur, p1));
                        cur = p1;
                        idx += 1;
                    } else if idx + 1 < len {
                        let (p2, on2) = pt(idx + 1);
                        let end = if on2 {
                            idx += 2;
                            p2
                        } else {
                            idx += 1;
                            [(p1[0] + p2[0]) * 0.5, (p1[1] + p2[1]) * 0.5]
                        };
                        flatten_quad(cur, p1, end, 0, out);
                        cur = end;
                    } else {
                        flatten_quad(cur, p1, start_pt, 0, out);
                        cur = start_pt;
                        idx += 1;
                    }
                }
                if (cur[0] - start_pt[0]).abs() > 1e-4 || (cur[1] - start_pt[1]).abs() > 1e-4 {
                    out.push((cur, start_pt));
                }
            }
            contour_start = contour_end + 1;
        }
    }
}

fn flatten_quad(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], depth: u8, out: &mut Vec<([f32; 2], [f32; 2])>) {
    let mid_x = (p0[0] + p2[0]) * 0.5 - p1[0];
    let mid_y = (p0[1] + p2[1]) * 0.5 - p1[1];
    if depth >= 6 || mid_x * mid_x + mid_y * mid_y <= 0.04 {
        out.push((p0, p2));
    } else {
        let p01 = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        let p12 = [(p1[0] + p2[0]) * 0.5, (p1[1] + p2[1]) * 0.5];
        let mid = [(p01[0] + p12[0]) * 0.5, (p01[1] + p12[1]) * 0.5];
        flatten_quad(p0, p01, mid, depth + 1, out);
        flatten_quad(mid, p12, p2, depth + 1, out);
    }
}

impl Face {
    fn font(self) -> &'static TrueTypeFont {
        static FONTS: LazyLock<[TrueTypeFont; 6]> = LazyLock::new(|| {
            [
                TrueTypeFont::parse(include_bytes!("../assets/Regular.ttf")),
                TrueTypeFont::parse(include_bytes!("../assets/SemiBold.ttf")),
                TrueTypeFont::parse(include_bytes!("../assets/Bold.ttf")),
                TrueTypeFont::parse(include_bytes!("../assets/Heading.ttf")),
                TrueTypeFont::parse(include_bytes!("../assets/ItalicBold.ttf")),
                TrueTypeFont::parse(include_bytes!("../assets/ItalicBlack.ttf")),
            ]
        });
        &FONTS[self as usize]
    }
}

enum Mark {
    Glyph(GlyphId),
    Arrow { left: bool },
}

// Accumulate advances in font units. Rounding to output pixels only happens
// at paint time, so changing the output scale cannot change a line break.
#[derive(Clone, Copy)]
struct Pen {
    font: &'static TrueTypeFont,
    unit: f32,
    tracking: f32,
    previous: Option<GlyphId>,
    advance: f32,
}

impl Pen {
    fn new(style: TextStyle) -> Self {
        Self {
            font: style.face.font(),
            unit: style.size.max(0.0) / EM,
            tracking: if style.face == Face::ItalicBlack { -0.01 * EM } else { 0.0 },
            previous: None,
            advance: 0.0,
        }
    }

    fn width(&self) -> f32 {
        self.advance * self.unit
    }

    fn push(&mut self, c: char) -> (Mark, f32) {
        if matches!(c, '←' | '→') {
            let x = self.width();
            self.previous = None;
            self.advance += EM;
            return (Mark::Arrow { left: c == '←' }, x);
        }
        let mut id = self.font.glyph_id(c);
        if id.0 == 0 {
            id = self.font.glyph_id('?');
        }
        if let Some(previous) = self.previous.replace(id) {
            self.advance += self.font.kern_unscaled(previous, id) + self.tracking;
        }
        let x = self.width();
        self.advance += self.font.h_advance_unscaled(id);
        (Mark::Glyph(id), x)
    }
}

/// The width `text` takes, in design units. Digits are all equally wide,
/// so a changing figure does not move what stands beside it.
pub fn measure(text: &str, style: TextStyle) -> f32 {
    let mut pen = Pen::new(style);
    for c in text.chars() {
        pen.push(c);
    }
    pen.width()
}

/// `text` in lines no wider than `width`, broken at spaces. At most
/// `most` lines; the last ends in an ellipsis when text is left over.
pub fn wrap(text: &str, style: TextStyle, width: f32, most: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() && lines.len() < most && width > 0.0 {
        if lines.len() + 1 == most {
            let line = fit(rest, style, width);
            if !line.is_empty() {
                lines.push(line);
            }
            break;
        }

        let mut pen = Pen::new(style);
        let mut end = rest.len();
        let mut space = None;
        for (i, c) in rest.char_indices() {
            if c.is_whitespace() {
                space = Some(i);
            }
            pen.push(c);
            if pen.width() > width {
                // A single long word can span lines. Never split a UTF-8 character.
                end = space.unwrap_or(i);
                break;
            }
        }
        if end == 0 {
            if measure("…", style) <= width {
                lines.push("…".to_owned());
            }
            break;
        }
        lines.push(rest[..end].trim_end().to_owned());
        rest = rest[end..].trim_start();
    }
    lines
}

/// `text`, cut with an ellipsis to fit `width`.
pub fn fit(text: &str, style: TextStyle, width: f32) -> String {
    if measure(text, style) <= width {
        return text.to_owned();
    }
    let mut pen = Pen::new(style);
    let mut cut = None;
    for (i, c) in text.char_indices() {
        let mut ending = pen;
        ending.push('…');
        if ending.width() > width {
            break;
        }
        cut = Some(i);
        pen.push(c);
    }
    cut.map(|end| format!("{}…", text[..end].trim_end())).unwrap_or_default()
}

/// The baseline that centres capitals and digits of `style` on `middle`.
pub fn baseline(middle: f32, style: TextStyle) -> f32 {
    middle + style.size * (CAP_HEIGHT / EM * 0.5)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: Face,
    size_bits: u32,
    glyph: GlyphId,
    quarter: u8,
}

#[derive(Default)]
struct Mask {
    left: i32,
    top: i32,
    width: usize,
    coverage: Vec<u8>,
}

impl Mask {
    fn rasterize(key: Key) -> Self {
        let scale = f32::from_bits(key.size_bits) / EM;
        let shift_x = f32::from(key.quarter) * 0.25;
        let mut segments = Vec::new();
        key.face
            .font()
            .collect_segments(key.glyph, [scale, 0.0, 0.0, -scale, shift_x, 0.0], &mut segments);
        if segments.is_empty() {
            return Self::default();
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (a, b) in &segments {
            min_x = min_x.min(a[0]).min(b[0]);
            min_y = min_y.min(a[1]).min(b[1]);
            max_x = max_x.max(a[0]).max(b[0]);
            max_y = max_y.max(a[1]).max(b[1]);
        }
        let left = min_x.floor() as i32;
        let top = min_y.floor() as i32;
        let width = ((max_x.ceil() as i32) - left).max(1) as usize;
        let height = ((max_y.ceil() as i32) - top).max(1) as usize;
        let mut accum = vec![0.0f32; (width + 1) * height];

        for &(p0, p1) in &segments {
            let x0 = p0[0] - left as f32;
            let y0 = p0[1] - top as f32;
            let x1 = p1[0] - left as f32;
            let y1 = p1[1] - top as f32;
            if (y0 - y1).abs() < 1e-6 {
                continue;
            }
            let dir = if y0 < y1 { 1.0f32 } else { -1.0f32 };
            let (mut sy0, mut sx0, mut sy1, mut sx1) = if y0 < y1 { (y0, x0, y1, x1) } else { (y1, x1, y0, x0) };
            sy0 = sy0.max(0.0);
            sy1 = sy1.min(height as f32);
            if sy0 >= sy1 {
                continue;
            }
            let dx_dy = (sx1 - sx0) / (sy1 - sy0);
            if y0 < y1 && y0 < 0.0 {
                sx0 += (0.0 - y0) * ((x1 - x0) / (y1 - y0));
            } else if y1 < y0 && y1 < 0.0 {
                sx0 += (0.0 - y1) * ((x0 - x1) / (y0 - y1));
            }
            let _ = &mut sx1;
            let row_start = sy0.floor() as usize;
            let row_end = (sy1.ceil() as usize).min(height);
            for row in row_start..row_end {
                let y_lo = sy0.max(row as f32);
                let y_hi = sy1.min((row + 1) as f32);
                if y_lo >= y_hi {
                    continue;
                }
                let dy = (y_hi - y_lo) * dir;
                let rx0 = sx0 + (y_lo - sy0) * dx_dy;
                let rx1 = sx0 + (y_hi - sy0) * dx_dy;
                let (xa, xb) = if rx0 <= rx1 { (rx0, rx1) } else { (rx1, rx0) };
                let xm = (xa + xb) * 0.5;
                let col_a = (xa.floor() as isize).clamp(0, width as isize - 1) as usize;
                let col_b = (xb.floor() as isize).clamp(0, width as isize - 1) as usize;
                if col_a == col_b {
                    let frac = (xm - col_a as f32).clamp(0.0, 1.0);
                    accum[row * (width + 1) + col_a] += dy * (1.0 - frac);
                    accum[row * (width + 1) + col_a + 1] += dy * frac;
                } else {
                    let x_start = xa.max(0.0);
                    let x_end = xb.min(width as f32);
                    let span = (x_end - x_start).max(1e-6);
                    for col in col_a..=col_b {
                        let c0 = x_start.max(col as f32);
                        let c1 = x_end.min((col + 1) as f32);
                        if c1 > c0 {
                            let seg_dy = dy * ((c1 - c0) / span);
                            let mid = (c0 + c1) * 0.5 - col as f32;
                            accum[row * (width + 1) + col] += seg_dy * (1.0 - mid);
                            accum[row * (width + 1) + col + 1] += seg_dy * mid;
                        }
                    }
                }
            }
        }

        let mut coverage = vec![0u8; width * height];
        for row in 0..height {
            let mut winding = 0.0f32;
            for col in 0..width {
                winding += accum[row * (width + 1) + col];
                coverage[row * width + col] = (winding.abs().min(1.0) * 255.0).round() as u8;
            }
        }
        Self { left, top, width, coverage }
    }

    fn paint(&self, canvas: &mut Canvas, x: i32, y: i32, colour: Rgb) {
        if self.width == 0 {
            return;
        }
        if canvas.translucent() {
            for (dy, row) in self.coverage.chunks_exact(self.width).enumerate() {
                let row_y = y.saturating_add(self.top + dy as i32);
                for (dx, &alpha) in row.iter().enumerate() {
                    if alpha != 0 {
                        canvas.back_glyph(x + self.left + dx as i32, row_y, alpha);
                    }
                }
            }
        }
        for (dy, row) in self.coverage.chunks_exact(self.width).enumerate() {
            let row_y = y.saturating_add(self.top + dy as i32);
            for (dx, &alpha) in row.iter().enumerate() {
                if alpha != 0 {
                    canvas.blend(x + self.left + dx as i32, row_y, colour, f32::from(alpha) / 255.0);
                }
            }
        }
    }
}

// The drawing worker reuses masks across panels and colours. Bound both
// memory at high resolutions and the number of tiny masks after resizes.
#[derive(Default)]
struct Cache {
    masks: HashMap<Key, Mask>,
    order: VecDeque<Key>,
    bytes: usize,
}

impl Cache {
    fn paint(&mut self, key: Key, canvas: &mut Canvas, x: i32, y: i32, colour: Rgb) {
        if let Some(mask) = self.masks.get(&key) {
            mask.paint(canvas, x, y, colour);
            return;
        }
        let mask = Mask::rasterize(key);
        mask.paint(canvas, x, y, colour);
        while self.order.len() >= 4096 || self.bytes + mask.coverage.len() > 4 * 1024 * 1024 {
            let Some(old) = self.order.pop_front() else { return };
            self.bytes -= self.masks.remove(&old).unwrap().coverage.len();
        }
        self.bytes += mask.coverage.len();
        self.order.push_back(key);
        self.masks.insert(key, mask);
    }
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
}

// Archivo Latin has ↑ and ↓ only. Match their shaft and flared tip.
fn arrow(canvas: &mut Canvas, at: Point, size: f32, left: bool, colour: Rgb) {
    let shape = [(0.04, -0.04), (0.77, -0.04), (0.71, -0.18), (0.76, -0.18),
                 (0.96, 0.0), (0.76, 0.18), (0.71, 0.18), (0.77, 0.04), (0.04, 0.04)];
    let points = shape.map(|(x, y)| {
        let x = if left { 1.0 - x } else { x };
        Point::new(at.x + x * size, at.y + (y - CAP_HEIGHT / EM * 0.5) * size)
    });
    canvas.polygon(&points, colour);
}

/// Draws `text` with its baseline's left end at `at`; its width.
pub(crate) fn draw(canvas: &mut Canvas, at: Point, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    let scale = canvas.scale();
    let pixels = style.size * scale;
    // Reject invalid sizes before allocating raster buffers.
    if !(pixels > 0.0 && pixels <= 1024.0 && at.x.is_finite() && at.y.is_finite()) {
        return measure(text, style);
    }
    let y = (at.y * scale).round() as i32;
    let mut pen = Pen::new(style);
    CACHE.with_borrow_mut(|cache| {
        for c in text.chars() {
            let (mark, offset) = pen.push(c);
            let x = at.x + offset;
            match mark {
                Mark::Glyph(glyph) => {
                    let quarters = (x * scale * 4.0).round() as i32;
                    let key = Key {
                        face: style.face,
                        size_bits: pixels.to_bits(),
                        glyph,
                        quarter: quarters.rem_euclid(4) as u8,
                    };
                    cache.paint(key, canvas, quarters.div_euclid(4), y, colour);
                }
                Mark::Arrow { left } => arrow(canvas, Point::new(x, at.y), style.size, left, colour),
            }
        }
    });
    pen.width()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size;
    use Face::*;

    const FACES: [Face; 6] = [Regular, SemiBold, Bold, Heading, ItalicBold, ItalicBlack];
    const BODY: TextStyle = TextStyle::new(Regular, 14.5);
    const WHITE: Rgb = Rgb([255; 3]);

    #[test]
    fn numbers_stay_put_and_letters_kern() {
        for face in FACES {
            let style = TextStyle::new(face, 15.5);
            for digit in 0..=9 {
                assert_eq!(measure(&format!("1{digit}.7 ms"), style), measure("10.7 ms", style));
            }
            assert!(measure("To", style) < measure("T", style) + measure("o", style));
            for c in "×°…’“”–↑↓".chars() {
                assert_ne!(face.font().glyph_id(c).0, 0);
            }
        }
    }

    #[test]
    fn draw_keeps_design_advances_at_every_scale() {
        let sample = "AV 61 FPS ↑↓←→ 1280×720 65° café…";
        for scale in [0.82, 1.0, 1.375, 3.0] {
            let mut canvas = Canvas::new(Size::new(320.0, 64.0), scale, Rgb::default());
            for face in FACES {
                for size in [0.25, 13.5, 50.0, 128.0] {
                    let style = TextStyle::new(face, size);
                    let at = Point::new(-0.25, baseline(24.0, style));
                    assert_eq!(canvas.text(at, sample, style, WHITE), measure(sample, style));
                }
            }
        }
    }

    #[test]
    fn capitals_and_digits_centre_on_the_requested_row() {
        for face in FACES {
            let style = TextStyle::new(face, 32.0);
            let mut canvas = Canvas::new(Size::new(80.0, 48.0), 1.0, Rgb::default());
            canvas.text(Point::new(5.0, baseline(24.0, style)), "H0", style, WHITE);
            let picture = canvas.finish(0.0);
            let mut ink = picture.pixels.chunks_exact(80).enumerate()
                .filter(|(_, row)| row.iter().any(|p| p[0] > 127));
            let top = ink.next().unwrap().0;
            let bottom = ink.next_back().unwrap().0 + 1;
            assert!((top + bottom).abs_diff(48) <= 2);
        }
    }

    #[test]
    fn wrap_and_fit_respect_both_limits() {
        let width = measure("GPU in use", BODY);
        assert_eq!(wrap("GPU in use now", BODY, width, 2), ["GPU in use", "now"]);
        let lines = wrap("GPU in use with frame generation enabled", BODY, width, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));
        assert!(lines.iter().all(|line| measure(line, BODY) <= width));
        let word = "résolution×résolution";
        let lines = wrap(word, BODY, width, 10);
        assert_eq!(lines.concat(), word);
        assert!(lines.iter().all(|line| measure(line, BODY) <= width));
        assert_eq!(fit("café now", BODY, measure("café…", BODY)), "café…");
        assert_eq!(fit(word, BODY, measure("…", BODY)), "…");
        assert_eq!(fit("GPU", BODY, 0.5), "");
        assert!(wrap("GPU", BODY, width, 0).is_empty());
    }

    #[test]
    fn empty_text_and_visible_fallbacks() {
        assert_eq!(measure("", BODY), 0.0);
        assert!(fit("", BODY, 20.0).is_empty());
        assert!(wrap("", BODY, 20.0, 1).is_empty());
        let render = |text| {
            let mut canvas = Canvas::new(Size::new(30.0, 30.0), 1.0, Rgb::default());
            canvas.text(Point::new(5.0, 20.0), text, BODY, WHITE);
            canvas.finish(0.0).pixels
        };
        assert_eq!(render("🐈"), render("?"));
        assert_ne!(render("🐈"), render(""));
        assert_ne!(render("←"), render("→"));
        assert_ne!(render("→"), render("?"));
    }
}
