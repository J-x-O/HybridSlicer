//! PNG stack (tar): the `layer` phase turns each layer into a grey PNG; the `file` phase answers
//! with a recipe for a tar file holding `info.json`, `preview.png` and the layers, which the
//! host fills with the encoded layers. An example of a resin `exporter` plugin.
//!
//! The PNGs are compressed with the simplest deflate there is: fixed codes, and repeats of the
//! byte before. Resin layers are long runs of black and white, so that is enough.
use hybridslicer_plugin::{exporter_plugin, json, ExportFile, Params, Recipe};

exporter_plugin!(manifest = "../manifest.json", run = run);

fn run(input: &[u8], p: &Params) -> Result<Vec<u8>, String> {
    let c = p.context();
    match c["phase"].as_str() {
        Some("layer") => {
            let (w, h) = (c["width"].as_u64().unwrap_or(0) as usize, c["height"].as_u64().unwrap_or(0) as usize);
            if input.len() != w * h {
                return Err("the picture isn't width x height".into());
            }
            Ok(png(w, h, 1, input))
        }
        Some("file") => {
            let f = ExportFile::from_bytes(input)?;
            let mut r = Recipe::default();
            let info = json!({"name": f.header["name"], "printer": f.header["printer"], "layer_height": f.header["layer_height"], "layers": f.header["layers"]}).to_string();
            file(&mut r, "info.json", info.len(), |r| {
                r.bytes(info.as_bytes());
            });
            let t = &f.header["thumbnail"];
            if let (Some(rgb), Some(w), Some(h)) = (f.blobs.first().filter(|b| !b.is_empty()), t["width"].as_u64(), t["height"].as_u64()) {
                let pic = png(w as usize, h as usize, 3, rgb);
                file(&mut r, "preview.png", pic.len(), |r| {
                    r.bytes(&pic);
                });
            }
            for (i, size) in f.header["layer_sizes"].as_array().ok_or("no layer sizes")?.iter().enumerate() {
                file(&mut r, &format!("layer{:05}.png", i + 1), size.as_u64().unwrap_or(0) as usize, |r| {
                    r.layer(i);
                });
            }
            r.bytes(&[0u8; 1024]);
            Ok(r.finish())
        }
        _ => Err("unknown phase".into()),
    }
}

/// One file in the tar: its 512-byte header, its data, then zeros up to the next 512 bytes.
fn file(r: &mut Recipe, name: &str, size: usize, data: impl FnOnce(&mut Recipe)) {
    let mut h = [0u8; 512];
    let mut put = |at: usize, s: &[u8]| h[at..at + s.len()].copy_from_slice(s);
    put(0, name.as_bytes());
    put(100, b"0000644\0");
    put(108, b"0000000\0");
    put(116, b"0000000\0");
    put(124, format!("{size:011o}\0").as_bytes());
    put(136, b"00000000000\0");
    put(148, b"        ");
    put(156, b"0");
    put(257, b"ustar\0");
    put(263, b"00");
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    r.bytes(&h);
    data(r);
    r.bytes(&vec![0u8; size.div_ceil(512) * 512 - size]);
}

/// A PNG of 8-bit grey (`channels` 1) or RGB (3) pixels.
fn png(w: usize, h: usize, channels: usize, pixels: &[u8]) -> Vec<u8> {
    let mut rows = Vec::with_capacity(pixels.len() + h);
    for row in pixels.chunks(w * channels) {
        rows.push(0); // no filter
        rows.extend_from_slice(row);
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, if channels == 3 { 2 } else { 0 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib(&rows));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &x in b {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.acc |= (v as u64) << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// A Huffman code, which deflate writes from its highest bit down.
    fn code(&mut self, code: u32, len: u32) {
        self.put(code.reverse_bits() >> (32 - len), len);
    }
    fn literal(&mut self, v: u32) {
        match v {
            0..=143 => self.code(0x30 + v, 8),
            144..=255 => self.code(0x190 + v - 144, 9),
            256..=279 => self.code(v - 256, 7),
            _ => self.code(0xC0 + v - 280, 8),
        }
    }
}

const LEN_BASE: [u32; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];

/// A zlib stream in one fixed-code block: each byte, then repeats of it as copies from one
/// byte back.
fn zlib(data: &[u8]) -> Vec<u8> {
    let mut b = Bits { out: vec![0x78, 0x01], acc: 0, n: 0 };
    b.put(1, 1); // last block
    b.put(1, 2); // fixed codes
    let mut i = 0;
    while i < data.len() {
        let v = data[i];
        b.literal(v as u32);
        i += 1;
        let mut run = data[i..].iter().take_while(|&&x| x == v).count();
        while run >= 3 {
            let l = run.min(258) as u32;
            let k = LEN_BASE.iter().rposition(|&base| base <= l).unwrap();
            b.literal(257 + k as u32);
            b.put(l - LEN_BASE[k], LEN_EXTRA[k]);
            b.code(0, 5); // one byte back
            i += l as usize;
            run -= l as usize;
        }
    }
    b.literal(256);
    if b.n > 0 {
        b.put(0, 8 - b.n);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &x in data {
        s1 = (s1 + x as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    b.out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    b.out
}
