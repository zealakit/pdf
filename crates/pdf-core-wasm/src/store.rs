use core::cell::RefCell;
use pdf_common::error::{PdfDomain, PdfWasmError};
use serde_json::json;

use crate::decrypt::SecurityContext;
use crate::parser::PdfDocumentModel;

pub struct PdfDocContext {
    pub raw_bytes: Vec<u8>,
    pub document: PdfDocumentModel,
    pub security: SecurityContext,
}

thread_local! {
    static HANDLE_TABLE: RefCell<Vec<Option<PdfDocContext>>> = const { RefCell::new(Vec::new()) };
}

pub fn insert_handle(ctx: PdfDocContext) -> u32 {
    HANDLE_TABLE.with(|cell| {
        let mut table = cell.borrow_mut();
        for (idx, slot) in table.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(ctx);
                return (idx + 1) as u32;
            }
        }
        table.push(Some(ctx));
        table.len() as u32
    })
}

pub fn with_handle<R>(
    handle_id: u32,
    f: impl FnOnce(&PdfDocContext) -> Result<R, PdfWasmError>,
) -> Result<R, PdfWasmError> {
    if handle_id == 0 {
        return Err(disposed_err(handle_id));
    }
    HANDLE_TABLE.with(|cell| {
        let table = cell.borrow();
        let idx = (handle_id - 1) as usize;
        match table.get(idx).and_then(|s| s.as_ref()) {
            Some(ctx) => f(ctx),
            None => Err(disposed_err(handle_id)),
        }
    })
}

pub fn with_handle_mut<R>(
    handle_id: u32,
    f: impl FnOnce(&mut PdfDocContext) -> Result<R, PdfWasmError>,
) -> Result<R, PdfWasmError> {
    if handle_id == 0 {
        return Err(disposed_err(handle_id));
    }
    HANDLE_TABLE.with(|cell| {
        let mut table = cell.borrow_mut();
        let idx = (handle_id - 1) as usize;
        match table.get_mut(idx).and_then(|s| s.as_mut()) {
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
            if handle_id == 0 {
                return Err(disposed_err(handle_id));
            }
            let idx = (handle_id - 1) as usize;
            let ctx = table
                .get(idx)
                .and_then(|s| s.as_ref())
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
    if first_id == 0 {
        return Err(disposed_err(first_id));
    }
    if second_id == 0 {
        return Err(disposed_err(second_id));
    }
    HANDLE_TABLE.with(|cell| {
        let table = cell.borrow();
        let a = table
            .get((first_id - 1) as usize)
            .and_then(|s| s.as_ref())
            .ok_or_else(|| disposed_err(first_id))?;
        let b = table
            .get((second_id - 1) as usize)
            .and_then(|s| s.as_ref())
            .ok_or_else(|| disposed_err(second_id))?;
        f(a, b)
    })
}

pub fn remove_handle(handle_id: u32) -> Result<(), PdfWasmError> {
    if handle_id == 0 {
        return Err(disposed_err(handle_id));
    }
    HANDLE_TABLE.with(|cell| {
        let mut table = cell.borrow_mut();
        let idx = (handle_id - 1) as usize;
        match table.get_mut(idx) {
            Some(slot) if slot.is_some() => {
                *slot = None;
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
