//! Builds the small icon shown next to the "Laby's PowerToys" menu item.
//!
//! Called by `menu.rs` from `QueryContextMenu`. Menu items can only show an `HBITMAP`, not
//! an `HICON`, and a plain conversion loses transparency, so we draw the icon ourselves:
//!
//! 1. `ExtractIconExW` pulls the small icon out of the app's .exe.
//! 2. `CreateDIBSection` makes a 32 bits per pixel bitmap, "top down" (negative height) so
//!    row 0 is the top row, as the menu expects. 32bpp carries an alpha channel.
//! 3. `DrawIconEx` paints the icon into it. Drawing onto a zeroed 32bpp bitmap leaves
//!    premultiplied alpha (colour already scaled by opacity), which is exactly what menu
//!    bitmaps require for smooth edges.
//!
//! Ownership: each `Handler` creates its own bitmap and deletes it in `Drop`. The shell may
//! free a bitmap it considers shared, so reusing one across menus could leave a dangling
//! handle in Explorer.

use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, DrawIconEx, GetSystemMetrics, DI_NORMAL, HICON, SM_CXSMICON, SM_CYSMICON,
};

use crate::util::wide;

/// Deletes a GDI bitmap created by `make_icon_bitmap`.
pub fn delete_bitmap(bmp: HBITMAP) {
    // SAFETY: callers pass a bitmap this crate created and still owns; it is deleted once.
    unsafe {
        let _ = DeleteObject(bmp.into());
    }
}

/// Creates a menu sized, alpha correct bitmap of `exe`'s first icon. `None` if the exe has
/// no icon or any GDI step fails (the menu then simply has no icon).
///
/// The caller owns the returned bitmap and must free it with `delete_bitmap`.
///
/// # Safety
/// Only calls Win32 with locally owned data; marked `unsafe` because it returns a raw GDI handle.
pub unsafe fn make_icon_bitmap(exe: &str) -> Option<HBITMAP> {
    // ---- Extract the icon from the exe ----
    let path = wide(exe);
    let mut small = HICON::default();
    // SAFETY: `path` is a null terminated buffer alive for the call; we request exactly one
    // small icon into `small`.
    let extracted = unsafe { ExtractIconExW(PCWSTR(path.as_ptr()), 0, None, Some(&mut small), 1) };
    if extracted < 1 || small.is_invalid() {
        return None;
    }

    // ---- Create a 32bpp top down bitmap of the system's small icon size ----
    // SAFETY: plain metric queries with no pointers.
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) };
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative height means top down rows.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = if w > 0 && h > 0 {
        // SAFETY: `bmi` and `bits` are valid for the call; we never use `bits` ourselves.
        unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()
    } else {
        None
    };

    // ---- Draw the icon into the bitmap ----
    let result = bmp.and_then(|bmp| {
        // SAFETY: every handle below is created here and released here. `bmp` is deleted on
        // failure; on success ownership passes to the caller.
        unsafe {
            // A bitmap can only be drawn on while selected into a device context.
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                let _ = DeleteObject(bmp.into());
                return None;
            }
            let old = SelectObject(dc, bmp.into());
            let drawn = DrawIconEx(dc, 0, 0, small, w, h, 0, None, DI_NORMAL).is_ok();
            // Deselect before deleting the DC so the bitmap is not still in use.
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            if drawn {
                Some(bmp)
            } else {
                let _ = DeleteObject(bmp.into());
                None
            }
        }
    });

    // The extracted icon was only a source; the bitmap holds the pixels now.
    // SAFETY: `small` was created by ExtractIconExW above and is destroyed once.
    unsafe {
        let _ = DestroyIcon(small);
    }
    result
}
