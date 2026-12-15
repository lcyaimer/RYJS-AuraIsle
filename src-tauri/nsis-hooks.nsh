; 灵屿Aura Isle installer hooks.
; Close a running previous version before replacing its executable.
!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToLog 'taskkill /F /IM "灵屿Aura Isle.exe" /T'
  nsExec::ExecToLog 'taskkill /F /IM "Aura Isle.exe" /T'
  nsExec::ExecToLog 'taskkill /F /IM "aura-isle.exe" /T'
  Sleep 600
!macroend
