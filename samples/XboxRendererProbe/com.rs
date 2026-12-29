//! Calls through COM interfaces and entry points that the bindings of the framework do not have.
//!
//! The slots and structure layouts of this sample were compared with the headers of the Windows
//! SDK 10.0.26100 (`offsetof` on the C vtables, `sizeof` and `offsetof` on the structures).

use crate::results::{check, Failure, Result};
use ferroui_microcom::{ComPtr, Guid, HResult, IUnknown, Interface};
use std::ffi::{c_void, CStr};
use windows_sys::Win32::Foundation::{GetLastError, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
};

pub type Raw = *mut c_void;

/// The method at `$slot` of the vtable of `$object`, as a function of the type `$signature`. The
/// caller states the interface the object has, its slot and the exact signature.
macro_rules! method {
    ($object:expr, $slot:expr, $signature:ty) => {{
        let this: $crate::com::Raw = $object.as_raw().cast();
        let vtable = *this.cast::<*const *const std::ffi::c_void>();
        std::mem::transmute::<*const std::ffi::c_void, $signature>(*vtable.add($slot))
    }};
}
pub(crate) use method;

pub trait HResultContext<T> {
    /// Names the call that returned the failure.
    fn call(self, name: &str) -> Result<T>;
}

impl<T> HResultContext<T> for std::result::Result<T, HResult> {
    fn call(self, name: &str) -> Result<T> {
        self.map_err(|error| Failure::hresult(name, error.0))
    }
}

pub trait Present<T> {
    /// Names the call that succeeded without returning an object.
    fn present(self, name: &str) -> Result<T>;
}

impl<T> Present<T> for Option<T> {
    fn present(self, name: &str) -> Result<T> {
        self.ok_or_else(|| Failure::new(format!("{name} returned no object")))
    }
}

pub fn guid(text: &str) -> Guid {
    Guid::parse(text).expect("a constant identifier of this sample")
}

/// Runs `create`, which writes a counted reference to its argument and returns an HRESULT.
///
/// # Safety
/// On success `create` must write null or a counted reference to an object with the interface `T`.
pub unsafe fn create<T: Interface>(
    name: &str,
    create: impl FnOnce(*mut Raw) -> i32,
) -> Result<ComPtr<T>> {
    let mut raw = std::ptr::null_mut();
    check(name, create(&mut raw))?;
    // SAFETY: the contract of this function.
    unsafe { ComPtr::from_raw(raw.cast::<T>()) }.present(name)
}

/// The object as the interface `iid`, which has no binding.
pub fn query(object: &IUnknown, name: &str, iid: &str) -> Result<ComPtr<IUnknown>> {
    let iid = guid(iid);
    // SAFETY: a live object, an identifier of this frame and the place of one pointer.
    unsafe { create(name, |out| object.query_interface_raw(&iid, out) as i32) }
}

/// Loads a library of the package or of the system. It stays loaded.
pub fn library(name: &str) -> Result<HMODULE> {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a terminated name that lives through the call.
    let module = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    };
    if module.is_null() {
        // SAFETY: reads the last error of this thread.
        let code = unsafe { GetLastError() };
        return Err(Failure {
            hresult: Some(0x8007_0000 | (code & 0xFFFF)),
            ..Failure::unsupported(format!("LoadLibraryExW({name})"))
        });
    }
    Ok(module)
}

/// The entry point `name` of `library_name`, as a function pointer of the type `F`.
///
/// # Safety
/// `F` must be the function pointer type of that entry point.
pub unsafe fn entry_point<F: Copy>(library_name: &str, name: &CStr) -> Result<F> {
    const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
    let module = library(library_name)?;
    // SAFETY: a loaded library and a terminated name.
    let address = unsafe { GetProcAddress(module, name.as_ptr().cast()) }.ok_or_else(|| {
        Failure::unsupported(format!("{library_name}!{}", name.to_string_lossy()))
    })?;
    // SAFETY: the contract of this function; both are pointers to code.
    Ok(unsafe { std::mem::transmute_copy(&address) })
}
