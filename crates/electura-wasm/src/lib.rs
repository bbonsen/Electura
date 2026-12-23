//! WebAssembly entry points. The module needs no imports and no generated bindings: the page
//! passes a JSON request in linear memory and reads a JSON reply back (see `ui/src/core.js`).
//!
//! * `el_alloc(len)` reserves `len` bytes for the request and returns their address.
//! * `el_call(ptr, len)` runs the request, frees it, and returns the address of the reply:
//!   a little-endian `u32` byte length followed by the UTF-8 JSON.
//! * `el_free(ptr, len)` releases a reply (`len` includes the 4-byte length prefix).

fn leak(bytes: Vec<u8>) -> *mut u8 {
    let mut boxed = bytes.into_boxed_slice();
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    ptr
}

#[no_mangle]
pub extern "C" fn el_alloc(len: usize) -> *mut u8 {
    leak(vec![0u8; len])
}

/// # Safety
/// `ptr` and `len` must describe a buffer returned by `el_alloc` or `el_call`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn el_free(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// # Safety
/// `ptr` and `len` must describe a buffer returned by `el_alloc(len)`, filled with the request.
#[no_mangle]
pub unsafe extern "C" fn el_call(ptr: *mut u8, len: usize) -> *mut u8 {
    let input = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    let reply = electura_api::call_json(&String::from_utf8_lossy(&input));
    let mut out = Vec::with_capacity(reply.len() + 4);
    out.extend_from_slice(&(reply.len() as u32).to_le_bytes());
    out.extend_from_slice(reply.as_bytes());
    leak(out)
}
