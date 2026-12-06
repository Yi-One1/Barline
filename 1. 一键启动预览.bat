@echo off
rem Barline dev launcher: close the running instance, build latest code, then run it.
rem Usage: double-click me anytime to check the newest changes (incremental build, fast if unchanged).
rem
rem v1.11.0 preview flow notes:
rem  - The exe is BUILT, not packaged: nothing is copied into deliverables\ here.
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
rem 预览模式：把日志级别提到 debug，设置变更 / 动作 / 媒体事件都会写进日志。
set "BARLINE_LOG=debug"
start "" "%~dp0target\release\barline.exe"
echo Started. If the widget does not show up, check the tray icon.
echo.
echo ---------------- live log (Ctrl+C stops watching; app keeps running) ----------------
rem 日志在「当前数据目录」；默认 %LOCALAPPDATA%\Barline，用户改过数据目录则读 config.json。
rem 这里实时跟踪日志，所以本窗口能直接看到软件正在做什么，而不是只停在构建输出。
pwsh -NoProfile -Command "$root = Join-Path $env:LOCALAPPDATA 'Barline'; $dir = $root; $cfg = Join-Path $root 'config.json'; if (Test-Path -LiteralPath $cfg) { try { $j = Get-Content -Raw -LiteralPath $cfg | ConvertFrom-Json; if ($j.storage.data_dir) { $dir = [string]$j.storage.data_dir } } catch {} }; $log = Join-Path $dir 'barline.log'; $n = 0; while (-not (Test-Path -LiteralPath $log) -and $n -lt 50) { Start-Sleep -Milliseconds 200; $n++ }; if (-not (Test-Path -LiteralPath $log)) { $log = Join-Path $root 'barline.log' }; Write-Host ('Log: ' + $log); if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 20 -Wait } else { Write-Host '[WARN] log not found - check whether barline.exe is running.'; Read-Host 'Press Enter to exit' }"
exit /b 0
