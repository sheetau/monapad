Unicode true
Name "Monapad"
OutFile "${OUTPUT}"
Icon "..\assets\monapad.ico"
UninstallIcon "..\assets\monapad.ico"
SetCompressor /SOLID lzma
ManifestDPIAware true

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!define INSTALL_KEY "Software\1c75b2f3-2d92-54b2-88c0-768f37efb734"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\1c75b2f3-2d92-54b2-88c0-768f37efb734"
!define MULTIUSER_EXECUTIONLEVEL Highest
!define MULTIUSER_MUI
!define MULTIUSER_INSTALLMODE_COMMANDLINE
!define MULTIUSER_INSTALLMODE_DEFAULT_CURRENTUSER
!define MULTIUSER_INSTALLMODE_INSTDIR "Monapad"
!define MULTIUSER_USE_PROGRAMFILES64
!define MULTIUSER_INSTALLMODE_INSTDIR_REGISTRY_KEY "${INSTALL_KEY}"
!define MULTIUSER_INSTALLMODE_INSTDIR_REGISTRY_VALUENAME "InstallLocation"
!define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${INSTALL_KEY}"
!define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "InstallLocation"
!include "MultiUser.nsh"

VIProductVersion "${VERSION_NUMERIC}"
VIAddVersionKey /LANG=1033 "ProductName" "Monapad"
VIAddVersionKey /LANG=1033 "FileDescription" "Monapad Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Monapad contributors"

Var IsUpdate

!insertmacro MULTIUSER_PAGE_INSTALLMODE
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipUpdateFinishPage
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchInstalled
!define MUI_FINISHPAGE_RUN_TEXT "$(LaunchMonapad)"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Japanese"

LangString LaunchMonapad ${LANG_ENGLISH} "Launch Monapad"
LangString LaunchMonapad ${LANG_JAPANESE} "Monapad を起動"

Function SkipUpdateFinishPage
  ${If} $IsUpdate == 1
    Abort
  ${EndIf}
FunctionEnd

Function .onInit
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\MonapadSetup-1c75b2f3") p.r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    Abort
  ${EndIf}
  StrCpy $IsUpdate 0
  ${GetParameters} $0
  ${GetOptions} "$0" "/WAITPID=" $1
  ${IfNot} ${Errors}
    StrCpy $IsUpdate 1
    System::Call 'kernel32::OpenProcess(i 0x100000, i 0, i r1) p.r0'
    ${If} $0 != 0
      System::Call 'kernel32::WaitForSingleObject(p r0, i 60000) i.r1'
      System::Call 'kernel32::CloseHandle(p r0)'
      ${If} $1 != 0
        Abort "Close Monapad before updating."
      ${EndIf}
    ${EndIf}
  ${EndIf}
  SetRegView 64
  !insertmacro MULTIUSER_INIT
FunctionEnd

Function un.onInit
  SetRegView 64
  !insertmacro MULTIUSER_UNINIT
FunctionEnd

!macro Associate EXT LABEL
  WriteRegStr SHCTX "Software\Classes\Monapad.${EXT}" "" "${LABEL}"
  WriteRegStr SHCTX "Software\Classes\Monapad.${EXT}\DefaultIcon" "" '"$INSTDIR\icons\${EXT}.ico",0'
  WriteRegStr SHCTX "Software\Classes\Monapad.${EXT}\shell\open\command" "" '"$INSTDIR\Monapad.exe" "%1"'
  WriteRegStr SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "Monapad.${EXT}" ""
  WriteRegStr SHCTX "${INSTALL_KEY}\Capabilities\FileAssociations" ".${EXT}" "Monapad.${EXT}"
!macroend

!macro Unassociate EXT LABEL
  DeleteRegValue SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "Monapad.${EXT}"
  DeleteRegKey SHCTX "Software\Classes\Monapad.${EXT}"
  Delete "$INSTDIR\icons\${EXT}.ico"
!macroend

!include "${ASSOCIATIONS}"

