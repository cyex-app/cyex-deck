; V105-20 cyex deck's installer additions (Tauri's NSIS hooks): keep the old program until
; the new one is in place, and ask before closing a running app.

; The privacy notice the installer shows (installer.nsi, page 2b). Tauri includes this file in
; place, so __FILEDIR__ is app\installer. Keep PRIVACY.md plain ASCII: the page shows it as text.
!define CYEX_PRIVACY "${__FILEDIR__}\..\..\PRIVACY.md"

; Captions: the recogniser is a program of its own beside the app. The app works only with the one
; of its own version, so the two are always written together.
!define CAPTIONWORKER "cyex-caption-worker.exe"

; V118-58 The Visual C++ runtime for the libraries the captions download: Microsoft's own files
; (app/installer/vc-runtime.ps1), in a folder of their own that only the worker looks into
; (crates/captions/src/sherpa/ffi.rs). Written after CyexFreeWorker: the old worker holds them open.
; CYEX_NO_VC_RUNTIME=1 while building (release.ps1 -NoVcRuntime) leaves them out.
!define VCRUNTIME "vc-runtime"
!macro CyexVcRuntimeWrite FROM
  SetOutPath "$INSTDIR\${VCRUNTIME}"
  File "${FROM}\vcruntime140.dll"
  File "${FROM}\vcruntime140_1.dll"
  File "${FROM}\msvcp140.dll"
  File "${FROM}\msvcp140_1.dll"
  SetOutPath $INSTDIR
!macroend

!macro CyexVcRuntimeDelete
  Delete "$INSTDIR\${VCRUNTIME}\vcruntime140.dll"
  Delete "$INSTDIR\${VCRUNTIME}\vcruntime140_1.dll"
  Delete "$INSTDIR\${VCRUNTIME}\msvcp140.dll"
  Delete "$INSTDIR\${VCRUNTIME}\msvcp140_1.dll"
  RMDir "$INSTDIR\${VCRUNTIME}"
!macroend

; Takes the old one away. It ends by itself within a moment of the app; until then the file is locked.
!macro CyexFreeWorker
  StrCpy $0 0
  ${While} ${FileExists} "$INSTDIR\${CAPTIONWORKER}"
    Delete "$INSTDIR\${CAPTIONWORKER}"
    IntOp $0 $0 + 1
    ${If} $0 > 50
      ${Break}
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\${CAPTIONWORKER}"
      Sleep 100
    ${EndIf}
  ${EndWhile}
!macroend

; The downloaded caption models go with the app: they are hundreds of MB and can be had again.
; Settings stay. The folder is paths.rs' (CYEX_DATA_DIR for tests). A test installer (another
; identifier) never knows the real folder.
!macro CyexModelsDelete
  ReadEnvStr $1 CYEX_DATA_DIR
  ${If} $1 != ""
    RMDir /r "$1\local\captions"
  ${EndIf}
  !if "${BUNDLEID}" == "app.cyex.deck"
    ${If} $1 == ""
      ReadEnvStr $1 LOCALAPPDATA
      ${If} $1 != ""
        RMDir /r "$1\cyex-deck\captions"
      ${EndIf}
    ${EndIf}
  !endif
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Runs before any file is written. Copying a running exe works.
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$INSTDIR\${MAINBINARYNAME}.exe.old"
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${CAPTIONWORKER}"
    CopyFiles /SILENT "$INSTDIR\${CAPTIONWORKER}" "$INSTDIR\${CAPTIONWORKER}.old"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\${MAINBINARYNAME}.exe.old"
  Delete "$INSTDIR\${CAPTIONWORKER}.old"
  !insertmacro CyexServicesWrite
!macroend

