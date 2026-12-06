@echo off
rem Barline dev launcher: close the running instance, build latest code, then run it.
rem Usage: double-click me anytime to check the newest changes (incremental build, fast if unchanged).
rem
rem v1.11.0 preview flow notes:
rem  - The exe is BUILT, not packaged: nothing is copied into dist\ here.
rem  - Version stays at the previous release number during acceptance; the bump and
rem    the packaged exe happen once, after you accept the result.
rem  - Always release profile, never debug: D2D + per-pixel transparency + 1s sampling
rem    are an order of magnitude slower in debug and would fake (or hide) stutter.
setlocal
cd /d "%~dp0"

rem A running instance owns the single-instance mutex, so a freshly built exe would
rem exit silently and you would keep looking at the OLD process. Close it first.
echo [1/4] Closing running barline.exe (if any) ...
tasklist /fi "imagename eq barline.exe" 2>nul | find /i "barline.exe" >nul
if not errorlevel 1 (
  taskkill /F /IM barline.exe >nul 2>&1
  rem Give the process / single-instance mutex a moment to disappear.
  timeout /t 2 /nobreak >nul
  tasklist /fi "imagename eq barline.exe" 2>nul | find /i "barline.exe" >nul
  if not errorlevel 1 (
    echo [WARN] barline.exe is still running - it may be elevated.
    echo        Quit it from the tray, then double-click me again.
    echo.
    pause
    exit /b 1
  )
)

echo [2/4] Building latest code ...
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build.ps1 -Task build
if errorlevel 1 (
  echo.
  echo [FAIL] Build failed. Check errors above.
  pause
  exit /b 1
)

echo.
echo [3/4] Artifact that will be started:
for %%F in ("target\release\barline.exe") do echo        %%~fF
for %%F in ("target\release\barline.exe") do echo        modified: %%~tF   size: %%~zF bytes
git rev-parse --short HEAD
echo.

echo [4/4] Starting barline.exe (debug log on) ...
rem Preview mode: raise the log level to debug so setting changes / actions / media events are logged.
rem BARLINE_PREVIEW=1 attaches the app to this console: closing this window exits the app.
set "BARLINE_LOG=debug"
set "BARLINE_PREVIEW=1"
start "" "%~dp0target\release\barline.exe"
echo Started. If the widget does not show up, check the tray icon.
echo.
echo ---------------- live log (closing this window also closes Barline) ----------------
rem The log lives in the current data dir (default %LOCALAPPDATA%\Barline; config.json can override it).
rem Tail it here so this window shows what the app is doing, not just the build output.
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\preview-log.ps1
exit /b 0
