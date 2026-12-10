@echo off
rem larp-b390 add-ons: puts OptiScaler (with nitec's XMX upscaler as its FSR4_XMX upscaler) and the newer
rem Intel XeSS frame generation files into bin\ from larp-b390-addons.zip.
rem series-s-build4.cmd runs this by itself on the first start; you can also run it by hand.
rem Looks for the zip beside this script, then in its parent folder, then in Downloads.
rem   install-addons.cmd                 install once (skipped if already installed)
rem   install-addons.cmd force           install again (overwrites the add-on files)
rem   install-addons.cmd "C:\path\larp-b390-addons.zip"   use that zip
setlocal
set "ROOT=%~dp0"
set "MARK=%ROOT%bin\larp-b390-addons.txt"
set "ZIP="
if not "%~1"=="" if /i not "%~1"=="force" set "ZIP=%~f1"
if /i not "%~1"=="force" if exist "%MARK%" if exist "%ROOT%bin\OptiScaler.dll" exit /b 0
if not defined ZIP if exist "%ROOT%larp-b390-addons.zip" set "ZIP=%ROOT%larp-b390-addons.zip"
if not defined ZIP if exist "%ROOT%..\larp-b390-addons.zip" set "ZIP=%ROOT%..\larp-b390-addons.zip"
if not defined ZIP if exist "%USERPROFILE%\Downloads\larp-b390-addons.zip" set "ZIP=%USERPROFILE%\Downloads\larp-b390-addons.zip"
if not defined ZIP (
  echo larp-b390 add-ons: larp-b390-addons.zip not found. Put it beside series-s-build4.cmd.
  echo Without it the game uses Intel's plain XeSS upscaler and the frame generation files cnf ships.
  exit /b 1
)
if not exist "%ROOT%bin\larp.exe" (
  echo larp-b390 add-ons: no bin\larp.exe here. Run this from the larp-b390 / cnf-larp-arc-b580 folder.
  exit /b 1
)
tasklist /fi "imagename eq larp.exe" 2>nul | find /i "larp.exe" >nul && (
  echo larp-b390 add-ons: the game is running. Close it first.
  exit /b 1
)
echo larp-b390 add-ons: installing from "%ZIP%" ...
rem Back up cnf's own XeSS files once, so they can be put back.
if exist "%ROOT%bin\xess\libxess_fg.dll" if not exist "%ROOT%bin\xess\cnf-original" (
  mkdir "%ROOT%bin\xess\cnf-original"
  copy /y "%ROOT%bin\xess\*.dll" "%ROOT%bin\xess\cnf-original\" >nul
)
rem tar.exe ships with Windows 10 1803 and later and reads zip files.
"%SystemRoot%\System32\tar.exe" -xf "%ZIP%" -C "%ROOT%."
if errorlevel 1 (
  echo larp-b390 add-ons: extracting failed. Check the zip, or unzip it into this folder by hand ^(it holds a bin\ folder^).
  exit /b 1
)
if not exist "%ROOT%bin\OptiScaler.dll" (
  echo larp-b390 add-ons: the zip did not hold bin\OptiScaler.dll. Wrong zip?
  exit /b 1
)
if not exist "%ROOT%bin\OptiScaler\custom\FSR4_XMX\ffx\amd_fidelityfx_upscaler_dx12.dll" (
  echo larp-b390 add-ons: the XMX upscaler is missing from bin\OptiScaler\custom\FSR4_XMX\ffx\. Wrong zip?
  exit /b 1
)
> "%MARK%" echo larp-b390 add-ons installed from %ZIP% on %DATE% %TIME%
echo larp-b390 add-ons: done. OptiScaler's menu is on the Insert key; XeSS frame generation is in the F10 menu.
exit /b 0
