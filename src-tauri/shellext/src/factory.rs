//! The class factory: the object COM asks for first, whose only job is to create `Handler`s.
//!
//! Why it exists: COM never lets a client call `new Handler` inside another module. Instead
//! `DllGetClassObject` (in `lib.rs`) hands out a factory, and the client calls
//! `IClassFactory::CreateInstance` on it. See
//! <https://learn.microsoft.com/windows/win32/api/unknwn/nn-unknwn-iclassfactory>.
//!
//! This file also owns the two counters that `DllCanUnloadNow` uses to decide whether
//! Windows may unload the DLL.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::core::{implement, Interface, Ref, BOOL, GUID};
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};

use crate::handler::Handler;
use crate::util::{fail, guard};

/// Number of live `Handler` objects. Incremented in `Handler::new`, decremented in its `Drop`.
pub static OBJECTS: AtomicU32 = AtomicU32::new(0);

/// Number of outstanding `LockServer(true)` calls.
pub static LOCKS: AtomicU32 = AtomicU32::new(0);

/// The class factory for `Handler`. It has no data; `#[implement]` generates the COM
/// plumbing (reference counting, `QueryInterface`) around it.
#[implement(IClassFactory)]
pub struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    /// Creates a new `Handler` and returns the interface the caller asked for (`riid`).
    ///
    /// Explorer asks for `IShellExtInit` first, then queries the same object for
    /// `IContextMenu`. A new handler is created per right click, so its state (the clicked
    /// folder) never leaks between menus.
    fn CreateInstance(
        &self,
        punkouter: Ref<'_, windows_core::IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> windows_core::Result<()> {
        guard(Err(fail()), || {
            // SAFETY: COM guarantees `riid` and `ppvobject` point to valid memory when
            // non null; both are null checked first. `ppvobject` is zeroed so the caller
            // never sees a stale pointer on failure.
            unsafe {
                if ppvobject.is_null() || riid.is_null() {
                    return Err(windows::core::Error::from(E_POINTER));
                }
                *ppvobject = std::ptr::null_mut();

                // Aggregation (embedding us inside another COM object) is not supported.
                if punkouter.is_some() {
                    return Err(windows::core::Error::from(CLASS_E_NOAGGREGATION));
                }

                let unk: windows_core::IUnknown = Handler::new().into();
                unk.query(riid, ppvobject).ok()
            }
        })
    }

    /// Lets a client pin the DLL in memory (`flock` true) or release that pin (false).
    ///
    /// Explorer uses this to keep the factory usable without holding any object. The
    /// counter never goes below zero, even if a client unlocks too often.
    fn LockServer(&self, flock: BOOL) -> windows_core::Result<()> {
        if flock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            let _ = LOCKS.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |v| v.checked_sub(1));
        }
        Ok(())
    }
}