; A failed install puts the old program back, so the old version keeps working. This file is
; included before the template defines MAINBINARYNAME, so the name is written out.
Function .onInstFailed
  ${If} ${FileExists} "$INSTDIR\cyex-deck.exe.old"
    Delete "$INSTDIR\cyex-deck.exe"
    Rename "$INSTDIR\cyex-deck.exe.old" "$INSTDIR\cyex-deck.exe"
    ; From a version without captions there is none to put back, and the new one doesn't fit.
    Delete "$INSTDIR\${CAPTIONWORKER}"
    ${If} ${FileExists} "$INSTDIR\${CAPTIONWORKER}.old"
      Rename "$INSTDIR\${CAPTIONWORKER}.old" "$INSTDIR\${CAPTIONWORKER}"
    ${Else}
      !insertmacro CyexVcRuntimeDelete
    ${EndIf}
  ${EndIf}
FunctionEnd

; Asks to close a running cyex deck instead of killing it. Passive and silent installs
; (the in-app update) close it the way Tauri does.
!macro CyexCloseApp executablePath
  !define CyexID ${__LINE__}
  cyex_check_${CyexID}:
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 != ""
    !insertmacro RestartManager_RegisterFile $R0 "${executablePath}"
    ${If} $0 = 0
      System::Call 'RSTRTMGR::RmGetList(p R0, *i .r1, *i .r2, p 0, *i .r3) i .r0'
      ${If} $0 = ${ERROR_MORE_DATA}
        ${If} $PassiveMode = 1
        ${OrIf} ${Silent}
          System::Call 'RSTRTMGR::RmShutdown(p R0, i ${RmForceShutdown}, p 0) i .r0'
        ${Else}
          !insertmacro RestartManager_EndSession $R0
          MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "cyex deck is open. Close it, then click Retry." IDRETRY cyex_check_${CyexID}
          ; Nothing was written yet: the safety copy isn't needed.
          Delete "$INSTDIR\${MAINBINARYNAME}.exe.old"
          Delete "$INSTDIR\${CAPTIONWORKER}.old"
          Abort "cyex deck is still open. Nothing was changed."
        ${EndIf}
      ${EndIf}
    ${EndIf}
    !insertmacro RestartManager_EndSession $R0
  ${EndIf}
  !undef CyexID
!macroend

