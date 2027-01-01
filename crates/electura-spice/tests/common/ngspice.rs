//! ngspice as the judge: the one inside KiCad, which is installed on this machine.
//!
//! Nothing of it is part of Electura. It is loaded only by tests that are asked for with `--ignored`.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard, OnceLock};

const PLACES: &[&str] = &["/Applications/KiCad/KiCad.app/Contents/Frameworks/libngspice.0.dylib", "/Applications/KiCad/KiCad.app/Contents/PlugIns/sim/libngspice.0.dylib", "/usr/lib/libngspice.so.0", "/usr/lib/x86_64-linux-gnu/libngspice.so.0"];

extern "C" {
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}

#[repr(C)]
struct Vector {
    name: *const c_char,
    kind: c_int,
    flags: i16,
    real: *const f64,
    complex: *const [f64; 2],
    length: c_int,
}

type Say = extern "C" fn(*mut c_char, c_int, *mut c_void) -> c_int;
type Exit = extern "C" fn(c_int, bool, bool, c_int, *mut c_void) -> c_int;

type Circ = unsafe extern "C" fn(*const *const c_char) -> c_int;
type Command = unsafe extern "C" fn(*const c_char) -> c_int;
type Find = unsafe extern "C" fn(*const c_char) -> *const Vector;

pub struct Judge {
    circ: Circ,
    command: Command,
    vector: Find,
}

static SAID: Mutex<String> = Mutex::new(String::new());

extern "C" fn say(text: *mut c_char, _: c_int, _: *mut c_void) -> c_int {
    let t = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    if let Ok(mut s) = SAID.lock() {
        s.push_str(&t);
        s.push('\n');
    }
    0
}

extern "C" fn exit(_: c_int, _: bool, _: bool, _: c_int, _: *mut c_void) -> c_int {
    0
}

fn open() -> Option<Judge> {
    let path = PLACES.iter().find(|p| std::path::Path::new(p).exists())?;
    unsafe {
        let lib = dlopen(CString::new(*path).ok()?.as_ptr(), 1);
        if lib.is_null() {
            return None;
        }
        let get = |name: &str| dlsym(lib, CString::new(name).unwrap().as_ptr());
        let init: unsafe extern "C" fn(Say, Say, Exit, *const c_void, *const c_void, *const c_void, *const c_void) -> c_int = std::mem::transmute(get("ngSpice_Init"));
        init(say, say, exit, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null());
        Some(Judge { circ: std::mem::transmute::<*mut c_void, Circ>(get("ngSpice_Circ")), command: std::mem::transmute::<*mut c_void, Command>(get("ngSpice_Command")), vector: std::mem::transmute::<*mut c_void, Find>(get("ngGet_Vec_Info")) })
    }
}

/// ngspice, for one test at a time: it has one circuit for the whole program.
pub fn judge() -> MutexGuard<'static, Judge> {
    static JUDGE: OnceLock<Option<Mutex<Judge>>> = OnceLock::new();
    let Some(j) = JUDGE.get_or_init(|| open().map(Mutex::new)) else {
        panic!("This test compares with ngspice, which is not on this machine. It comes with KiCad: looked in {}", PLACES.join(", "));
    };
    j.lock().unwrap_or_else(|e| e.into_inner())
}

impl Judge {
    /// Calculate a circuit; `run` is a line like `tran 1u 1m`. Returns the vectors asked for, real and
    /// imaginary part.
    pub fn run(&self, text: &str, run: &str, names: &[&str]) -> Result<Vec<Vec<[f64; 2]>>, String> {
        SAID.lock().unwrap().clear();
        let mut lines: Vec<CString> = vec![CString::new("* a test").unwrap()];
        lines.extend(text.lines().map(|l| CString::new(l).unwrap()));
        lines.push(CString::new(".end").unwrap());
        let mut list: Vec<*const c_char> = lines.iter().map(|l| l.as_ptr()).collect();
        list.push(std::ptr::null());
        let command = |t: &str| unsafe { (self.command)(CString::new(t).unwrap().as_ptr()) };
        command("destroy all");
        command("remcirc");
        unsafe { (self.circ)(list.as_ptr()) };
        command(run);
        let out = names.iter().map(|n| {
            let v = unsafe { (self.vector)(CString::new(*n).unwrap().as_ptr()) };
            if v.is_null() {
                return Err(format!("ngspice has no {n}:\n{}", SAID.lock().unwrap()));
            }
            let v = unsafe { &*v };
            Ok((0..v.length as usize).map(|i| unsafe { if v.real.is_null() { *v.complex.add(i) } else { [*v.real.add(i), 0.0] } }).collect::<Vec<_>>())
        }).collect();
        out
    }

    /// What it said about the last circuit.
    pub fn said(&self) -> String {
        SAID.lock().unwrap().clone()
    }
}
