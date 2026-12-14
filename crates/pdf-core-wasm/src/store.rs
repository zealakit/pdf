use core::cell::RefCell;
use std::collections::BTreeMap;
use pdf_common::error::{PdfDomain, PdfWasmError};
use serde::Deserialize;
use serde_json::json;

use crate::decrypt::SecurityContext;
use crate::parser::PdfDocumentModel;

pub struct PdfDocContext {
    pub raw_bytes: Vec<u8>,
    pub document: PdfDocumentModel,
    pub security: SecurityContext,
}

struct HandleSlot {
    generation: u16,
    ctx: Option<PdfDocContext>,
}

thread_local! {
    static HANDLE_TABLE: RefCell<Vec<HandleSlot>> = const { RefCell::new(Vec::new()) };
}

#[inline]
fn encode_handle(generation: u16, idx: usize) -> u32 {
    (u32::from(generation) << 16) | ((idx as u32) & 0xFFFF)
}

#[inline]
fn decode_handle(handle_id: u32) -> Result<(u16, usize), PdfWasmError> {
    let gen = (handle_id >> 16) as u16;
    let idx = (handle_id & 0xFFFF) as usize;
    if gen == 0 {
        return Err(disposed_err(handle_id));
    }
    Ok((gen, idx))
}

pub fn insert_handle(ctx: PdfDocContext) -> u32 {
    HANDLE_TABLE.with(|cell| {
        let mut table = cell.borrow_mut();
        for (idx, slot) in table.iter_mut().enumerate() {
            if slot.ctx.is_none() && idx < 0x10000 {
                slot.generation = slot.generation.wrapping_add(1).max(1);
                slot.ctx = Some(ctx);
                return encode_handle(slot.generation, idx);
            }
        }
        let idx = table.len();
        if idx >= 0x10000 {
            return 0;
        }
        table.push(HandleSlot {
            generation: 1,
            ctx: Some(ctx),
        });
        encode_handle(1, idx)
    })
}

pub fn with_handle<R>(
    handle_id: u32,
    f: impl FnOnce(&PdfDocContext) -> Result<R, PdfWasmError>,
) -> Result<R, PdfWasmError> {
    let (gen, idx) = decode_handle(handle_id)?;
    HANDLE_TABLE.with(|cell| {
        let table = cell.borrow();
        match table.get(idx).filter(|s| s.generation == gen).and_then(|s| s.ctx.as_ref()) {
            Some(ctx) => f(ctx),
            None => Err(disposed_err(handle_id)),
        }
    })
}

pub fn with_handle_mut<R>(
    handle_id: u32,
    f: impl FnOnce(&mut PdfDocContext) -> Result<R, PdfWasmError>,
) -> Result<R, PdfWasmError> {
    let (gen, idx) = decode_handle(handle_id)?;
    HANDLE_TABLE.with(|cell| {
        let mut table = cell.borrow_mut();
        match table.get_mut(idx).filter(|s| s.generation == gen).and_then(|s| s.ctx.as_mut()) {
            Some(ctx) => f(ctx),
            None => Err(disposed_err(handle_id)),
        }
    })
}

pub fn with_handles<R>(
    handle_ids: &[u32],
    f: impl FnOnce(&[&PdfDocContext]) -> Result<R, PdfWasmError>,
) -> Result<R, PdfWasmError> {
    HANDLE_TABLE.with(|cell| {
        let table = cell.borrow();
        let mut refs = Vec::with_capacity(handle_ids.len());
        for &handle_id in handle_ids {
            let (gen, idx) = decode_handle(handle_id)?;
            let ctx = table
                .get(idx)
                .filter(|s| s.generation == gen)
                .and_then(|s| s.ctx.as_ref())
                .ok_or_else(|| disposed_err(handle_id))?;
            refs.push(ctx);
        }
        f(&refs)
    })
}

