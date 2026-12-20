//! Writing sliced resin prints to files a printer can read.

use super::raster::LayerImage;
use super::{ResinJob, ResinResult};
use crate::slicing::Progress;
use rayon::prelude::*;
use std::io::Write;
use std::path::Path;
use craft_zip::Compression;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResinFormat {
    /// Zip of plain pictures plus a settings file (open, widely readable).
    Sl1,
    /// Zip of plain pictures with a simple JSON description.
    PngZip,
    /// Chitu-style binary file for printers that read `.ctb`.
    Ctb,
    /// Elegoo `.goo` (version 3.0, or 5.1 for the Jupiter 2).
    Goo,
    /// Anycubic Photon Workshop files (`.pwmx`, `.pwmb`, `.pm5s`, ...), and the
    /// newer zip-based ones (`.pm7m`, `.pwsz`, `.pp1`, ...).
    Anycubic,
    /// NanoDLP plate (`.nanodlp`): a zip of numbered layer pictures. Exposure and
    /// movement come from the printer's own profile in NanoDLP.
    NanoDlp,
    /// LUMEN (`.lumen`), the Open Resin Alliance's open format.
    Lumen,
}

impl ResinFormat {
    pub const ALL: [ResinFormat; 7] = [ResinFormat::Sl1, ResinFormat::PngZip, ResinFormat::Ctb, ResinFormat::Goo, ResinFormat::Anycubic, ResinFormat::NanoDlp, ResinFormat::Lumen];
    pub fn label(self) -> &'static str {
        match self {
            ResinFormat::Sl1 => "SL1 (zip of layers + settings)",
            ResinFormat::PngZip => "PNG stack (zip)",
            ResinFormat::Ctb => "CTB (kind set on the printer, test print first)",
            ResinFormat::Goo => "GOO (kind set on the printer, test print first)",
            ResinFormat::Anycubic => "Anycubic Photon Workshop (.pwmx and kin, test print first)",
            ResinFormat::NanoDlp => "NanoDLP plate (settings from the printer, test print first)",
            ResinFormat::Lumen => "LUMEN (open format, test print first)",
        }
    }
    /// The format for a file extension like `goo`, if we can write it.
    pub fn from_extension(ext: &str) -> Option<ResinFormat> {
        let ext = ext.trim_start_matches('.').to_lowercase();
        if super::anycubic::is_known(&ext) {
            return Some(ResinFormat::Anycubic);
        }
        Self::ALL.into_iter().find(|f| f.extension() == ext)
    }
    pub fn extension(self) -> &'static str {
        match self {
            ResinFormat::Sl1 => "sl1",
            ResinFormat::PngZip => "zip",
            ResinFormat::Ctb => "ctb",
            ResinFormat::Goo => "goo",
            ResinFormat::Anycubic => super::anycubic::DEFAULT_EXT,
            ResinFormat::NanoDlp => "nanodlp",
            ResinFormat::Lumen => "lumen",
        }
    }
    /// The extension to save with, which for Anycubic depends on the machine.
    pub fn extension_for(self, printer: &crate::profiles::ResinPrinter) -> &'static str {
        match self {
            ResinFormat::Anycubic => super::anycubic::extension_for_printer(&printer.format, &printer.name),
            f => f.extension(),
        }
    }
}

/// An 8-bit PNG with fast compression (craft-png), as every printer file and picture uses.
pub fn encode_png(width: u32, height: u32, pixels: &[u8], layout: craft_png::Layout) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(pixels.len() / 16 + 64);
    craft_png::write_8bit(&mut out, width, height, layout, pixels).map_err(|e| e.to_string())?;
    Ok(out)
}

fn layer_png(img: &LayerImage, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; width as usize * height as usize];
    img.decode(&mut buf);
    encode_png(width, height, &buf, craft_png::Layout::Gray)
}

fn write_zip_of_layers(
    path: &Path,
    res: &ResinResult,
    extras: Vec<(String, Vec<u8>)>,
    name_for: impl Fn(usize) -> String + Sync,
    progress: &Progress,
) -> Result<(), String> {
    let spec = res.spec.ok_or("Slice the plate first.")?;
    crate::save::write_with(path, |file| {
        let mut zip = craft_zip::Writer::to_writer(std::io::BufWriter::new(file));
        for (name, bytes) in extras {
            zip.add(&name, &bytes, Compression::Deflated).map_err(|e| e.to_string())?;
        }
        let n = res.layers.len();
        for start in (0..n).step_by(64) {
            if progress.cancelled() {
                return Err(crate::save::CANCELLED.into());
            }
            let end = (start + 64).min(n);
            let pngs: Result<Vec<Vec<u8>>, String> = (start..end)
                .into_par_iter()
                .map(|i| layer_png(&res.layers[i], spec.width, spec.height))
                .collect();
            for (k, png) in pngs?.into_iter().enumerate() {
                // PNG is already compressed, so it's stored as-is.
                zip.add(&name_for(start + k), &png, Compression::Stored).map_err(|e| e.to_string())?;
            }
            progress.set(end as f32 / n as f32 * 0.95, "Saving layers");
        }
        zip.finish_into().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())
    })
}