Section "Monapad"
  ReadRegStr $9 SHCTX "${INSTALL_KEY}" "InstallLocation"
  ${If} $9 == $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\Monapad.exe"
    StrCpy $IsUpdate 1
  ${EndIf}
  ${GetParameters} $0
  ${GetOptions} "$0" "--force-run" $1
  ${IfNot} ${Errors}
    StrCpy $IsUpdate 1
  ${EndIf}
  ; Electron 1.5 starts setup just before its process exits, without /WAITPID.
  ${GetOptions} "$0" "--updated" $1
  ${IfNot} ${Errors}
  ${AndIf} ${FileExists} "$INSTDIR\Monapad.exe"
    StrCpy $IsUpdate 1
    StrCpy $2 0
    ${Do}
      System::Call 'kernel32::CreateFileW(w "$INSTDIR\Monapad.exe", i 0x40000000, i 7, p 0, i 3, i 0, p 0) p.r0 ?e'
      Pop $1
      ${If} $0 != -1
        System::Call 'kernel32::CloseHandle(p r0)'
        ${ExitDo}
      ${EndIf}
      ; Sharing violations or a mapped executable can both indicate a pending exit.
      ${If} $1 != 32
      ${AndIf} $1 != 5
        Abort "Unable to replace Monapad.exe."
      ${EndIf}
      IntOp $2 $2 + 1
      ${If} $2 >= 240
        SetErrorLevel 1
        Abort "Close Monapad before updating."
      ${EndIf}
      Sleep 250
    ${Loop}
  ${EndIf}
  SetOutPath "$INSTDIR"
  File /oname=Monapad.exe "${PAYLOAD}"
  SetOutPath "$INSTDIR\icons"
  File "icons\*.ico"
  SetOutPath "$INSTDIR\licenses"
  File "..\LICENSE-GPL"
  File "..\LICENSE-APACHE"
  File "..\LICENSE-DPRINT"
  File "..\LICENSE-VSCODE-LOC"
  File "..\LICENSE-FONTS"
  File "..\LICENSE-IPADIC"
  File "..\LICENSE-MONAPAD-MIT"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall Monapad.exe"
  WriteRegStr SHCTX "${INSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "DisplayName" "Monapad"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Monapad.exe,0"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "Publisher" "Sheeta"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall Monapad.exe" /$MultiUser.InstallMode'
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall Monapad.exe" /$MultiUser.InstallMode /S'
  WriteRegStr SHCTX "${INSTALL_KEY}\Capabilities" "ApplicationName" "Monapad"
  WriteRegStr SHCTX "${INSTALL_KEY}\Capabilities" "ApplicationDescription" "Text editor"
  WriteRegStr SHCTX "Software\RegisteredApplications" "Monapad" "${INSTALL_KEY}\Capabilities"
  ; Windows uses the application ProgID for other extensions chosen via Open with.
  WriteRegStr SHCTX "Software\Classes\Applications\Monapad.exe\DefaultIcon" "" '"$INSTDIR\icons\file.ico",0'
  WriteRegStr SHCTX "Software\Classes\Applications\Monapad.exe\shell\open\command" "" '"$INSTDIR\Monapad.exe" "%1"'
  !insertmacro EachAssociation Associate
  CreateShortcut "$SMPROGRAMS\Monapad.lnk" "$INSTDIR\Monapad.exe"
  InitPluginsDir
  File /oname=$PLUGINSDIR\retire-electron.exe "${RETIRE_ELECTRON}"
  ${If} $9 == $INSTDIR
    ExecWait '"$PLUGINSDIR\retire-electron.exe" "$INSTDIR"'
  ${EndIf}
  ${If} $IsUpdate == 1
    SetAutoClose true
  ${EndIf}
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Function LaunchInstalled
  System::Call 'shell32::IsUserAnAdmin() i.r0'
  ${If} $0 == 0
    Exec '"$INSTDIR\Monapad.exe"'
  ${Else}
    ExecWait '"$PLUGINSDIR\retire-electron.exe" --launch-installed "$INSTDIR"'
  ${EndIf}
FunctionEnd

Function .onInstSuccess
  ${If} $IsUpdate == 1
    Call LaunchInstalled
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ReadRegStr $0 SHCTX "${INSTALL_KEY}" "InstallLocation"
  ${If} $0 != $INSTDIR
    Abort "The registered Monapad installation directory has changed."
  ${EndIf}
  Delete "$INSTDIR\Monapad.exe"
  IfFileExists "$INSTDIR\Monapad.exe" 0 +2
    Abort "Close Monapad before uninstalling."
  !insertmacro EachAssociation Unassociate
  ReadRegStr $0 SHCTX "Software\Classes\Applications\Monapad.exe\DefaultIcon" ""
  ${If} $0 == '"$INSTDIR\icons\file.ico",0'
    DeleteRegValue SHCTX "Software\Classes\Applications\Monapad.exe\DefaultIcon" ""
    DeleteRegKey /ifempty SHCTX "Software\Classes\Applications\Monapad.exe\DefaultIcon"
  ${EndIf}
  ReadRegStr $0 SHCTX "Software\Classes\Applications\Monapad.exe\shell\open\command" ""
  ${If} $0 == '"$INSTDIR\Monapad.exe" "%1"'
    DeleteRegValue SHCTX "Software\Classes\Applications\Monapad.exe\shell\open\command" ""
    DeleteRegKey /ifempty SHCTX "Software\Classes\Applications\Monapad.exe\shell\open\command"
    DeleteRegKey /ifempty SHCTX "Software\Classes\Applications\Monapad.exe\shell\open"
    DeleteRegKey /ifempty SHCTX "Software\Classes\Applications\Monapad.exe\shell"
  ${EndIf}
  DeleteRegKey /ifempty SHCTX "Software\Classes\Applications\Monapad.exe"
  Delete "$INSTDIR\icons\file.ico"
  DeleteRegValue SHCTX "Software\RegisteredApplications" "Monapad"
  DeleteRegKey SHCTX "${UNINSTALL_KEY}"
  DeleteRegKey SHCTX "${INSTALL_KEY}"
  Delete "$SMPROGRAMS\Monapad.lnk"
  Delete "$INSTDIR\licenses\LICENSE-GPL"
  Delete "$INSTDIR\licenses\LICENSE-APACHE"
  Delete "$INSTDIR\licenses\LICENSE-DPRINT"
  Delete "$INSTDIR\licenses\LICENSE-VSCODE-LOC"
  Delete "$INSTDIR\licenses\LICENSE-FONTS"
  Delete "$INSTDIR\licenses\LICENSE-IPADIC"
  Delete "$INSTDIR\licenses\LICENSE-ICONS"
  Delete "$INSTDIR\licenses\LICENSE-MONAPAD-MIT"
  Delete "$INSTDIR\Uninstall Monapad.exe"
  RMDir "$INSTDIR\icons"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
