@echo off
setlocal EnableExtensions
set "ROOT=%~dp0"
cd /d "%ROOT%"
title larp-b390 portable

rem ---- 1. Game folder (asked once, kept in game-dir.txt beside this file) ----
if not defined LARP_GAME_DIR if exist "%ROOT%game-dir.txt" set /p LARP_GAME_DIR=<"%ROOT%game-dir.txt"
if not defined LARP_GAME_DIR goto :pick
if exist "%LARP_GAME_DIR%\game_scarlett_master.exe" goto :have_game
echo game_scarlett_master.exe is not in "%LARP_GAME_DIR%"
set "LARP_GAME_DIR="
:pick
echo Pick the folder that holds game_scarlett_master.exe ...
for /f "usebackq delims=" %%g in (`powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description='Pick the folder with game_scarlett_master.exe'; if($d.ShowDialog() -eq 'OK'){$d.SelectedPath}"`) do set "LARP_GAME_DIR=%%g"
if not defined LARP_GAME_DIR goto :no_game
if not exist "%LARP_GAME_DIR%\game_scarlett_master.exe" goto :no_game
>"%ROOT%game-dir.txt" echo %LARP_GAME_DIR%
:have_game

rem ---- 2. Everything stays in this folder ----
set "LARP_CACHE_DIR=%ROOT%cache"
set "LARP_DATA_DIR=%ROOT%data"
set "TEMP=%ROOT%tmp"
set "TMP=%ROOT%tmp"
if not exist "%ROOT%tmp" mkdir "%ROOT%tmp"
if not exist "%ROOT%logs" mkdir "%ROOT%logs"
set "LARP_PROMPTS=xbox"

rem ---- 3. Detect GPU and RAM ----
set "GPU_NAME=unknown"
set "RAM_GB=16"
for /f "usebackq delims=" %%a in (`powershell -NoProfile -Command "(Get-CimInstance Win32_VideoController | Where-Object {$_.Name -match 'Arc'} | Select-Object -First 1).Name"`) do set "GPU_NAME=%%a"
for /f %%a in ('powershell -NoProfile -Command "[int][math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB)"') do set "RAM_GB=%%a"
set "PROFILE=b390"
echo %GPU_NAME%| findstr /i "130V 140V" >nul && set "PROFILE=lunar"
echo GPU: %GPU_NAME%   RAM: %RAM_GB% GB   profile: %PROFILE%

rem ---- 4. Defaults (an existing environment variable or test-env.txt wins) ----
if not defined LARP_BARRIER_NARROW set "LARP_BARRIER_NARROW=1"
if not defined LARP_ASYNC_COMPUTE set "LARP_ASYNC_COMPUTE=1"
if not defined LARP_SKIP_INTRO set "LARP_SKIP_INTRO=1"
if not defined LARP_DIRECT_FEED set "LARP_DIRECT_FEED=0"
if not defined LARP_MESH_REST set "LARP_MESH_REST=bind"
if not defined LARP_LIST_CUT_BYTES set "LARP_LIST_CUT_BYTES=0"
if not defined LARP_PIPELINE_WAIT_MS set "LARP_PIPELINE_WAIT_MS=8"
rem Low RAM (shared with the GPU): coarser streamed textures and a smaller unused-mip cache.
if %RAM_GB% LSS 24 if not defined LARP_TEXTURE_DETAIL set "LARP_TEXTURE_DETAIL=1"
if %RAM_GB% LSS 24 if not defined LARP_KEPT_MIPS_MB set "LARP_KEPT_MIPS_MB=128"
if %RAM_GB% LSS 24 echo Low RAM: texture detail 1 level down, small mip cache. Edit test-env.txt to change.
rem Arc 130V/140V (8 Xe2 cores): frame generation 2x from the start.
if "%PROFILE%"=="lunar" if not defined LARP_XESS_FG set "LARP_XESS_FG=2"

rem Overrides, one NAME=VALUE a line (lines starting with # are skipped).
if exist "%ROOT%test-env.txt" for /f "usebackq eol=# tokens=* delims=" %%a in ("%ROOT%test-env.txt") do (set "%%a" & echo override: %%a)

rem ---- 5. OptiScaler (loaded as dxgi.dll for this run only) ----
if exist "%ROOT%bin\dxgi.dll" del "%ROOT%bin\dxgi.dll" >nul 2>&1
if "%NO_OPTISCALER%"=="1" goto :launch
if not exist "%ROOT%bin\OptiScaler.dll" call "%ROOT%install-addons.cmd"
if not exist "%ROOT%bin\OptiScaler.dll" echo No OptiScaler in bin: plain XeSS this run.
if exist "%ROOT%bin\OptiScaler.dll" copy /y "%ROOT%bin\OptiScaler.dll" "%ROOT%bin\dxgi.dll" >nul

:launch
for /f %%d in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmmss"') do set "STAMP=%%d"
rem Keep the 10 newest logs.
powershell -NoProfile -Command "Get-ChildItem '%ROOT%logs\play-2*.log' | Sort-Object Name -Descending | Select-Object -Skip 10 | Remove-Item -Force" >nul 2>&1
echo Starting... log: logs\play-%STAMP%.log
"%ROOT%bin\larp.exe" run --console series-s --execute "%LARP_GAME_DIR%\game_scarlett_master.exe" > "%ROOT%logs\play-%STAMP%.log" 2>&1
set "CODE=%errorlevel%"
del "%ROOT%bin\dxgi.dll" >nul 2>&1
copy /y "%ROOT%logs\play-%STAMP%.log" "%ROOT%logs\play-latest.log" >nul
echo exit %CODE%
if not "%CODE%"=="0" pause
exit /b %CODE%

:no_game
echo No valid game folder picked. Run Play.cmd again.
pause
exit /b 1