; V116-24 Optional services (SignPath's terms: options at install to turn data transfers off).
; installer.nsi inserts the page right after the privacy notice. Only a fresh install shows it:
; no settings folder yet (new or old name), not passive or silent (the in-app update), not
; /UPDATE. The choices go to first-run.ini in the app's data folder; the app applies them at
; its first start and deletes the file (crates/settings/src/services.rs, same ids).
; Settings > About > Online services has the same switches.

; One row: a box (ticked = on) and what turning it off changes. $CyexSvc_<id> keeps the state
; while the user goes back and forth: empty (first visit) counts as ticked.
!macro CyexServiceRow ID LABEL NOTE Y
  ${NSD_CreateCheckbox} 0 ${Y}u 112u 10u "${LABEL}"
  Pop $CyexSvcBox_${ID}
  ${If} $CyexSvc_${ID} != 0
    ${NSD_Check} $CyexSvcBox_${ID}
  ${EndIf}
  ${NSD_CreateLabel} 114u ${Y}u 186u 10u "${NOTE}"
  Pop $0
!macroend

!macro CyexServiceRead ID
  ${NSD_GetState} $CyexSvcBox_${ID} $0
  ${If} $0 == ${BST_CHECKED}
    StrCpy $CyexSvc_${ID} 1
  ${Else}
    StrCpy $CyexSvc_${ID} 0
  ${EndIf}
!macroend

!macro CyexServiceLine ID
  FileWrite $9 "${ID}=$CyexSvc_${ID}$\r$\n"
!macroend

!macro CyexServiceVars ID
  Var CyexSvc_${ID}
  Var CyexSvcBox_${ID}
!macroend

!macro CyexServicesPage
  !insertmacro CyexServiceVars emotes
  !insertmacro CyexServiceVars presence
  !insertmacro CyexServiceVars cyex
  !insertmacro CyexServiceVars history
  !insertmacro CyexServiceVars links
  !insertmacro CyexServiceVars usercard
  !insertmacro CyexServiceVars updates
  !insertmacro CyexServiceVars points
  ; 1 once the page was left with Next: only then is the file written.
  Var CyexSvcShown
  ; The app's data folder (paths.rs: %APPDATA%\cyex-deck, or CYEX_DATA_DIR\roaming).
  Var CyexData

  Page custom CyexServicesShow CyexServicesLeave

  Function CyexServicesShow
    ${If} $PassiveMode = 1
    ${OrIf} $UpdateMode = 1
      Abort
    ${EndIf}
    ; %APPDATA% from the environment: the user's own, whatever the shell context.
    ReadEnvStr $1 CYEX_DATA_DIR
    ${If} $1 != ""
      StrCpy $CyexData "$1\roaming"
    ${Else}
      ReadEnvStr $1 APPDATA
      ${If} $1 == ""
        StrCpy $1 $APPDATA
      ${EndIf}
      StrCpy $CyexData "$1\cyex-deck"
      ; Settings under the old name move over at the first start: not a fresh install.
      ${If} ${FileExists} "$1\cyex-viewer\settings\*.json"
        Abort
      ${EndIf}
    ${EndIf}
    ; Settings there already: an update or a reinstall keeps them as they are.
    ${If} ${FileExists} "$CyexData\settings\*.json"
      Abort
    ${EndIf}

    !insertmacro MUI_HEADER_TEXT "Online services" "Untick what you don't want. Each one can be changed later."
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
      Abort
    ${EndIf}
    ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}
    ${NSD_CreateLabel} 0 0 100% 18u "Twitch is always on: the app needs it. The same switches are in Settings > About > Online services."
    Pop $0
    !insertmacro CyexServiceRow emotes "7TV, BTTV and FFZ" "Off: only Twitch's own emotes and badges" 22
    !insertmacro CyexServiceRow presence "7TV and BTTV presence" "Off: others don't see your paint or badge" 36
    !insertmacro CyexServiceRow cyex "cyex.tv and cyex badges" "Off: no cyex.tv emotes, paints or badges" 50
    !insertmacro CyexServiceRow history "Chat history" "Off: chats start empty when you join" 64
    !insertmacro CyexServiceRow links "Link previews" "Off: plain links, no previews or cards" 78
    !insertmacro CyexServiceRow usercard "Usercard lookups" "Off: no sub status, roles or old names" 92
    !insertmacro CyexServiceRow updates "Update check" "Off: no notice of new versions" 106
    !insertmacro CyexServiceRow points "Points while watching" "Off: watching here earns no channel points" 120
    nsDialogs::Show
  FunctionEnd

  Function CyexServicesLeave
    !insertmacro CyexServiceRead emotes
    !insertmacro CyexServiceRead presence
    !insertmacro CyexServiceRead cyex
    !insertmacro CyexServiceRead history
    !insertmacro CyexServiceRead links
    !insertmacro CyexServiceRead usercard
    !insertmacro CyexServiceRead updates
    !insertmacro CyexServiceRead points
    StrCpy $CyexSvcShown 1
  FunctionEnd
!macroend

; In the Install section (post-install hook). Silent and passive installs never showed the page:
; no file, so everything stays on.
!macro CyexServicesWrite
  ${If} $CyexSvcShown = 1
    CreateDirectory "$CyexData"
    ClearErrors
    FileOpen $9 "$CyexData\first-run.ini" w
    ${IfNot} ${Errors}
      FileWrite $9 "[services]$\r$\n"
      !insertmacro CyexServiceLine emotes
      !insertmacro CyexServiceLine presence
      !insertmacro CyexServiceLine cyex
      !insertmacro CyexServiceLine history
      !insertmacro CyexServiceLine links
      !insertmacro CyexServiceLine usercard
      !insertmacro CyexServiceLine updates
      !insertmacro CyexServiceLine points
      FileClose $9
    ${Else}
      DetailPrint "Couldn't save the online services choices. Change them in Settings > About > Online services."
    ${EndIf}
  ${EndIf}
!macroend
