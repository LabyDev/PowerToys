!macro NSIS_HOOK_POSTUNINSTALL
  ; Quick launch entries are written per user (HKCU) and are not tracked by the installer.
  ; Old static verbs from earlier builds:
  DeleteRegKey HKCU "Software\Classes\Directory\shell\LabysPowerToys"
  DeleteRegKey HKCU "Software\Classes\Directory\Background\shell\LabysPowerToys"
  DeleteRegKey HKCU "Software\Classes\DesktopBackground\shell\LabysPowerToys"
  ; Explorer context menu shell extension:
  DeleteRegKey HKCU "Software\Classes\Directory\shellex\ContextMenuHandlers\LabysPowerToys"
  DeleteRegKey HKCU "Software\Classes\Directory\Background\shellex\ContextMenuHandlers\LabysPowerToys"
  DeleteRegKey HKCU "Software\Classes\DesktopBackground\shellex\ContextMenuHandlers\LabysPowerToys"
  DeleteRegKey HKCU "Software\Classes\CLSID\{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved" "{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}"
  RMDir /r /REBOOTOK "$LOCALAPPDATA\eu.laby.powertoys\shellext"
  RMDir /r "$APPDATA\Microsoft\Windows\Start Menu\Programs\Laby's PowerToys"
!macroend
