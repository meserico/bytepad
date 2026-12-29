Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

!define APPNAME "BytePad"
!define PUBLISHER "meserico"
!define EXE "BytePad.exe"
!define APPKEY "Software\${APPNAME}"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
!define APPLICATION "Software\Classes\Applications\${EXE}"

Name "${APPNAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${APPNAME}"
RequestExecutionLevel admin
BrandingText "${APPNAME} ${VERSION}"
VIProductVersion "${NUMERIC}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileVersion" "${NUMERIC}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "LegalCopyright" "${PUBLISHER}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION StartApp
!define MUI_LANGDLL_ALLLANGUAGES
!define MUI_LANGDLL_REGISTRY_ROOT HKLM
!define MUI_LANGDLL_REGISTRY_KEY "${APPKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${SRCDIR}\LICENSE.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"
!insertmacro MUI_LANGUAGE "Bulgarian"
!insertmacro MUI_LANGUAGE "Catalan"
!insertmacro MUI_LANGUAGE "Czech"
!insertmacro MUI_LANGUAGE "Danish"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "Greek"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "Farsi"
!insertmacro MUI_LANGUAGE "Finnish"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Hebrew"
!insertmacro MUI_LANGUAGE "Hindi"
!insertmacro MUI_LANGUAGE "Croatian"
!insertmacro MUI_LANGUAGE "Hungarian"
!insertmacro MUI_LANGUAGE "Indonesian"
!insertmacro MUI_LANGUAGE "Italian"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "Malay"
!insertmacro MUI_LANGUAGE "Norwegian"
!insertmacro MUI_LANGUAGE "Dutch"
!insertmacro MUI_LANGUAGE "Polish"
!insertmacro MUI_LANGUAGE "Romanian"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Slovak"
!insertmacro MUI_LANGUAGE "Serbian"
!insertmacro MUI_LANGUAGE "Swedish"
!insertmacro MUI_LANGUAGE "Thai"
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "Ukrainian"
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "Portuguese"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"
!insertmacro MUI_RESERVEFILE_LANGDLL