fn sl1_config(job: &ResinJob, res: &ResinResult) -> String {
    let p = &job.process;
    let m = &job.material;
    let stem = safe_name(&job.name);
    let fast = res.stats.len();
    format!(
        "action = print\njobDir = {stem}\nexpTime = {:.2}\nexpTimeFirst = {:.2}\nexpUserProfile = 0\nfileCreationTimestamp = 2026-01-01 at 00:00:00 UTC\nhollow = 0\nlayerHeight = {:.3}\nmaterialName = {}\nnumFade = {}\nnumFast = {}\nnumSlow = 0\nprintProfile = {}\nprintTime = {:.0}\nprinterModel = SL1\nprinterProfile = {}\nprinterVariant = default\nprusaSlicerVersion = HybridSlicer {}\nusedMaterial = {:.2}\n",
        m.exposure,
        m.bottom_exposure,
        p.layer_height,
        m.name,
        p.bottom_layers,
        fast,
        p.name,
        res.total_time,
        job.printer.name,
        env!("CARGO_PKG_VERSION"),
        res.volume_ml,
    )
}

fn manifest(job: &ResinJob, res: &ResinResult) -> String {
    let mv = job.process.layer_move(false);
    let p = &job.process;
    let m = &job.material;
    let layers: Vec<serde_json::Value> = res
        .stats
        .iter()
        .map(|s| serde_json::json!({ "z": s.z, "exposure_s": s.exposure, "area_mm2": s.area_mm2 }))
        .collect();
    let mut doc = serde_json::json!({
        "generator": format!("HybridSlicer {}", env!("CARGO_PKG_VERSION")),
        "printer": job.printer.name,
        "resolution": [job.printer.res_x, job.printer.res_y],
        "size_mm": [job.printer.size_x, job.printer.size_y],
        "layer_height_mm": p.layer_height,
        "anti_alias": p.aa_samples(&job.printer),
        "bottom_layers": p.bottom_layers,
        "exposure_s": m.exposure,
        "bottom_exposure_s": m.bottom_exposure,
        "lift_mm": p.lift_height,
        "lift_speed_mm_min": p.lift_speed,
        "retract_speed_mm_min": p.retract_speed,
        "light_off_s": p.light_off,
        "volume_ml": res.volume_ml,
        "print_time_s": res.total_time,
        "layers": layers,
    });
    // Only written when used, so manifests of one-part moves stay as they were.
    let extra = [
        ("lift2_mm", mv.lift2),
        ("lift2_speed_mm_min", if mv.lift2 > 0.0 { mv.lift_speed2 } else { 0.0 }),
        ("retract2_mm", mv.retract2),
        ("retract2_speed_mm_min", if mv.retract2 > 0.0 { mv.retract_speed2 } else { 0.0 }),
        ("wait_after_cure_s", mv.rest_after_cure),
        ("wait_after_lift_s", mv.rest_after_lift),
    ];
    for (key, v) in extra {
        if v > 0.0 {
            doc[key] = v.into();
        }
    }
    doc.to_string()
}

fn safe_name(s: &str) -> String {
    let c: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if c.is_empty() { "print".into() } else { c }
}

/// RGB picture (width, height, data) for the file's built-in previews.
pub type Thumbnail = (u32, u32, Vec<u8>);

pub fn export(
    path: &Path,
    format: ResinFormat,
    job: &ResinJob,
    res: &ResinResult,
    thumb: Option<&Thumbnail>,
    progress: &Progress,
) -> Result<(), String> {
    if res.layers.is_empty() {
        return Err("Slice the plate first.".into());
    }
    match format {
        ResinFormat::Sl1 => {
            let stem = safe_name(&job.name);
            let mut extras = vec![("config.ini".to_string(), sl1_config(job, res).into_bytes())];
            if let Some((w, h, rgb)) = thumb {
                if let Ok(png) = encode_png(*w, *h, rgb, craft_png::Layout::Rgb) {
                    extras.push((format!("thumbnail/thumbnail{w}x{h}.png"), png));
                }
            }
            write_zip_of_layers(path, res, extras, move |i| format!("{stem}{i:05}.png"), progress)
        }
        ResinFormat::PngZip => {
            let mut extras = vec![("manifest.json".to_string(), manifest(job, res).into_bytes())];
            if let Some((w, h, rgb)) = thumb {
                if let Ok(png) = encode_png(*w, *h, rgb, craft_png::Layout::Rgb) {
                    extras.push(("preview.png".into(), png));
                }
            }
            write_zip_of_layers(path, res, extras, |i| format!("layers/{i:05}.png"), progress)
        }
        ResinFormat::Ctb => write_ctb(path, job, res, thumb, progress),
        ResinFormat::Goo => super::goo::write(path, job, res, thumb, progress),
        ResinFormat::Anycubic => super::anycubic::write(path, job, res, thumb, progress),
        ResinFormat::Lumen => super::lumen::write(path, job, res, thumb, progress),
        ResinFormat::NanoDlp => {
            let mut extras = vec![("meta.json".to_string(), nanodlp_meta().into_bytes()), ("info.json".to_string(), nanodlp_info(res).into_bytes())];
            if let Some(t) = thumb {
                // A 200 x 100 picture of the plate.
                if let Ok(png) = encode_png(200, 100, &fit_rgb(t, 200, 100), craft_png::Layout::Rgb) {
                    extras.push(("3d.png".into(), png));
                }
            }
            // Layers count from 1, without leading zeros.
            write_zip_of_layers(path, res, extras, |i| format!("{}.png", i + 1), progress)
        }
    }
}

