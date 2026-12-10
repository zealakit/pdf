use core::cell::RefCell;

use crate::error::PdfWasmError;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ResultHeader {
    pub status: u32,
    pub out_ptr: u32,
    pub out_len: u32,
    pub meta_ptr: u32,
    pub meta_len: u32,
}

struct LastOutput {
    header: ResultHeader,
    out_buf: Vec<u8>,
    meta_buf: Vec<u8>,
}

thread_local! {
    static LAST_OUTPUT: RefCell<LastOutput> = const {
        RefCell::new(LastOutput {
            header: ResultHeader {
                status: 0,
                out_ptr: 0,
                out_len: 0,
                meta_ptr: 0,
                meta_len: 0,
            },
            out_buf: Vec::new(),
            meta_buf: Vec::new(),
        })
    };
}

const DEFAULT_SHRINK_THRESHOLD_BYTES: usize = 4 * 1024 * 1024;

pub fn shrink_last_output_to(threshold_bytes: usize) {
    LAST_OUTPUT.with(|cell| {
        let mut state = cell.borrow_mut();
        if state.out_buf.capacity() > threshold_bytes {
            state.out_buf = Vec::new();
            state.header.out_ptr = 0;
            state.header.out_len = 0;
        }
        if state.meta_buf.capacity() > threshold_bytes {
            state.meta_buf = Vec::new();
            state.header.meta_ptr = 0;
            state.header.meta_len = 0;
        }
    });
}

pub fn last_output_capacities() -> (usize, usize) {
    LAST_OUTPUT.with(|cell| {
        let state = cell.borrow();
        (state.out_buf.capacity(), state.meta_buf.capacity())
    })
}

#[no_mangle]
pub extern "C" fn shrink_last_output(threshold_bytes: u32) {
    let threshold = if threshold_bytes == 0 {
        DEFAULT_SHRINK_THRESHOLD_BYTES
    } else {
        threshold_bytes as usize
    };
    shrink_last_output_to(threshold);
}

#[no_mangle]
pub extern "C" fn alloc_bytes(len: u32) -> *mut u8 {
    if len == 0 {
        return core::ptr::NonNull::<u8>::dangling().as_ptr();
    }
    if (len as usize) > crate::limits::DEFAULT_MAX_FFI_ALLOC_BYTES {
        return core::ptr::null_mut();
    }
    let boxed = vec![0u8; len as usize].into_boxed_slice();
    Box::into_raw(boxed) as *mut u8
}

#[no_mangle]
pub extern "C" fn dealloc_bytes(ptr: *mut u8, len: u32) {
    if len == 0 || ptr.is_null() {
        return;
    }
    // SAFETY: Caller passes pointer/length previously returned by `alloc_bytes`.
    unsafe {
        let slice = core::ptr::slice_from_raw_parts_mut(ptr, len as usize);
        drop(Box::from_raw(slice));
    }
}

pub fn with_input_bytes<R>(ptr: u32, len: u32, f: impl FnOnce(&[u8]) -> R) -> R {
    if len == 0 || ptr == 0 {
        return f(&[]);
    }
    let slice = core::ptr::slice_from_raw_parts(ptr as *const u8, len as usize);
    // SAFETY: `slice` is valid for `len` bytes during this synchronous FFI call.
    f(unsafe { &*slice })
}

pub fn write_ok(out: Vec<u8>, meta: Vec<u8>) -> u32 {
    LAST_OUTPUT.with(|cell| {
        let mut state = cell.borrow_mut();
        state.out_buf = out;
        state.meta_buf = meta;
        state.header = ResultHeader {
            status: 0,
            out_ptr: state.out_buf.as_ptr() as usize as u32,
            out_len: state.out_buf.len() as u32,
            meta_ptr: state.meta_buf.as_ptr() as usize as u32,
            meta_len: state.meta_buf.len() as u32,
        };
    });
    0
}

pub fn write_err(err: &PdfWasmError) -> u32 {
    let meta = serde_json::to_vec(err).unwrap_or_else(|_| {
        b"{\"code\":\"PDF1004_WASM_TRAP\",\"domain\":\"runtime\",\"recoverable\":false,\"message\":\"Serialization failed\",\"details\":{}}".to_vec()
    });
    LAST_OUTPUT.with(|cell| {
        let mut state = cell.borrow_mut();
        if state.out_buf.capacity() > DEFAULT_SHRINK_THRESHOLD_BYTES {
            state.out_buf = Vec::new();
        } else {
            state.out_buf.clear();
        }
        state.meta_buf = meta;
        state.header = ResultHeader {
            status: 1,
            out_ptr: 0,
            out_len: 0,
            meta_ptr: state.meta_buf.as_ptr() as usize as u32,
            meta_len: state.meta_buf.len() as u32,
        };
    });
    1
}

#[no_mangle]
pub extern "C" fn result_header_ptr() -> *const u32 {
    LAST_OUTPUT.with(|cell| {
        let state = cell.borrow();
        core::ptr::addr_of!(state.header) as *const u32
    })
}