LangString Requires64 ${LANG_ENGLISH} "${APPNAME} requires 64-bit Windows."
LangString Requires64 ${LANG_ARABIC} "يتطلب ${APPNAME} نظام Windows بإصدار 64 بت."
LangString Requires64 ${LANG_BULGARIAN} "${APPNAME} изисква 64-битова версия на Windows."
LangString Requires64 ${LANG_CATALAN} "${APPNAME} requereix el Windows de 64 bits."
LangString Requires64 ${LANG_CZECH} "Aplikace ${APPNAME} vyžaduje 64bitovou verzi systému Windows."
LangString Requires64 ${LANG_DANISH} "${APPNAME} kræver en 64-bitversion af Windows."
LangString Requires64 ${LANG_GERMAN} "${APPNAME} erfordert ein 64-Bit-Windows."
LangString Requires64 ${LANG_GREEK} "Το ${APPNAME} απαιτεί έκδοση 64 bit των Windows."
LangString Requires64 ${LANG_SPANISH} "${APPNAME} requiere Windows de 64 bits."
LangString Requires64 ${LANG_FARSI} "${APPNAME} به نسخه 64 بیتی Windows نیاز دارد."
LangString Requires64 ${LANG_FINNISH} "${APPNAME} vaatii Windowsin 64-bittisen version."
LangString Requires64 ${LANG_FRENCH} "${APPNAME} nécessite Windows 64 bits."
LangString Requires64 ${LANG_HEBREW} "${APPNAME} דורש Windows של 64 סיביות."
LangString Requires64 ${LANG_HINDI} "${APPNAME} के लिए 64-बिट Windows आवश्यक है।"
LangString Requires64 ${LANG_CROATIAN} "Za ${APPNAME} potrebna je 64-bitna verzija sustava Windows."
LangString Requires64 ${LANG_HUNGARIAN} "${APPNAME}: a program futtatásához 64 bites Windows szükséges."
LangString Requires64 ${LANG_INDONESIAN} "${APPNAME} memerlukan Windows 64-bit."
LangString Requires64 ${LANG_ITALIAN} "${APPNAME} richiede Windows a 64 bit."
LangString Requires64 ${LANG_JAPANESE} "${APPNAME}には64ビット版のWindowsが必要です。"
LangString Requires64 ${LANG_KOREAN} "${APPNAME}을(를) 설치하려면 64비트 버전의 Windows가 필요합니다."
LangString Requires64 ${LANG_MALAY} "${APPNAME} memerlukan Windows 64-bit."
LangString Requires64 ${LANG_NORWEGIAN} "${APPNAME} krever en 64-bitersversjon av Windows."
LangString Requires64 ${LANG_DUTCH} "${APPNAME} vereist een 64-bits versie van Windows."
LangString Requires64 ${LANG_POLISH} "${APPNAME} wymaga 64-bitowej wersji systemu Windows."
LangString Requires64 ${LANG_ROMANIAN} "${APPNAME} necesită o versiune de Windows pe 64 de biți."
LangString Requires64 ${LANG_RUSSIAN} "Для ${APPNAME} требуется 64-разрядная версия Windows."
LangString Requires64 ${LANG_SLOVAK} "Aplikácia ${APPNAME} vyžaduje 64-bitovú verziu systému Windows."
LangString Requires64 ${LANG_SERBIAN} "За ${APPNAME} је потребна 64-битна верзија система Windows."
LangString Requires64 ${LANG_SWEDISH} "${APPNAME} kräver en 64-bitarsversion av Windows."
LangString Requires64 ${LANG_THAI} "${APPNAME} ต้องใช้ Windows รุ่น 64 บิต"
LangString Requires64 ${LANG_TURKISH} "${APPNAME} için Windows'un 64 bit sürümü gerekir."
LangString Requires64 ${LANG_UKRAINIAN} "Для ${APPNAME} потрібна 64-розрядна версія Windows."
LangString Requires64 ${LANG_VIETNAMESE} "${APPNAME} yêu cầu Windows 64 bit."
LangString Requires64 ${LANG_PORTUGUESEBR} "O ${APPNAME} requer o Windows de 64 bits."
LangString Requires64 ${LANG_PORTUGUESE} "O ${APPNAME} requer o Windows de 64 bits."
LangString Requires64 ${LANG_SIMPCHINESE} "${APPNAME}需要64位Windows。"
LangString Requires64 ${LANG_TRADCHINESE} "${APPNAME} 需要 64 位元版本的 Windows。"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "$(Requires64)" /SD IDOK
    Abort
  ${EndIf}
  SetRegView 64
  SetShellVarContext all
  ReadRegStr $0 HKLM "${APPKEY}" "InstallDir"
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/D=" $2
  ${If} ${Errors}
  ${AndIf} $0 != ""
  ${AndIf} $INSTDIR == "$PROGRAMFILES64\${APPNAME}"
    StrCpy $INSTDIR $0
  ${EndIf}
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Function StartApp
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\plugins"
  File /r "${SRCDIR}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXE}"
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}"

  WriteRegStr HKLM "${APPKEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKLM "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKLM "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTKEY}" "NoRepair" 1

  WriteRegStr HKLM "${APPLICATION}" "FriendlyAppName" "${APPNAME}"
  WriteRegStr HKLM "${APPLICATION}\DefaultIcon" "" "$INSTDIR\${EXE},0"
  WriteRegStr HKLM "${APPLICATION}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  WriteRegStr HKLM "Software\Classes\*\OpenWithList\${EXE}" "" ""
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Uninstall"
  Delete /REBOOTOK "$INSTDIR\${EXE}"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE.txt"
  RMDir /r "$INSTDIR\font-licenses"
  RMDir /r "$INSTDIR\plugins"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  DeleteRegKey HKLM "Software\Classes\*\OpenWithList\${EXE}"
  DeleteRegKey HKLM "${APPLICATION}"
  DeleteRegKey HKLM "${UNINSTKEY}"
  DeleteRegKey HKLM "${APPKEY}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
