//! The codec as a library of its own, built on this computer and loaded while
//! the program runs. Shackline itself holds none of ETSI's code.

use std::path::Path;

pub(crate) type Reset = unsafe extern "C" fn();
pub(crate) type Decode = unsafe extern "C" fn(*const u8, i32, *mut i16);
pub(crate) type Encode = unsafe extern "C" fn(*const i16, *mut u8);

/// The four entry points of shim.c.
#[derive(Clone, Copy)]
pub(crate) struct Api {
    pub decoder_reset: Reset,
    pub decode: Decode,
    pub coder_reset: Reset,
    pub encode: Encode,
    handle: usize,
}

#[cfg(windows)]
mod system {
    use std::ffi::{CString, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(library: *mut c_void) -> i32;
    }

    pub fn open(path: &Path) -> Result<usize, String> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a zero-terminated path. The library is one this program built.
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() { Err(std::io::Error::last_os_error().to_string()) } else { Ok(handle as usize) }
    }

    pub fn find(handle: usize, name: &str) -> Option<usize> {
        let name = CString::new(name).ok()?;
        // SAFETY: an open library and a zero-terminated name.
        let found = unsafe { GetProcAddress(handle as *mut c_void, name.as_ptr().cast()) };
        (!found.is_null()).then_some(found as usize)
    }

    pub fn close(handle: usize) {
        // SAFETY: the caller keeps nothing found in it.
        unsafe { FreeLibrary(handle as *mut c_void) };
    }
}

#[cfg(unix)]
mod system {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlclose(library: *mut c_void) -> c_int;
        fn dlerror() -> *const c_char;
    }

    /// Resolve everything at once without leaking symbols globally.
    #[cfg(target_os = "macos")]
    const NOW: c_int = 2 | 4;
    #[cfg(not(target_os = "macos"))]
    const NOW: c_int = 2;

    pub fn open(path: &Path) -> Result<usize, String> {
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| "not a usable path")?;
        // SAFETY: a zero-terminated path. The library is one this program built.
        let handle = unsafe { dlopen(path.as_ptr(), NOW) };
        if !handle.is_null() {
            return Ok(handle as usize);
        }
        // SAFETY: null or a zero-terminated message that lasts until the next call.
        let why = unsafe { dlerror() };
        // SAFETY: checked for null.
        Err(if why.is_null() { "cannot be loaded".into() } else { unsafe { CStr::from_ptr(why) }.to_string_lossy().into_owned() })
    }

    pub fn find(handle: usize, name: &str) -> Option<usize> {
        let name = CString::new(name).ok()?;
        // SAFETY: an open library and a zero-terminated name.
        let found = unsafe { dlsym(handle as *mut c_void, name.as_ptr()) };
        (!found.is_null()).then_some(found as usize)
    }

    pub fn close(handle: usize) {
        // SAFETY: the caller keeps nothing found in it.
        unsafe { dlclose(handle as *mut c_void) };
    }
}

impl Api {
    pub fn open(path: &Path) -> Result<Api, String> {
        let handle = system::open(path)?;
        let find = |name: &str| system::find(handle, name).ok_or_else(|| format!("{name} is missing from the codec library"));
        let entries = (|| Ok::<_, String>((find("shackline_decoder_reset")?, find("shackline_decode")?, find("shackline_coder_reset")?, find("shackline_encode")?)))();
        match entries {
            // SAFETY: shim.c defines these with exactly these signatures.
            Ok((a, b, c, d)) => Ok(unsafe {
                Api {
                    decoder_reset: std::mem::transmute::<usize, Reset>(a),
                    decode: std::mem::transmute::<usize, Decode>(b),
                    coder_reset: std::mem::transmute::<usize, Reset>(c),
                    encode: std::mem::transmute::<usize, Encode>(d),
                    handle,
                }
            }),
            Err(e) => {
                system::close(handle);
                Err(e)
            }
        }
    }

    /// Unloads. Nothing may use the entry points afterwards.
    pub fn close(self) {
        system::close(self.handle);
    }
}
