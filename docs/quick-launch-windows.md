# Quick launch on Windows: how the right-click menu works

This explains, end to end, how a quick launch entry from Settings ends up in
Explorer's right-click menu, and why each piece exists. It is written for
someone who knows the app's TypeScript and Rust, but not Windows internals.

Code involved:

| Piece | Where | Runs inside |
| --- | --- | --- |
| Settings UI | `src/core/settings/quickLaunch/` | the app (WebView) |
| Apply / Remove, config writer | `src-tauri/src/quick_launch/windows/` | the app (Rust) |
| Shell extension DLL | `src-tauri/shellext/` | **Explorer's own process** |
| Startup argument parsing | `src-tauri/src/launch/` | the app, when started from the menu |
| Uninstall cleanup | `src-tauri/windows/hooks.nsh` | the installer |

---

## 1. The big picture

```
 Settings (you edit entries)
        │  every save
        ▼
 %APPDATA%\eu.laby.powertoys\quicklaunch.json   ◄── read on every right-click
        ▲                                              │
        │ Apply (once)                                 │
        ▼                                              │
 Registry (HKCU): "for folders, ask CLSID {381D…}"     │
 DLL copied to %LOCALAPPDATA%\…\shellext\              │
        │                                              │
        ▼                                              │
 Explorer loads labys_shellext-<hash>.dll ─────────────┘
        │  you click an entry
        ▼
 labys-powertoys.exe --action … --path "C:\Folder"
        │
        ▼
 launch.rs parses it, the app opens the right tool
```

Two ideas to keep in mind:

1. **Apply is about installing, not about entries.** It tells Windows that our
   DLL exists. After that, entries, labels and folders live in
   `quicklaunch.json`, which the DLL reads fresh on every right-click. That is
   why folder changes work instantly without pressing Apply again.
2. **The DLL runs inside Explorer, not inside our app.** Our app can be closed
   and the menu still works. It also means a crash in the DLL would take down
   Explorer, which is why every entry point is wrapped in `catch_unwind` and
   never panics on bad data.

---

## 2. Why a DLL at all? (the two kinds of menu items)

Windows has two ways to add something to Explorer's right-click menu.

### Static verbs (registry only)

You write a few registry keys like
`HKCU\Software\Classes\Directory\shell\MyVerb\command = "app.exe" "%V"`.
Explorer shows "MyVerb" and runs the command. No code of ours runs until you
click. Version 3.x of this app did that.

A static verb can carry an `AppliesTo` condition (a search query, for example
"only when the path is under C:\Films"). We tried that first. It works when
you right-click a **folder icon**, but Explorer **never** evaluates it for a
**folder background** (right-click on empty space inside a folder). We proved
that with a test harness: every filtered variant stayed hidden on the
background, only an unfiltered one showed up. So "only in these folders"
cannot be done with static verbs.

### Shell extensions (a DLL with code)

A shell extension is a DLL that Explorer loads and **asks**, at right-click
time, "what do you want to add to this menu?". Because our code runs at that
moment, it can look at the folder and decide. That is what we use now.

---

## 3. COM in five minutes

Shell extensions use **COM** (Component Object Model), Windows' old but still
central way for one program to use objects that live in another DLL without
knowing anything about it in advance.

| COM term | Plain meaning | Ours |
| --- | --- | --- |
| **Interface** | A fixed list of functions (like a Rust trait), identified by a GUID | `IShellExtInit`, `IContextMenu` |
| **CLSID** | A GUID naming *one concrete class* that implements interfaces | `{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}` |
| **InprocServer32** | Registry entry saying "this CLSID lives in this DLL, load it into my process" | points at `labys_shellext-<hash>.dll` |
| **Class factory** | A tiny object whose only job is to create instances of the class | `Factory` in the DLL |
| **`DllGetClassObject`** | The exported function Windows calls first to get the factory | exported by the DLL |
| **`DllCanUnloadNow`** | Windows asks "can I unload you?"; we say yes when no objects are alive | exported by the DLL |
| **Threading model "Apartment"** | "Only call my objects from the thread that created them" (simplest, what Explorer expects) | set in the registry |

What happens on a right-click:

1. Explorer sees, in the registry, that folders have a context menu handler
   with our CLSID.
2. It looks up `CLSID\{381D…}\InprocServer32`, loads that DLL (once per
   Explorer process), calls `DllGetClassObject`, and asks the factory for a
   new object.