// --------------------------------------------------------------- NanoDLP

/// What made the file. Without a profile in the file, NanoDLP prints it with the
/// printer's own resin profile.
fn nanodlp_meta() -> String {
    serde_json::json!({
        "FormatVersion": 1,
        "Distro": "generic",
        "Program": "HybridSlicer",
        "Version": env!("CARGO_PKG_VERSION"),
        "OS": std::env::consts::OS,
        "Arch": std::env::consts::ARCH,
        "Profile": false,
    })
    .to_string()
}

/// Per layer: the lit area in mm², its largest and smallest separate part, how many
/// parts, and the lit pixel bounds, which NanoDLP uses to work out resin use.
fn nanodlp_info(res: &ResinResult) -> String {
    let Some(spec) = res.spec else { return "[]".into() };
    let px = spec.pixel_area_mm2();
    let rows: Vec<serde_json::Value> = res
        .layers
        .par_iter()
        .map(|l| {
            let parts = super::raster::find_islands(&l.spans(spec.width, spec.height), None);
            let areas: Vec<f64> = parts.iter().map(|p| p.area_px as f64 * px).collect();
            let (min_x, min_y, max_x, max_y) = if l.lit > 0.0 { (l.bbox[0], l.bbox[1], l.bbox[2], l.bbox[3]) } else { (0, 0, 0, 0) };
            serde_json::json!({
                "TotalSolidArea": l.lit * px,
                "LargestArea": areas.iter().copied().fold(0.0, f64::max),
                "SmallestArea": areas.iter().copied().reduce(f64::min).unwrap_or(0.0),
                "MinX": min_x,
                "MinY": min_y,
                "MaxX": max_x,
                "MaxY": max_y,
                "AreaCount": areas.len(),
            })
        })
        .collect();
    serde_json::Value::Array(rows).to_string()
}

/// A thumbnail fitted into `w` x `h`, keeping its shape, on black.
pub(super) fn fit_rgb((tw, th, rgb): &Thumbnail, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 3) as usize];
    if *tw == 0 || *th == 0 {
        return out;
    }
    let scale = (w as f32 / *tw as f32).min(h as f32 / *th as f32);
    let (sw, sh) = ((*tw as f32 * scale) as u32, (*th as f32 * scale) as u32);
    let (ox, oy) = ((w - sw.min(w)) / 2, (h - sh.min(h)) / 2);
    for y in 0..sh.min(h) {
        for x in 0..sw.min(w) {
            let (sx, sy) = (((x as f32 / scale) as u32).min(tw - 1), ((y as f32 / scale) as u32).min(th - 1));
            let from = ((sy * tw + sx) * 3) as usize;
            let to = (((oy + y) * w + ox + x) * 3) as usize;
            out[to..to + 3].copy_from_slice(&rgb[from..from + 3]);
        }
    }
    out
}

// ------------------------------------------------------------------- CTB

const CTB_MAGIC: u32 = 0x12FD_0086;
const HEADER_SIZE: u32 = 112;
const PARAMS_SIZE: u32 = 60;
const SLICER_SIZE: u32 = 80;
const PREVIEW_HEADER: u32 = 32;
const LAYER_HEADER: u32 = 36;

pub(super) struct Buf(pub(super) Vec<u8>);
impl Buf {
    pub(super) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(super) fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(super) fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
}

fn rle7_run(out: &mut Vec<u8>, gray: u8, run: u64) {
    if run == 0 {
        return;
    }
    let code = gray >> 1;
    let mut left = run;
    while left > 0 {
        let stride = left.min(0x0fff_ffff);
        left -= stride;
        if stride == 1 {
            out.push(code);
            continue;
        }
        out.push(code | 0x80);
        if stride <= 0x7f {
            out.push(stride as u8);
        } else if stride <= 0x3fff {
            out.push((stride >> 8) as u8 | 0x80);
            out.push(stride as u8);
        } else if stride <= 0x1f_ffff {
            out.push((stride >> 16) as u8 | 0xc0);
            out.push((stride >> 8) as u8);
            out.push(stride as u8);
        } else {
            out.push((stride >> 24) as u8 | 0xe0);
            out.push((stride >> 16) as u8);
            out.push((stride >> 8) as u8);
            out.push(stride as u8);
        }
    }
}

/// Encode a layer the way the CTB format stores it.
pub fn encode_rle7(img: &LayerImage) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.data.len() + 16);
    let mut value = 0u8;
    let mut run = 0u64;
    for (v, n) in img.runs() {
        // Neighbouring greys can fall into the same 7-bit code; merge them.
        if run > 0 && v >> 1 == value >> 1 {
            run += n;
        } else {
            rle7_run(&mut out, value, run);
            value = v;
            run = n;
        }
    }
    rle7_run(&mut out, value, run);
    out
}