pub fn with_two_handles<R>(
    first_id: u32,
    second_id: u32,
    f: impl FnOnce(&PdfDocContext, &PdfDocContext) -> Result<R, PdfWasmError>,
) -> Result<R, PdfWasmError> {
    let (g1, i1) = decode_handle(first_id)?;
    let (g2, i2) = decode_handle(second_id)?;
    HANDLE_TABLE.with(|cell| {
        let table = cell.borrow();
        let a = table
            .get(i1)
            .filter(|s| s.generation == g1)
            .and_then(|s| s.ctx.as_ref())
            .ok_or_else(|| disposed_err(first_id))?;
        let b = table
            .get(i2)
            .filter(|s| s.generation == g2)
            .and_then(|s| s.ctx.as_ref())
            .ok_or_else(|| disposed_err(second_id))?;
        f(a, b)
    })
}

pub fn remove_handle(handle_id: u32) -> Result<(), PdfWasmError> {
    let (gen, idx) = decode_handle(handle_id)?;
    HANDLE_TABLE.with(|cell| {
        let mut table = cell.borrow_mut();
        match table.get_mut(idx) {
            Some(slot) if slot.generation == gen && slot.ctx.is_some() => {
                slot.ctx = None;
                Ok(())
            }
            _ => Err(disposed_err(handle_id)),
        }
    })
}

fn disposed_err(handle_id: u32) -> PdfWasmError {
    PdfWasmError::new(
        "PDF1008_HANDLE_DISPOSED",
        PdfDomain::Runtime,
        false,
        format!("PDF document handle {handle_id} has been disposed."),
        json!({ "handleId": handle_id }),
    )
}

thread_local! {
    static STAGED_BLOBS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

pub fn clear_staged_blobs() {
    STAGED_BLOBS.with(|cell| cell.borrow_mut().clear());
}

pub fn push_staged_blob(bytes: Vec<u8>) -> u32 {
    STAGED_BLOBS.with(|cell| {
        let mut blobs = cell.borrow_mut();
        let idx = blobs.len();
        blobs.push(bytes);
        idx as u32
    })
}

fn take_staged_blob(idx: usize) -> Option<Vec<u8>> {
    STAGED_BLOBS.with(|cell| {
        let mut blobs = cell.borrow_mut();
        blobs.get_mut(idx).map(core::mem::take)
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BytesOrBlob {
    Blob {
        #[serde(rename = "__blob")]
        blob_idx: usize,
    },
    Array(Vec<u8>),
}

pub fn deserialize_bytes_or_blob<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match BytesOrBlob::deserialize(deserializer)? {
        BytesOrBlob::Blob { blob_idx } => take_staged_blob(blob_idx)
            .ok_or_else(|| serde::de::Error::custom(format!("Missing binary blob {blob_idx}"))),
        BytesOrBlob::Array(v) => Ok(v),
    }
}

pub fn deserialize_opt_bytes_or_blob<'de, D>(deserializer: D) -> Result<Option<Vec<u8>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match Option::<BytesOrBlob>::deserialize(deserializer)? {
        None => Ok(None),
        Some(BytesOrBlob::Blob { blob_idx }) => take_staged_blob(blob_idx)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom(format!("Missing binary blob {blob_idx}"))),
        Some(BytesOrBlob::Array(v)) => Ok(Some(v)),
    }
}

pub fn deserialize_opt_font_map<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, Vec<u8>>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match Option::<BTreeMap<String, BytesOrBlob>>::deserialize(deserializer)? {
        None => Ok(None),
        Some(map) => {
            let mut out = BTreeMap::new();
            for (k, v) in map {
                let bytes = match v {
                    BytesOrBlob::Blob { blob_idx } => take_staged_blob(blob_idx).ok_or_else(|| {
                        serde::de::Error::custom(format!("Missing binary blob {blob_idx}"))
                    })?,
                    BytesOrBlob::Array(arr) => arr,
                };
                out.insert(k, bytes);
            }
            Ok(Some(out))
        }
    }
}