3. It calls **`IShellExtInit::Initialize`** with *what* was right-clicked:
   - a folder icon: a list of selected items (`IDataObject`, we accept exactly
     one folder);
   - a background: the folder you are inside (a PIDL, Windows' internal path
     format, which we turn into a normal path).
   The Desktop background is detected by comparing that path with the
   Desktop folder.
4. It calls **`IContextMenu::QueryContextMenu`**. We read
   `quicklaunch.json`, keep the entries whose `showIn` and `folders` match,
   and insert one "Laby's PowerToys" submenu with those entries. We return
   how many command ids we used; Explorer gives each extension its own id
   range so they do not clash.
5. If you click one of ours, Explorer calls **`IContextMenu::InvokeCommand`**
   with the id. We build a command line (`exe --action … --path "…"`) and
   start the app with `CreateProcessW`.
6. When the menu closes, Explorer releases the object; our `Drop` frees its
   resources (like the icon bitmap).

### Folder matching rule

An entry with an empty folder list shows everywhere. Otherwise it shows when
the clicked folder **is** one of the listed folders **or is inside** one
(`C:\Films\Action` matches `C:\Films`). Comparison ignores case and trailing
backslashes, like Windows paths do. `C:\Films2` does not match `C:\Films`.

---

## 4. The registry keys Apply writes

Everything is under `HKEY_CURRENT_USER` (per user, no admin rights needed).
`HKCU\Software\Classes` is merged by Windows with the machine wide classes,
so keys here act exactly like system ones, but only for you.

```
HKCU\Software\Classes\CLSID\{381D…}                      (Default) = "Laby's PowerToys menu"
HKCU\Software\Classes\CLSID\{381D…}\InprocServer32       (Default) = C:\Users\…\shellext\labys_shellext-<hash>.dll
                                                         ThreadingModel = Apartment

HKCU\Software\Classes\Directory\shellex\ContextMenuHandlers\LabysPowerToys             = {381D…}   folder icons
HKCU\Software\Classes\Directory\Background\shellex\ContextMenuHandlers\LabysPowerToys  = {381D…}   inside a folder
HKCU\Software\Classes\DesktopBackground\shellex\ContextMenuHandlers\LabysPowerToys     = {381D…}   the desktop

HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved   {381D…} = "Laby's PowerToys menu"
```

The `Approved` list is an old safety gate: on locked down systems Explorer
only loads extensions listed there. Adding ourselves is harmless and avoids
"works on my machine" surprises.

After writing, Apply calls `SHChangeNotify(SHCNE_ASSOCCHANGED)`, the standard
"file associations changed, refresh your caches" broadcast.

---

## 5. Why the DLL is copied with a hash in its name

A DLL that a process has loaded is **locked**: it cannot be overwritten or
deleted until that process unloads it. Explorer is always running and keeps
extension DLLs loaded for a long time. So:

- Apply copies the DLL to
  `%LOCALAPPDATA%\eu.laby.powertoys\shellext\labys_shellext-<hash>.dll`,
  where `<hash>` comes from the file's content. A new build gets a new name,
  so the copy never collides with the locked old one.
- The registry is pointed at the new copy.
- Old copies are deleted when possible; locked ones are left and cleaned up
  on a later Apply.

**Consequence you have seen:** a running Explorer keeps using the DLL it
already loaded. A new build only takes effect after Explorer restarts.

Apply detects this and offers the restart (`quick_launch/windows/explorer.rs`):

1. It lists the modules of every `explorer.exe` (ToolHelp snapshots). If one has a
   `labys_shellext-*.dll` whose name differs from the copy just registered, Apply
   returns `explorerRestartNeeded: true`. If none has loaded the extension yet, no
   restart is needed, Explorer loads the new copy on the next right-click.
2. The settings page then asks "Restart Explorer / Later". Editing entries or folders
   never triggers this, because they live in `quicklaunch.json`.
