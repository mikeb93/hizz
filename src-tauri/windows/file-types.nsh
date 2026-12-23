; Offers the app under "Open with" for audio files.
; The file associations of Tauri are not used here, because they would replace the
; player that opens these files on a double click.

!define APP_KEY "Software\Classes\Applications\${MAINBINARYNAME}.exe"
!define FILE_CLASS "${PRODUCTNAME}.Audio"

!macro FOR_EVERY_TYPE ACTION
  !insertmacro ${ACTION} "wav"
  !insertmacro ${ACTION} "wave"
  !insertmacro ${ACTION} "aif"
  !insertmacro ${ACTION} "aiff"
  !insertmacro ${ACTION} "aifc"
  !insertmacro ${ACTION} "flac"
  !insertmacro ${ACTION} "m4a"
  !insertmacro ${ACTION} "mp2"
  !insertmacro ${ACTION} "mp3"
  !insertmacro ${ACTION} "ogg"
  !insertmacro ${ACTION} "oga"
  !insertmacro ${ACTION} "opus"
  !insertmacro ${ACTION} "mka"
!macroend

!macro OFFER_TYPE EXTENSION
  WriteRegStr SHCTX "${APP_KEY}\SupportedTypes" ".${EXTENSION}" ""
  WriteRegNone SHCTX "Software\Classes\.${EXTENSION}\OpenWithProgids" "${FILE_CLASS}"
!macroend

!macro WITHDRAW_TYPE EXTENSION
  DeleteRegValue SHCTX "Software\Classes\.${EXTENSION}\OpenWithProgids" "${FILE_CLASS}"
!macroend

; Tells Explorer that something has changed (SHCNE_ASSOCCHANGED).
!macro REFRESH_EXPLORER
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "${APP_KEY}" "FriendlyAppName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${APP_KEY}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr SHCTX "Software\Classes\${FILE_CLASS}" "" "Audio"
  WriteRegStr SHCTX "Software\Classes\${FILE_CLASS}\DefaultIcon" "" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr SHCTX "Software\Classes\${FILE_CLASS}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  !insertmacro FOR_EVERY_TYPE OFFER_TYPE
  !insertmacro REFRESH_EXPLORER
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro FOR_EVERY_TYPE WITHDRAW_TYPE
  DeleteRegKey SHCTX "Software\Classes\${FILE_CLASS}"
  DeleteRegKey SHCTX "${APP_KEY}"
  !insertmacro REFRESH_EXPLORER
!macroend