/// Read back what `encode_rle7` wrote. Used to verify exports.
#[cfg(test)]
pub fn decode_rle7(data: &[u8], out: &mut [u8]) {
    let mut i = 0usize;
    let mut pos = 0usize;
    while i < data.len() {
        let b = data[i];
        i += 1;
        let gray7 = b & 0x7f;
        let gray = if gray7 == 0 { 0 } else { (gray7 << 1) | 1 };
        let mut stride = 1usize;
        if b & 0x80 != 0 {
            let c = data[i];
            i += 1;
            if c & 0x80 == 0 {
                stride = c as usize;
            } else if c & 0xc0 == 0x80 {
                stride = ((c & 0x3f) as usize) << 8 | data[i] as usize;
                i += 1;
            } else if c & 0xe0 == 0xc0 {
                stride = ((c & 0x1f) as usize) << 16 | (data[i] as usize) << 8 | data[i + 1] as usize;
                i += 2;
            } else {
                stride = ((c & 0x0f) as usize) << 24 | (data[i] as usize) << 16 | (data[i + 1] as usize) << 8 | data[i + 2] as usize;
                i += 3;
            }
        }
        out[pos..pos + stride].fill(gray);
        pos += stride;
    }
}

/// Small colour picture in the format's 15-bit layout, with every pixel written.
pub(super) fn ctb_preview(thumb: Option<&Thumbnail>, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 2) as usize);
    for y in 0..h {
        for x in 0..w {
            let (r, g, b) = match thumb {
                Some((tw, th, rgb)) => {
                    let sx = (x * *tw / w) as usize;
                    let sy = (y * *th / h) as usize;
                    let i = (sx + sy * *tw as usize) * 3;
                    (rgb[i] as u16, rgb[i + 1] as u16, rgb[i + 2] as u16)
                }
                None => (40, 44, 52),
            };
            let v = (r >> 3) << 11 | (g >> 3) << 6 | (b >> 3);
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

fn write_ctb(path: &Path, job: &ResinJob, res: &ResinResult, thumb: Option<&Thumbnail>, progress: &Progress) -> Result<(), String> {
    if job.printer.ctb != crate::profiles::CtbKind::V3 {
        return super::ctb::write(path, job, res, thumb, progress);
    }
    let spec = res.spec.ok_or("Slice the plate first.")?;
    let p = &job.process;
    let m = &job.material;
    let n = res.layers.len() as u32;
    let machine = job.printer.name.as_bytes();
    let (bm, nm) = (p.layer_move(true), p.layer_move(false));

    let (big_w, big_h) = (400u32, 300u32);
    let (small_w, small_h) = (200u32, 125u32);
    let big = ctb_preview(thumb, big_w, big_h);
    let small = ctb_preview(thumb, small_w, small_h);

    let big_off = HEADER_SIZE;
    let big_data = big_off + PREVIEW_HEADER;
    let small_off = big_data + big.len() as u32;
    let small_data = small_off + PREVIEW_HEADER;
    let params_off = small_data + small.len() as u32;
    let slicer_off = params_off + PARAMS_SIZE;
    let machine_off = slicer_off + SLICER_SIZE;
    let table_off = machine_off + machine.len() as u32;
    let data_off = table_off + n * LAYER_HEADER;

    progress.set(0.1, "Packing layers");
    let encoded: Vec<Vec<u8>> = res.layers.par_iter().map(encode_rle7).collect();
    let total_bytes: u64 = encoded.iter().map(|e| e.len() as u64).sum();
    if data_off as u64 + total_bytes > u32::MAX as u64 {
        return Err("This print is too large for the CTB format.".into());
    }

    let mut f = Buf(Vec::with_capacity((data_off as u64 + total_bytes) as usize));
    // Header.
    f.u32(CTB_MAGIC);
    f.u32(3);
    f.f32(spec.size_x);
    f.f32(spec.size_y);
    f.f32(job.printer.height);
    f.u32(0);
    f.u32(0);
    f.f32(res.stats.last().map(|s| s.z).unwrap_or(0.0));
    f.f32(p.layer_height);
    f.f32(m.exposure);
    f.f32(m.bottom_exposure);
    f.f32(p.light_off);
    f.u32(p.bottom_layers);
    f.u32(spec.width);
    f.u32(spec.height);
    f.u32(big_off);
    f.u32(table_off);
    f.u32(n);
    f.u32(small_off);
    f.u32(res.total_time as u32);
    f.u32(1);
    f.u32(params_off);
    f.u32(PARAMS_SIZE);
    f.u32(spec.samples);
    f.u16(255);
    f.u16(255);
    f.u32(0); // no encryption
    f.u32(slicer_off);
    f.u32(SLICER_SIZE);
    debug_assert_eq!(f.0.len() as u32, HEADER_SIZE);

    // Previews.
    for (w, h, data_at, data) in [(big_w, big_h, big_data, &big), (small_w, small_h, small_data, &small)] {
        f.u32(w);
        f.u32(h);
        f.u32(data_at);
        f.u32(data.len() as u32);
        for _ in 0..4 {
            f.u32(0);
        }
        f.0.extend_from_slice(data);
    }

    // Print parameters. Lift heights are the whole way up, both parts together.
    f.f32(bm.lift_total());
    f.f32(bm.lift_speed);
    f.f32(nm.lift_total());
    f.f32(nm.lift_speed);
    f.f32(p.retract_speed);
    f.f32(res.volume_ml);
    f.f32(res.weight_g);
    f.f32(res.cost);
    f.f32(bm.rest_before_cure);
    f.f32(nm.rest_before_cure);
    f.u32(p.bottom_layers);
    for _ in 0..4 {
        f.u32(0);
    }

    // Slicer details: the second part of the lift and of the way down, and the
    // rest at the top. A speed only counts when its part has a height.
    let second = |h: f32, v: f32| if h > 0.0 { v } else { 0.0 };
    f.f32(bm.lift2);
    f.f32(second(bm.lift2, bm.lift_speed2));
    f.f32(nm.lift2);
    f.f32(second(nm.lift2, nm.lift_speed2));
    f.f32(nm.retract2);
    f.f32(second(nm.retract2, nm.retract_speed2));
    f.f32(nm.rest_after_lift);
    f.u32(machine_off);
    f.u32(machine.len() as u32);
    f.u32(0x0f);
    f.u32(0);
    f.u32(1); // per-layer settings on
    f.u32(0);
    f.u32(spec.samples);
    f.u32(0x0100_0000);
    for _ in 0..5 {
        f.u32(0);
    }
    f.0.extend_from_slice(machine);

    // Layer table, then the layer data it points to.
    let mut at = data_off;
    for (i, data) in encoded.iter().enumerate() {
        let s = &res.stats[i];
        f.f32(s.z);
        f.f32(s.exposure);
        f.f32(s.moved(p.layer_move((i as u32) < p.bottom_layers)).rest_before_cure);
        f.u32(at);
        f.u32(data.len() as u32);
        for _ in 0..4 {
            f.u32(0);
        }
        at += data.len() as u32;
    }
    for data in &encoded {
        f.0.extend_from_slice(data);
    }
    progress.set(0.9, "Saving file");
    crate::save::write(path, &f.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mesh::{make_box, Mesh};
    use crate::profiles::Catalogue;
    use crate::resin::{slice, ResinJob};
    use glam::{Mat4, Vec3};
    use std::sync::Arc;

    fn result() -> (ResinJob, ResinResult) {
        let cat = Catalogue::builtin();
        let m = make_box(Vec3::new(10.0, 8.0, 1.0)).transformed(&Mat4::from_translation(Vec3::new(20.0, 20.0, 0.0)));
        let job = ResinJob {
            solid: Arc::new(m),
            negative: Arc::new(Mesh::default()),
            printer: cat.resin_printers[0].clone(),
            material: cat.resins[0].clone(),
            process: crate::profiles::ResinProcess { layer_height: 0.1, ..Default::default() },
            name: "Test part".into(),
        };
        let r = slice(&job, None, &Progress::default()).unwrap();
        (job, r)
    }

    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }

    #[test]
    fn rle7_round_trip() {
        let mut pix = vec![0u8; 100_000];
        pix[500..600].fill(255);
        pix[700] = 128;
        pix[20_000..90_000].fill(255);
        let img = LayerImage::from_rows(1000, &pix);
        let enc = encode_rle7(&img);
        assert!(enc.len() < 40);
        let mut out = vec![9u8; pix.len()];
        decode_rle7(&enc, &mut out);
        for (a, b) in pix.iter().zip(&out) {
            assert!((*a as i32 - *b as i32).abs() <= 1, "{a} {b}");
        }
    }

    #[test]
    fn ctb_header_points_at_real_data() {
        let (job, res) = result();
        let dir = std::env::temp_dir().join(format!("lf_ctb_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.ctb");
        export(&path, ResinFormat::Ctb, &job, &res, None, &Progress::default()).unwrap();
        let b = std::fs::read(&path).unwrap();
        assert_eq!(u32_at(&b, 0), CTB_MAGIC);
        assert_eq!(u32_at(&b, 52), job.printer.res_x);
        assert_eq!(u32_at(&b, 56), job.printer.res_y);
        let table = u32_at(&b, 64) as usize;
        let count = u32_at(&b, 68) as usize;
        assert_eq!(count, res.layers.len());
        let mut lit_seen = 0.0f64;
        for i in 0..count {
            let off = table + i * LAYER_HEADER as usize;
            let z = f32::from_le_bytes(b[off..off + 4].try_into().unwrap());
            assert!((z - res.stats[i].z).abs() < 1e-3);
            let at = u32_at(&b, off + 12) as usize;
            let size = u32_at(&b, off + 16) as usize;
            assert!(at + size <= b.len());
            let mut out = vec![0u8; job.printer.res_x as usize * job.printer.res_y as usize];
            decode_rle7(&b[at..at + size], &mut out);
            lit_seen += out.iter().filter(|v| **v > 127).count() as f64;
        }
        let expected: f64 = res.layers.iter().map(|l| l.lit).sum();
        assert!((lit_seen - expected).abs() / expected < 0.02, "{lit_seen} vs {expected}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn anycubic_files_have_consistent_tables_for_every_version() {
        let (mut job, res) = result();
        let be = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        for (ext, version) in [("pws", 1usize), ("pwmx", 516), ("pm3n", 517), ("pm5s", 518)] {
            job.printer.format = ext.into();
            let dir = std::env::temp_dir().join(format!("lf_aff_{ext}_{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("t.{ext}"));
            export(&path, ResinFormat::Anycubic, &job, &res, None, &Progress::default()).unwrap();
            let b = std::fs::read(&path).unwrap();
            assert_eq!(&b[0..8], b"ANYCUBIC");
            assert_eq!(be(&b, 12), version);
            let header = be(&b, 20);
            assert_eq!(&b[header..header + 6], b"HEADER");
            // resolution sits 44 bytes into the header body
            assert_eq!(be(&b, header + 16 + 44) as u32, job.printer.res_x);
            let layers_at = be(&b, 36);
            assert_eq!(&b[layers_at..layers_at + 8], b"LAYERDEF");
            assert_eq!(be(&b, layers_at + 16), res.layers.len());
            let images = be(&b, if version >= 516 { 48 } else { 44 });
            // every layer points inside the file and the last one ends exactly at its end
            let mut end = images;
            for i in 0..res.layers.len() {
                let e = layers_at + 20 + i * 32;
                assert_eq!(be(&b, e), end, "{ext} layer {i} address");
                end += be(&b, e + 4);
            }
            assert_eq!(end, b.len(), "{ext}");
            std::fs::remove_dir_all(dir).ok();
        }
    }

    #[test]
    fn goo_file_has_the_layout_and_every_layer_reads_back() {
        let (job, res) = result();
        let dir = std::env::temp_dir().join(format!("lf_goo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.goo");
        export(&path, ResinFormat::Goo, &job, &res, None, &Progress::default()).unwrap();
        let b = std::fs::read(&path).unwrap();
        assert_eq!(&b[0..4], b"V3.0");
        assert_eq!(&b[4..12], &[7, 0, 0, 0, 0x44, 0x4C, 0x50, 0]);
        let be32 = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap());
        assert_eq!(be32(195_310) as usize, res.layers.len());
        assert_eq!(u16::from_be_bytes([b[195_314], b[195_315]]) as u32, job.printer.res_x);
        assert_eq!(be32(195_470), 195_477);
        let (w, h) = (job.printer.res_x as usize, job.printer.res_y as usize);
        let mut at = 195_477usize;
        let mut lit = 0.0f64;
        for i in 0..res.layers.len() {
            let z = f32::from_be_bytes(b[at + 6..at + 10].try_into().unwrap());
            assert!((z - res.stats[i].z).abs() < 1e-3);
            assert_eq!(&b[at + 64..at + 66], &[0x0D, 0x0A]);
            let len = be32(at + 66) as usize;
            let data = &b[at + 70..at + 70 + len];
            assert_eq!(&b[at + 70 + len..at + 72 + len], &[0x0D, 0x0A]);
            let mut px = vec![0u8; w * h];
            crate::resin::goo::decode_layer(data, &mut px).unwrap();
            let mut want = vec![0u8; w * h];
            res.layers[i].decode(&mut want);
            assert_eq!(px, want, "layer {i}");
            lit += px.iter().filter(|v| **v > 127).count() as f64;
            at += 72 + len;
        }
        assert!(lit > 0.0);
        // Footer: three zero bytes and the magic again, then nothing.
        assert_eq!(b.len(), at + 11);
        assert_eq!(&b[at + 3..], &[7, 0, 0, 0, 0x44, 0x4C, 0x50, 0]);
        std::fs::remove_dir_all(dir).ok();
    }

    /// A process with every rest and both parts of every move set to values that stand out.
    pub(crate) fn two_stage_job() -> (ResinJob, ResinResult) {
        let (mut job, _) = result();
        let p = &mut job.process;
        p.bottom_layers = 2;
        p.light_off = 1.5;
        p.bottom_light_off = Some(2.5);
        p.wait_after_cure = 0.75;
        p.bottom_wait_after_cure = 1.25;
        p.wait_after_lift = 0.5;
        p.bottom_wait_after_lift = 3.0;
        p.bottom_lift_height = 2.0;
        p.bottom_lift_speed = 30.0;
        p.bottom_lift_height2 = 5.0;
        p.bottom_lift_speed2 = 150.0;
        p.lift_height = 1.5;
        p.lift_speed = 45.0;
        p.lift_height2 = 4.0;
        p.lift_speed2 = 210.0;
        p.retract_speed = 240.0;
        p.retract_height2 = 1.0;
        p.retract_speed2 = 36.0;
        let res = slice(&job, None, &Progress::default()).unwrap();
        (job, res)
    }

    fn le_f32s(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    fn written(path: &Path, format: ResinFormat, job: &ResinJob, res: &ResinResult) -> Vec<u8> {
        export(path, format, job, res, None, &Progress::default()).unwrap();
        std::fs::read(path).unwrap()
    }

    #[test]
    fn ctb_carries_rests_and_both_parts_of_the_move() {
        let (job, res) = two_stage_job();
        let dir = std::env::temp_dir().join(format!("hsc_ctb2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = written(&dir.join("t.ctb"), ResinFormat::Ctb, &job, &res);
        let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        assert_eq!(f(44), 1.5);
        let params = u32_at(&b, 84) as usize;
        // Whole lift heights, then the light-off of bottom and normal layers.
        assert_eq!(&b[params..params + 16], &le_f32s(&[7.0, 30.0, 5.5, 45.0])[..]);
        assert_eq!(&b[params + 32..params + 40], &le_f32s(&[2.5, 1.5])[..]);
        let slicer = u32_at(&b, 104) as usize;
        assert_eq!(&b[slicer..slicer + 28], &le_f32s(&[5.0, 150.0, 4.0, 210.0, 1.0, 36.0, 0.5])[..]);
        let table = u32_at(&b, 64) as usize;
        assert_eq!(f(table + 8), 2.5, "bottom layer light-off");
        assert_eq!(f(table + 5 * LAYER_HEADER as usize + 8), 1.5, "normal layer light-off");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn goo_carries_rests_and_both_parts_of_the_move() {
        let (job, res) = two_stage_job();
        let dir = std::env::temp_dir().join(format!("hsc_goo2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = written(&dir.join("t.goo"), ResinFormat::Goo, &job, &res);
        let be = |v: &[f32]| v.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
        let find = |pat: &[u8], from: usize, to: usize| b[from..to].windows(pat.len()).position(|w| w == pat).map(|i| i + from);
        // Wait-time mode, the light-off delay, then the six rests.
        let mut rests = vec![1u8];
        rests.extend(be(&[1.5, 1.25, 3.0, 2.5, 0.75, 0.5, 1.5]));
        assert!(find(&rests, 0, 195_477).is_some(), "header rests");
        // First parts of lift and way down (bottom, normal), then the second parts.
        let moves = be(&[2.0, 30.0, 1.5, 45.0, 6.0, 240.0, 4.5, 240.0, 5.0, 150.0, 4.0, 210.0, 1.0, 36.0, 1.0, 36.0]);
        assert!(find(&moves, 0, 195_477).is_some(), "header moves");
        // Each layer record: light-off, after cure, after lift, before cure, then the moves.
        let mut at = 195_477usize;
        for i in 0..res.layers.len() {
            let (rest, mv) = if i < 2 { ([2.5, 1.25, 3.0, 2.5], [2.0, 30.0, 5.0, 150.0, 6.0, 240.0, 1.0, 36.0]) } else { ([1.5, 0.75, 0.5, 1.5], [1.5, 45.0, 4.0, 210.0, 4.5, 240.0, 1.0, 36.0]) };
            assert_eq!(&b[at + 14..at + 30], &be(&rest)[..], "layer {i} rests");
            assert_eq!(&b[at + 30..at + 62], &be(&mv)[..], "layer {i} moves");
            let len = u32::from_be_bytes(b[at + 66..at + 70].try_into().unwrap()) as usize;
            at += 72 + len;
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn anycubic_carries_the_rest_and_both_parts_of_the_lift() {
        let (mut job, res) = two_stage_job();
        job.printer.format = "pm5s".into();
        let dir = std::env::temp_dir().join(format!("hsc_aff2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = written(&dir.join("t.pm5s"), ResinFormat::Anycubic, &job, &res);
        let at = |o: usize| u32_at(&b, o) as usize;
        let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let header = at(20) + 16;
        assert_eq!(f(header + 12), 1.5, "wait before cure");
        assert_eq!(f(header + 24), 5.5, "whole lift height");
        assert_eq!(u32_at(&b, header + 80), 1, "two-part lift flag");
        let extra = at(40);
        assert_eq!(&b[extra..extra + 5], b"EXTRA");
        let s = |v: f32| v / 60.0;
        let mut want = 2u32.to_le_bytes().to_vec();
        want.extend(le_f32s(&[2.0, s(30.0), s(36.0), 5.0, s(150.0), s(240.0)]));
        want.extend(2u32.to_le_bytes());
        want.extend(le_f32s(&[1.5, s(45.0), s(36.0), 4.0, s(210.0), s(240.0)]));
        assert_eq!(&b[extra + 16..extra + 72], &want[..]);
        let layers = at(36) + 20;
        assert_eq!(f(layers + 8), 7.0, "bottom layer lift");
        assert_eq!(f(layers + 5 * 32 + 8), 5.5, "normal layer lift");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn one_part_moves_leave_the_second_part_empty() {
        let (mut job, res) = result();
        job.printer.format = "pm5s".into();
        let dir = std::env::temp_dir().join(format!("hsc_one_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = written(&dir.join("t.pm5s"), ResinFormat::Anycubic, &job, &res);
        let header = u32_at(&b, 20) as usize + 16;
        assert_eq!(u32_at(&b, header + 80), 0);
        let extra = u32_at(&b, 40) as usize + 16;
        assert_eq!(&b[extra + 12..extra + 24], &[0u8; 12]);
        let g = written(&dir.join("t.goo"), ResinFormat::Goo, &job, &res);
        // First layer record: no rests besides the light-off, and no second parts.
        let rec = 195_477 + 14;
        assert_eq!(&g[rec + 4..rec + 16], &[0u8; 12]);
        assert_eq!(&g[rec + 24..rec + 32], &[0u8; 8]);
        assert_eq!(&g[rec + 40..rec + 48], &[0u8; 8]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn goo_layer_packing_handles_greys_and_long_runs() {
        let mut pix = vec![0u8; 200_000];
        pix[10..40].fill(255);
        pix[40..60].fill(120); // grey, then a small step
        pix[60..70].fill(125);
        pix[100] = 3;
        pix[50_000..150_000].fill(255);
        let img = LayerImage::from_rows(1000, &pix);
        let enc = crate::resin::goo::encode_layer(&img);
        let mut out = vec![7u8; pix.len()];
        crate::resin::goo::decode_layer(&enc, &mut out).unwrap();
        assert_eq!(out, pix);
        let mut bad = enc.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(crate::resin::goo::decode_layer(&bad, &mut out).is_err());
    }

    #[test]
    fn sl1_holds_every_layer_as_a_readable_picture() {
        let (job, res) = result();
        let dir = std::env::temp_dir().join(format!("lf_sl1_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.sl1");
        export(&path, ResinFormat::Sl1, &job, &res, None, &Progress::default()).unwrap();
        let file = std::fs::read(&path).unwrap();
        let mut zip = craft_zip::Archive::open(&file, craft_zip::Limits { max_entries: 10_000, max_total_bytes: 1 << 30 }).unwrap();
        assert_eq!(zip.len(), res.layers.len() + 1);
        let cfg = String::from_utf8(zip.read("config.ini", 1 << 20).unwrap().unwrap()).unwrap();
        assert!(cfg.contains("layerHeight = 0.100"));
        let bytes = zip.read("Test_part00003.png", 1 << 28).unwrap().unwrap();
        let dec = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = dec.read_info().unwrap();
        assert_eq!(reader.info().width, job.printer.res_x);
        assert_eq!(reader.info().height, job.printer.res_y);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn nanodlp_holds_numbered_layers_and_their_areas() {
        let (job, res) = result();
        let dir = std::env::temp_dir().join(format!("lf_nanodlp_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.nanodlp");
        assert_eq!(ResinFormat::from_extension("nanodlp"), Some(ResinFormat::NanoDlp));
        let thumb: Thumbnail = (40, 30, vec![200; 40 * 30 * 3]);
        export(&path, ResinFormat::NanoDlp, &job, &res, Some(&thumb), &Progress::default()).unwrap();
        let file = std::fs::read(&path).unwrap();
        let mut zip = craft_zip::Archive::open(&file, craft_zip::Limits { max_entries: 10_000, max_total_bytes: 1 << 30 }).unwrap();
        let n = res.layers.len();
        assert_eq!(zip.len(), n + 3);
        let meta: serde_json::Value = serde_json::from_slice(&zip.read("meta.json", 1 << 20).unwrap().unwrap()).unwrap();
        assert_eq!(meta["FormatVersion"], 1);
        assert_eq!(meta["Profile"], false);
        let info: serde_json::Value = serde_json::from_slice(&zip.read("info.json", 1 << 24).unwrap().unwrap()).unwrap();
        let rows = info.as_array().unwrap();
        assert_eq!(rows.len(), n);
        // A 10 x 8 mm block (a little less low down, where the elephant foot fix pulls it in),
        // in one part, the same area the slicer counted.
        let area = rows[3]["TotalSolidArea"].as_f64().unwrap();
        assert!(area > 75.0 && area < 81.0, "{area}");
        assert!((area - res.stats[3].area_mm2 as f64).abs() < 0.1, "{area} vs {}", res.stats[3].area_mm2);
        assert_eq!(rows[3]["AreaCount"], 1);
        // Parts count the pixels more than half lit, the total adds up the greys too.
        assert!((rows[3]["LargestArea"].as_f64().unwrap() - area).abs() / area < 0.02);
        // Layers from 1.png to n.png, each the screen's size, the same pixels as sliced.
        assert!(zip.read("0.png", 1 << 28).unwrap().is_none());
        assert!(zip.read(&format!("{}.png", n + 1), 1 << 28).unwrap().is_none());
        let bytes = zip.read(&format!("{n}.png"), 1 << 28).unwrap().unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (job.printer.res_x, job.printer.res_y));
        let mut got = vec![0u8; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut got).unwrap();
        let mut want = vec![0u8; got.len()];
        res.layers[n - 1].decode(&mut want);
        assert!(got == want, "the last layer reads back differently");
        let preview = zip.read("3d.png", 1 << 20).unwrap().unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(preview)).read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (200, 100));
        std::fs::remove_dir_all(dir).ok();
    }
}