3. "Restart Explorer" calls the `restart_explorer` command. It uses the
   [Restart Manager](https://learn.microsoft.com/windows/win32/rstmgr/restart-manager-portal),
   the service installers use to replace files that are in use: register the
   explorer processes (`RmRegisterResources`), `RmShutdown` with force, `RmRestart`,
   `RmEndSession`. Explorer registers itself for restart, so it can reopen the folder
   windows that were open. That reopening is Explorer's behaviour and can vary.
4. If the Restart Manager fails, the fallback ends the explorer processes and starts
   `explorer.exe` (see [`TerminateProcess`](https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-terminateprocess)).

Why not load it straight from the install folder? Because an app update
would then fail to overwrite a DLL Explorer has locked.

---

## 6. The icon, and a lesson in handle ownership

Menu items can carry a small bitmap (`MENUITEMINFOW.hbmpItem`). We extract
the app's small icon from the exe, draw it into a 32 bit bitmap with alpha
(a "DIB section"), and attach it.

The first version created that bitmap once and shared it between every menu.
The icon appeared once, then vanished: the shell frees bitmaps when a menu
is torn down, so later menus pointed at a handle that no longer existed. Now
each menu object creates its own bitmap and frees it in `Drop`.

General Windows rule: **a handle (HBITMAP, HICON, HANDLE…) always has one
owner responsible for freeing it**. When you hand one to a system API,
check whether the API takes ownership or only borrows it.

---

## 7. Windows 11's "Show more options"

Windows 11 has a new, compact menu and the old "classic" one behind **Show
more options** (or Shift + right-click). Classic `IContextMenu` extensions,
like ours, appear only in the classic menu. Getting into the new menu
requires implementing `IExplorerCommand` **and** giving the app a package
identity (an MSIX or "sparse" package with a signed manifest). That is a
much bigger step and is not done.

---

## 8. Starting the app from the menu

The DLL starts `labys-powertoys.exe` with arguments such as:

```
"C:\…\labys-powertoys.exe" "--action" "randomise-folder" "--path" "C:\Films"
```

`launch.rs` turns those into a `LaunchRequest`. Two details:

- **Quoting.** Windows passes one command line string, and each program
  splits it itself (`CommandLineToArgvW` rules: backslashes before a quote
  are special). `quote_arg` in `shellext/src/matching.rs` follows those rules
  so paths with spaces, quotes or trailing backslashes survive.
- **Drive roots.** For `C:\`, Explorer's own `%V` style quoting produces
  `"C:\"`, which argv parsing reads as `C:"`. `launch.rs` repairs that.

If the app is already running, the single instance plugin forwards the
arguments to the running window instead of starting a second copy.

---

## 9. What is an `.nsh` file?

The Windows installer (`…_x64-setup.exe`) is built by **NSIS** (Nullsoft
Scriptable Install System), which Tauri uses under the hood. NSIS installers
are written in their own scripting language; `.nsi` is a full script and
`.nsh` is a "header" that gets included into one, like a `.h` file in C.

Tauri generates the main `.nsi` for us and lets us add code at fixed points
through macros in an `.nsh` file (`bundle.windows.nsis.installerHooks` in
`tauri.conf.json`). Ours, `src-tauri/windows/hooks.nsh`, defines
`NSIS_HOOK_POSTUNINSTALL`, which runs after uninstalling and removes what
Apply created outside the install folder: the registry keys above, the
copied DLLs (`/REBOOTOK` deletes locked ones at next reboot) and the hotkey
shortcuts. Without it, uninstalling would leave a menu pointing at a missing
DLL.

---

## 10. Build pipeline

- `bun run build:shellext` builds the DLL in release mode
  (`src-tauri/shellext/target/release/labys_shellext.dll`).
- `src-tauri/tauri.windows.conf.json` is merged over `tauri.conf.json` on
  Windows only. It runs `build:shellext` before `tauri dev` and `tauri build`,
  and adds the DLL to the installer's resources.
- The DLL is its own crate (with an empty `[workspace]`) so it builds as a
  small standalone `cdylib` and does not drag the whole app into Explorer.
- `exports.def` marks `DllGetClassObject` and `DllCanUnloadNow` as `PRIVATE`
  exports, which is what Windows expects for COM DLLs (it silences linker
  warning LNK4104).

## 11. Debugging tips

- Menu missing entirely: check the keys in section 4 exist (`regedit`), then
  restart Explorer.
- Changes in a new build not showing: Explorer still has the old DLL loaded;
  restart Explorer.
- Entry missing in one folder only: check its `folders` and `showIn` in
  `%APPDATA%\eu.laby.powertoys\quicklaunch.json`.
- The extension never logs. If you need to see what it does, attach a
  debugger to `explorer.exe`, or temporarily register a copy and query the
  menu from a script, as we did while building it.
