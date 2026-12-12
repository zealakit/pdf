use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::inspect::inspect_document;
use crate::manipulate::serialize_pdf;
use crate::parser::{decode_stream_bounded, PdfObjId, PdfObject};
use crate::store::PdfDocContext;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizePdfOpts {
    pub preset: Option<String>,
    pub target_dpi: Option<f64>,
    pub jpeg_quality: Option<u8>,
    pub deduplicate_streams: Option<bool>,
    pub prune_unused_objects: Option<bool>,
    pub use_object_streams: Option<bool>,
    pub strip_metadata: Option<bool>,
    pub allow_invalidate_signatures: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizePdfMeta {
    pub original_byte_length: usize,
    pub optimized_byte_length: usize,
    pub savings_ratio: f64,
    pub deduplicated_streams: usize,
    pub downsampled_images: usize,
    pub pruned_objects: usize,
}

fn rewrite_refs(obj: &mut PdfObject, map: &BTreeMap<PdfObjId, PdfObjId>) {
    match obj {
        PdfObject::Ref(num, gen_num) => {
            if let Some(&(n2, g2)) = map.get(&(*num, *gen_num)) {
                *num = n2;
                *gen_num = g2;
            }
        }
        PdfObject::Array(items) => {
            for item in items {
                rewrite_refs(item, map);
            }
        }
        PdfObject::Dict(dict) | PdfObject::Stream { dict, .. } => {
            for val in dict.values_mut() {
                rewrite_refs(val, map);
            }
        }
        _ => {}
    }
}

fn collect_reachable(
    obj: &PdfObject,
    objects: &BTreeMap<PdfObjId, PdfObject>,
    visited: &mut BTreeSet<PdfObjId>,
) {
    match obj {
        PdfObject::Ref(n, g) => {
            let id = (*n, *g);
            if visited.insert(id) {
                if let Some(target) = objects.get(&id) {
                    collect_reachable(target, objects, visited);
                }
            }
        }
        PdfObject::Array(items) => {
            for item in items {
                collect_reachable(item, objects, visited);
            }
        }
        PdfObject::Dict(dict) | PdfObject::Stream { dict, .. } => {
            for val in dict.values() {
                collect_reachable(val, objects, visited);
            }
        }
        _ => {}
    }
}

fn downsample_rgb_box(
    src: &[u8],
    sw: usize,
    sh: usize,
    channels: usize,
    dw: usize,
    dh: usize,
) -> Vec<u8> {
    let mut dst = vec![0u8; dw * dh * channels];
    for dy in 0..dh {
        let sy0 = (dy * sh) / dh;
        let sy1 = (((dy + 1) * sh) / dh).max(sy0 + 1).min(sh);
        for dx in 0..dw {
            let sx0 = (dx * sw) / dw;
            let sx1 = (((dx + 1) * sw) / dw).max(sx0 + 1).min(sw);
            let count = ((sy1 - sy0) * (sx1 - sx0)) as u32;
            for c in 0..channels {
                let mut sum = 0u32;
                for sy in sy0..sy1 {
                    for sx in sx0..sx1 {
                        sum += src[(sy * sw + sx) * channels + c] as u32;
                    }
                }
                dst[(dy * dw + dx) * channels + c] = (sum / count) as u8;
            }
        }
    }
    dst
}

fn is_bitonal_or_fax_image(dict: &BTreeMap<String, PdfObject>) -> bool {
    if dict.get("BitsPerComponent").and_then(|o| o.as_i64()) == Some(1) {
        return true;
    }
    let filter_matches = |name: &str| {
        name == "CCITTFaxDecode" || name == "JBIG2Decode"
    };
    match dict.get("Filter") {
        Some(PdfObject::Name(n)) => filter_matches(n),
        Some(PdfObject::Array(arr)) => arr.iter().any(|o| matches!(o, PdfObject::Name(n) if filter_matches(n))),
        _ => false,
    }
}

pub fn optimize_pdf(
    ctx: &PdfDocContext,
    opts: &OptimizePdfOpts,
) -> Result<(Vec<u8>, OptimizePdfMeta), PdfWasmError> {
    let insp = inspect_document(ctx)?;
    if insp.has_digital_signatures && !opts.allow_invalidate_signatures.unwrap_or(false) {
        return Err(PdfWasmError::incremental_save_unsupported(
            "signed_pdf_requires_override",
            Some("allowInvalidateSignatures"),
        ));
    }

    let original_len = ctx.raw_bytes.len();
    let mut objects = ctx.document.objects.clone();
    let mut trailer = ctx.document.trailer.clone();

    let target_dpi = opts.target_dpi.unwrap_or(match opts.preset.as_deref() {
        Some("archive") => 220.0,
        Some("min-size") => 110.0,
        Some("lossless") => 0.0,
        _ => 150.0,
    });
    let jpeg_quality = opts.jpeg_quality.unwrap_or(82).clamp(20, 98);
    let mut downsampled_images = 0usize;

    // 1. Strip non-essential page metadata (/PieceInfo, /Thumb) and optionally /Info
    for obj in objects.values_mut() {
        if let PdfObject::Dict(dict) = obj {
            if dict.get("Type").and_then(|o| match o {
                PdfObject::Name(n) => Some(n.as_str()),
                _ => None,
            }) == Some("Page")
            {
                dict.remove("PieceInfo");
                dict.remove("Thumb");
            }
        }
    }
    if opts.strip_metadata.unwrap_or(false) {
        trailer.remove("Info");
    }

    // 2. Image DPI downsampling + recompression (preserving 1-bit bi-tonal scans)
    if target_dpi > 0.0 && opts.preset.as_deref() != Some("lossless") {
        let max_edge_px = ((target_dpi / 72.0) * 792.0).round().max(128.0) as usize;
        let ids: Vec<PdfObjId> = objects.keys().copied().collect();
        for id in ids {
            let Some(PdfObject::Stream { dict, data }) = objects.get(&id).cloned() else {
                continue;
            };
            let is_image = dict.get("Subtype").and_then(|o| match o {
                PdfObject::Name(n) => Some(n.as_str()),
                _ => None,
            }) == Some("Image");
            if !is_image || is_bitonal_or_fax_image(&dict) || dict.contains_key("SMask") {
                continue;
            }
            let is_dct = matches!(dict.get("Filter"), Some(PdfObject::Name(n)) if n == "DCTDecode");
            let is_flate = matches!(dict.get("Filter"), Some(PdfObject::Name(n)) if n == "FlateDecode");
            let w = dict
                .get("Width")
                .and_then(|o| o.as_i64())
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            let h = dict
                .get("Height")
                .and_then(|o| o.as_i64())
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            if w == 0
                || h == 0
                || w > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
                || h > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
                || w.saturating_mul(h) > pdf_common::limits::DEFAULT_MAX_IMAGE_PIXELS
                || (w <= max_edge_px && h <= max_edge_px)
            {
                continue;
            }

            let scale = (max_edge_px as f64 / w.max(h) as f64).min(1.0);
            let nw = ((w as f64 * scale).round() as usize).clamp(1, usize::from(u16::MAX));
            let nh = ((h as f64 * scale).round() as usize).clamp(1, usize::from(u16::MAX));

            if is_dct {
                let jpeg_opts = zune_jpeg::zune_core::options::DecoderOptions::default()
                    .set_max_width(pdf_common::limits::DEFAULT_MAX_IMAGE_DIM)
                    .set_max_height(pdf_common::limits::DEFAULT_MAX_IMAGE_DIM);
                let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
                    zune_jpeg::zune_core::bytestream::ZCursor::new(data.as_slice()),
                    jpeg_opts,
                );
                if let Ok(pixels) = decoder.decode() {
                    if let Some(info) = decoder.info() {
                        let channels = info.components as usize;
                        let iw = info.width as usize;
                        let ih = info.height as usize;
                        let expected_len = iw
                            .checked_mul(ih)
                            .and_then(|px| px.checked_mul(channels));
                        if (channels == 1 || channels == 3)
                            && iw > 0
                            && ih > 0
                            && expected_len == Some(pixels.len())
                        {
                            let dscale = (max_edge_px as f64 / iw.max(ih) as f64).min(1.0);
                            let dnw = ((iw as f64 * dscale).round() as usize)
                                .clamp(1, usize::from(u16::MAX));
                            let dnh = ((ih as f64 * dscale).round() as usize)
                                .clamp(1, usize::from(u16::MAX));
                            let down = downsample_rgb_box(&pixels, iw, ih, channels, dnw, dnh);
                            let mut out_jpeg = Vec::new();
                            let color_type = if channels == 3 {
                                jpeg_encoder::ColorType::Rgb
                            } else {
                                jpeg_encoder::ColorType::Luma
                            };
                            let enc = jpeg_encoder::Encoder::new(&mut out_jpeg, jpeg_quality);
                            if enc.encode(&down, dnw as u16, dnh as u16, color_type).is_ok()
                                && out_jpeg.len() < data.len()
                            {
                                let mut new_dict = dict.clone();
                                new_dict.insert("Width".to_string(), PdfObject::Int(dnw as i64));
                                new_dict.insert("Height".to_string(), PdfObject::Int(dnh as i64));
                                new_dict.insert(
                                    "Length".to_string(),
                                    PdfObject::Int(out_jpeg.len() as i64),
                                );
                                objects.insert(
                                    id,
                                    PdfObject::Stream {
                                        dict: new_dict,
                                        data: out_jpeg,
                                    },
                                );
                                downsampled_images += 1;
                            }
                        }
                    }
                }
            } else if is_flate && !dict.contains_key("DecodeParms") {
                if let Ok(raw) = decode_stream_bounded(
                    &dict,
                    &data,
                    id,
                    &ctx.security,
                    false,
                    &crate::ResolvedLimits::default(),
                    &mut 0,
                ) {
                    let channels = match dict.get("ColorSpace") {
                        Some(PdfObject::Name(n)) if n == "DeviceGray" => 1,
                        Some(PdfObject::Name(n)) if n == "DeviceRGB" => 3,
                        _ => 0,
                    };
                    let expected_len = w
                        .checked_mul(h)
                        .and_then(|px| px.checked_mul(channels));
                    if (channels == 1 || channels == 3) && expected_len == Some(raw.len()) {
                        let down = downsample_rgb_box(&raw, w, h, channels, nw, nh);
                        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
                        if enc.write_all(&down).is_ok() {
                            if let Ok(comp) = enc.finish() {
                                if comp.len() < data.len() {
                                    let mut new_dict = dict.clone();
                                    new_dict.insert("Width".to_string(), PdfObject::Int(nw as i64));
                                    new_dict.insert("Height".to_string(), PdfObject::Int(nh as i64));
                                    new_dict.insert(
                                        "Length".to_string(),
                                        PdfObject::Int(comp.len() as i64),
                                    );
                                    objects.insert(
                                        id,
                                        PdfObject::Stream {
                                            dict: new_dict,
                                            data: comp,
                                        },
                                    );
                                    downsampled_images += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. SHA-256 Stream Deduplication
    let mut deduplicated_streams = 0usize;
    if opts.deduplicate_streams.unwrap_or(true) {
        let mut seen: BTreeMap<[u8; 32], PdfObjId> = BTreeMap::new();
        let mut remap: BTreeMap<PdfObjId, PdfObjId> = BTreeMap::new();
        for (&id, obj) in &objects {
            if let PdfObject::Stream { dict, data } = obj {
                let mut hasher = Sha256::new();
                for (k, v) in dict {
                    if k == "Length" {
                        continue;
                    }
                    hasher.update((k.len() as u32).to_be_bytes());
                    hasher.update(k.as_bytes());
                    let serialized = format!("{v:?}");
                    hasher.update((serialized.len() as u32).to_be_bytes());
                    hasher.update(serialized.as_bytes());
                }
                hasher.update((data.len() as u64).to_be_bytes());
                hasher.update(data);
                let digest: [u8; 32] = hasher.finalize().into();
                if let Some(&canon) = seen.get(&digest) {
                    remap.insert(id, canon);
                    deduplicated_streams += 1;
                } else {
                    seen.insert(digest, id);
                }
            }
        }
        if !remap.is_empty() {
            for obj in objects.values_mut() {
                rewrite_refs(obj, &remap);
            }
            for val in trailer.values_mut() {
                rewrite_refs(val, &remap);
            }
            for dup_id in remap.keys() {
                objects.remove(dup_id);
            }
        }
    }

    // 4. Unreachable Object Pruning
    let mut pruned_objects = 0usize;
    if opts.prune_unused_objects.unwrap_or(true) {
        let mut reachable = BTreeSet::new();
        for key in ["Root", "Info"] {
            if let Some(root_ref) = trailer.get(key) {
                collect_reachable(root_ref, &objects, &mut reachable);
            }
        }
        let before = objects.len();
        objects.retain(|id, _| reachable.contains(id));
        pruned_objects = before.saturating_sub(objects.len());
    }

    // 5. Serialize compact PDF (with optional /ObjStm + /Type /XRef packing)
    let out_bytes = if opts.use_object_streams.unwrap_or(true) {
        serialize_compact_pdf(&objects, &trailer)
    } else {
        serialize_pdf(&objects, &trailer)
    };

    let opt_len = out_bytes.len();
    let savings_ratio = if original_len > 0 {
        (original_len as f64 - opt_len as f64) / original_len as f64
    } else {
        0.0
    };

    Ok((
        out_bytes,
        OptimizePdfMeta {
            original_byte_length: original_len,
            optimized_byte_length: opt_len,
            savings_ratio,
            deduplicated_streams,
            downsampled_images,
            pruned_objects,
        },
    ))
}

fn serialize_compact_pdf(
    objects: &BTreeMap<PdfObjId, PdfObject>,
    trailer: &BTreeMap<String, PdfObject>,
) -> Vec<u8> {
    // Re-serialize cleanly via serialize_pdf; if non-stream dict objects >= 4, compress them into /ObjStm
    let mut non_streams: Vec<(u32, PdfObject)> = Vec::new();
    let mut direct_streams: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
    for (&(num, gen_num), obj) in objects {
        if gen_num == 0 && !matches!(obj, PdfObject::Stream { .. }) {
            // Keep Catalog/Pages/Encrypt outside if needed, or safely include all non-stream dicts
            non_streams.push((num, obj.clone()));
        } else {
            direct_streams.insert((num, gen_num), obj.clone());
        }
    }
    if non_streams.len() < 4 {
        return serialize_pdf(objects, trailer);
    }

    // Build /ObjStm body: "<num> <offset> ... <obj1><obj2>..."
    let mut header = String::new();
    let mut body = Vec::new();
    for (num, obj) in &non_streams {
        let mut serialized = Vec::new();
        crate::manipulate::format_pdf_obj(obj, &mut serialized);
        header.push_str(&format!("{num} {} ", body.len()));
        body.extend_from_slice(&serialized);
        body.push(b'\n');
    }
    let mut combined = header.into_bytes();
    let first_offset = combined.len();
    combined.extend_from_slice(&body);

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    if enc.write_all(&combined).is_err() {
        return serialize_pdf(objects, trailer);
    }
    let Ok(compressed) = enc.finish() else {
        return serialize_pdf(objects, trailer);
    };

    let max_id = objects.keys().map(|(n, _)| *n).max().unwrap_or(1);
    let objstm_id = max_id + 1;
    let xref_id = max_id + 2;

    let mut out = Vec::from(&b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n"[..]);
    let mut offsets: BTreeMap<u32, (u8, u64, u16)> = BTreeMap::new();

    for (&(num, gen_num), obj) in &direct_streams {
        let off = out.len() as u64;
        offsets.insert(num, (1, off, gen_num));
        out.extend_from_slice(&format!("{num} {gen_num} obj\n").into_bytes());
        crate::manipulate::format_pdf_obj(obj, &mut out);
        out.extend_from_slice(b"\nendobj\n");
    }

    for (idx, (num, _)) in non_streams.iter().enumerate() {
        offsets.insert(*num, (2, objstm_id as u64, idx as u16));
    }

    let objstm_off = out.len() as u64;
    offsets.insert(objstm_id, (1, objstm_off, 0));
    let mut objstm_dict = BTreeMap::new();
    objstm_dict.insert("Type".to_string(), PdfObject::Name("ObjStm".to_string()));
    objstm_dict.insert("N".to_string(), PdfObject::Int(non_streams.len() as i64));
    objstm_dict.insert("First".to_string(), PdfObject::Int(first_offset as i64));
    objstm_dict.insert("Filter".to_string(), PdfObject::Name("FlateDecode".to_string()));
    objstm_dict.insert("Length".to_string(), PdfObject::Int(compressed.len() as i64));
    out.extend_from_slice(&format!("{objstm_id} 0 obj\n").into_bytes());
    crate::manipulate::format_pdf_obj(
        &PdfObject::Stream {
            dict: objstm_dict,
            data: compressed,
        },
        &mut out,
    );
    out.extend_from_slice(b"\nendobj\n");

    let xref_off = out.len() as u64;
    offsets.insert(xref_id, (1, xref_off, 0));
    let size = xref_id + 1;
    let mut xref_data = Vec::with_capacity(size as usize * 7);
    for id in 0..size {
        if let Some(&(kind, f2, f3)) = offsets.get(&id) {
            xref_data.push(kind);
            xref_data.extend_from_slice(&(f2 as u32).to_be_bytes());
            xref_data.extend_from_slice(&f3.to_be_bytes());
        } else {
            xref_data.push(0);
            xref_data.extend_from_slice(&0u32.to_be_bytes());
            xref_data.extend_from_slice(&0u16.to_be_bytes());
        }
    }

    let mut xref_dict = trailer.clone();
    xref_dict.remove("Prev");
    xref_dict.remove("XRefStm");
    xref_dict.insert("Type".to_string(), PdfObject::Name("XRef".to_string()));
    xref_dict.insert("Size".to_string(), PdfObject::Int(size as i64));
    xref_dict.insert(
        "W".to_string(),
        PdfObject::Array(vec![PdfObject::Int(1), PdfObject::Int(4), PdfObject::Int(2)]),
    );
    xref_dict.insert("Length".to_string(), PdfObject::Int(xref_data.len() as i64));

    out.extend_from_slice(&format!("{xref_id} 0 obj\n").into_bytes());
    crate::manipulate::format_pdf_obj(
        &PdfObject::Stream {
            dict: xref_dict,
            data: xref_data,
        },
        &mut out,
    );
    out.extend_from_slice(b"\nendobj\nstartxref\n");
    out.extend_from_slice(xref_off.to_string().as_bytes());
    out.extend_from_slice(b"\n%%EOF\n");
    out
}
