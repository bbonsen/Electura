//! For plugins written in Rust: what stands between [`plugin!`](crate::plugin) and Electura.
//!
//! ```ignore
//! electura_plugin::plugin!("plugin.json", answer);
//!
//! fn answer(event: &Value) -> Result<Value, String> {
//!     let list = host("bom", json!({}))?;
//!     Ok(json!({ "message": format!("{} lines", list.as_array().map_or(0, Vec::len)) }))
//! }
//! ```
//!
//! An `Err` is shown to the user as it is, with the name of the plugin.

use serde_json::{json, Value};

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "electura")]
extern "C" {
    #[link_name = "host"]
    fn electura_host(ptr: *const u8, len: usize) -> *mut u8;
}

/// Run a command of Electura, such as `bom` or `design.parts`. One that works on a design gets the one
/// that is open when `args` names none, if the plugin may read it. `design` gives the design itself.
#[cfg(target_arch = "wasm32")]
pub fn host(cmd: &str, args: Value) -> Result<Value, String> {
    let request = json!({ "cmd": cmd, "args": args }).to_string();
    // SAFETY: the host reads the request, and answers in room it took with `el_alloc`, which is ours now.
    let reply = unsafe {
        let at = electura_host(request.as_ptr(), request.len());
        let len = u32::from_le_bytes(std::ptr::read_unaligned(at.cast())) as usize;
        Vec::from_raw_parts(at, len + 4, len + 4)
    };
    let mut reply: Value = serde_json::from_slice(&reply[4..]).map_err(|e| e.to_string())?;
    match reply["error"].as_str() {
        Some(e) => Err(e.to_string()),
        None => Ok(reply["ok"].take()),
    }
}

/// Outside Electura there is nobody to ask.
#[cfg(not(target_arch = "wasm32"))]
pub fn host(cmd: &str, _args: Value) -> Result<Value, String> {
    Err(format!("'{cmd}' can only be run inside Electura"))
}

/// Room for a request. The plugin frees it when it has read the request.
pub fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// Answer the request at `ptr`.
///
/// # Safety
/// `ptr` and `len` are of room that [`alloc`] gave and nobody has freed.
pub unsafe fn call(ptr: *mut u8, len: usize, answer: fn(&Value) -> Result<Value, String>) -> *mut u8 {
    let request = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    let reply = match serde_json::from_slice(&request) {
        Ok(event) => answer(&event),
        Err(e) => Err(e.to_string()),
    };
    let reply = match reply {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    }
    .to_string();
    let mut out = (reply.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(reply.as_bytes());
    // The last answer stays where it is until the next one.
    static mut LAST: Vec<u8> = Vec::new();
    let last = &raw mut LAST;
    *last = out;
    (*last).as_mut_ptr()
}

/// Make a plugin of a function: `plugin!("plugin.json", answer)`. The description, a file beside the
/// source, goes into the module, which is then complete.
#[macro_export]
macro_rules! plugin {
    ($description:literal, $answer:path) => {
        #[cfg_attr(target_arch = "wasm32", link_section = "electura-plugin")]
        #[used]
        static DESCRIPTION: [u8; include_bytes!($description).len()] = *include_bytes!($description);

        #[no_mangle]
        pub extern "C" fn el_alloc(len: usize) -> *mut u8 {
            $crate::guest::alloc(len)
        }

        /// # Safety
        /// Electura gives the room that it asked for with `el_alloc`.
        #[no_mangle]
        pub unsafe extern "C" fn el_call(ptr: *mut u8, len: usize) -> *mut u8 {
            $crate::guest::call(ptr, len, $answer)
        }
    };
}
