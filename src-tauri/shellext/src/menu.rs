//! `IContextMenu`: builds the "Laby's PowerToys" submenu and launches the chosen entry.
//!
//! Explorer calls `QueryContextMenu` while building the right click menu, `InvokeCommand`
//! if the user clicks one of our items. Docs:
//! <https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-icontextmenu>.
//!
//! The command id contract: Explorer gives every extension a range of ids
//! (`idcmdfirst..=idcmdlast`) so items from different extensions never collide. We use
//! `idcmdfirst + 0`, `+ 1`, ... for our entries and later receive the *offset* back.

use windows::core::{Error, PCWSTR, PSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, E_INVALIDARG, E_NOTIMPL};
use windows::Win32::System::Threading::{
    CreateProcessW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::{IContextMenu_Impl, CMF_DEFAULTONLY, CMINVOKECOMMANDINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, InsertMenuW, SetMenuItemInfoW, HMENU, MENUITEMINFOW,
    MF_BYPOSITION, MF_POPUP, MF_STRING, MIIM_BITMAP,
};
use windows_core::HRESULT;

use crate::config::read_config;
use crate::handler::Handler_Impl;
use crate::icon::make_icon_bitmap;
use crate::matching::{applying, build_command_line};
use crate::util::{fail, guard, wide};

impl IContextMenu_Impl for Handler_Impl {
    /// Adds our submenu to Explorer's menu.
    ///
    /// Arguments: `hmenu` is the menu being built, `indexmenu` the position to insert at,
    /// `idcmdfirst`/`idcmdlast` the command id range we may use, `uflags` the CMF_* flags.
    ///
    /// Return value: unlike most COM calls this is not just success or failure. A success
    /// code carries the number of ids we used (the "count"), so Explorer knows where the
    /// next extension's range starts. 0 means "I added nothing".
    ///
    /// Steps: skip when `CMF_DEFAULTONLY` (Explorer only wants the default verb, e.g. on
    /// double click); read the config fresh; keep entries matching the click; build the
    /// submenu; insert it with our icon; remember what each id means for `InvokeCommand`.
    fn QueryContextMenu(
        &self,
        hmenu: HMENU,
        indexmenu: u32,
        idcmdfirst: u32,
        idcmdlast: u32,
        uflags: u32,
    ) -> HRESULT {
        // SAFETY (whole block): `hmenu` is a valid menu handle supplied by Explorer for the
        // duration of this call, and every other handle used below is created and owned here.
        guard(E_FAIL, || unsafe {
            let none = HRESULT(0);
            if uflags & CMF_DEFAULTONLY != 0 {
                return none;
            }
            let Ok(mut st) = self.state.lock() else {
                return E_FAIL;
            };
            let Some((path, kind)) = st.target.clone() else {
                return none;
            };
            let Some(cfg) = read_config() else {
                return none;
            };

            // ---- Pick entries that fit the click and the id range ----
            let matched = applying(&cfg, kind, &path);
            let room = idcmdlast.saturating_sub(idcmdfirst).saturating_add(1) as usize;
            let count = matched.len().min(room);
            if count == 0 {
                return none;
            }

            // ---- Build the submenu ----
            let Ok(sub) = CreatePopupMenu() else {
                return E_FAIL;
            };
            let mut invoke = Vec::new();
            for (i, e) in matched.iter().take(count).enumerate() {
                let label = wide(&e.label);
                if AppendMenuW(
                    sub,
                    MF_STRING,
                    (idcmdfirst as usize) + i,
                    PCWSTR(label.as_ptr()),
                )
                .is_err()
                {
                    break;
                }
                invoke.push((e.label.clone(), e.args.clone()));
            }

            // ---- Insert it into the main menu as a popup item ----
            let title = wide("Laby's PowerToys");
            if InsertMenuW(
                hmenu,
                indexmenu,
                MF_BYPOSITION | MF_POPUP | MF_STRING,
                sub.0 as usize,
                PCWSTR(title.as_ptr()),
            )
            .is_err()
            {
                return E_FAIL;
            }

            // ---- Attach the icon (see icon.rs for ownership) ----
            st.free_icon();
            if let Some(bmp) = make_icon_bitmap(&cfg.exe) {
                st.icon = Some(bmp);
                let mii = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_BITMAP,
                    hbmpItem: bmp,
                    ..Default::default()
                };
                let _ = SetMenuItemInfoW(hmenu, indexmenu, true, &mii);
            }

            // ---- Remember what each id means, and report how many ids we used ----
            let n = invoke.len() as i32;
            st.invoke = invoke;
            st.exe = cfg.exe;
            HRESULT(n)
        })
    }

    /// Runs the entry the user clicked.
    ///
    /// `lpVerb` is overloaded: a string pointer for named verbs, or, when the high 16 bits
    /// are zero, the command *offset* we registered (0 for our first item, 1 for the next).
    /// We only support the offset form.
    ///
    /// The app is started with `CreateProcessW` rather than `ShellExecute`: we already know
    /// the exact exe and want precise control of the command line, without ShellExecute's
    /// extra lookups (file associations, verbs) which are slow inside Explorer's process.
    /// `CREATE_NO_WINDOW` stops a console flashing up.
    fn InvokeCommand(&self, pici: *const CMINVOKECOMMANDINFO) -> windows_core::Result<()> {
        // SAFETY (whole block): `pici` is checked for null before use and Explorer keeps it
        // valid during the call. Process handles returned are closed below.
        guard(Err(fail()), || unsafe {
            if pici.is_null() {
                return Err(fail());
            }
            let verb = (*pici).lpVerb.0 as usize;
            if verb >> 16 != 0 {
                return Err(Error::from(E_INVALIDARG));
            }
            let id = verb & 0xFFFF;

            // ---- Look up what that id means ----
            let st = self.state.lock().map_err(|_| fail())?;
            let (target, _) = st.target.clone().ok_or_else(fail)?;
            let (_, args) = st
                .invoke
                .get(id)
                .cloned()
                .ok_or_else(|| Error::from(E_INVALIDARG))?;
            if st.exe.is_empty() {
                return Err(fail());
            }

            // ---- Launch ----
            // CreateProcessW may modify the command line buffer, hence the mutable Vec.
            let mut cmd = wide(&build_command_line(&st.exe, &args, &target));
            let exe = wide(&st.exe);
            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            CreateProcessW(
                PCWSTR(exe.as_ptr()),
                Some(PWSTR(cmd.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_NO_WINDOW,
                None,
                None,
                &si,
                &mut pi,
            )?;

            // We do not wait for the app; closing our handles does not stop it.
            let _ = CloseHandle(pi.hProcess);
            let _ = CloseHandle(pi.hThread);
            Ok(())
        })
    }

    /// Required by `IContextMenu` for status bar help text and verb names. We offer neither.
    fn GetCommandString(
        &self,
        _idcmd: usize,
        _utype: u32,
        _preserved: *const u32,
        _pszname: PSTR,
        _cchmax: u32,
    ) -> windows_core::Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
}
