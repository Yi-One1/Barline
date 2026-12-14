<#
  曲栏 Barline · 预览启动器（原「1. 一键启动预览.bat」的 PowerShell 版）

  做四件事：
    1. 关掉正在运行的旧实例——它占着单实例互斥体，不关的话新进程会静默退出，你看到的还是旧界面。
    2. 构建最新代码（release，不打包；没改动时增量构建很快），不往 dist\ 里放东西。
    3. 启动 target\release\barline.exe，并在本窗口实时跟踪日志（BARLINE_LOG=debug）。
    4. 窗口与程序联动：关窗口 → 曲栏跟着退出；曲栏退出 → 窗口自动关闭。

  用法：右键「使用 PowerShell 运行」，或在 pwsh 7 里执行
        pwsh -NoProfile -File "1. 一键启动预览.ps1"

  预览模式（BARLINE_PREVIEW=1）由本脚本设置：跳过自启项写入、跳过配置迁移，
  验收期间不碰正式版的配置与注册表。
#>

# 项目规定 PowerShell 只用 7：被 5.1 打开时转交给 pwsh 7 重开一个窗口，本窗口随即关闭。
if ($PSVersionTable.PSVersion.Major -lt 7) {
    Start-Process pwsh -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"{0}"' -f $PSCommandPath)
    return
}

$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch {}

$root = Split-Path -Parent $PSCommandPath
Set-Location -LiteralPath $root
$exe = Join-Path $root 'target\release\barline.exe'

function Write-Step([string]$Number, [string]$Text) {
    Write-Host ''
    Write-Host "[$Number/4] $Text" -ForegroundColor Cyan
}

function Stop-AndWait([string]$Message) {
    Write-Host ''
    Write-Host $Message -ForegroundColor Red
    Read-Host '按 Enter 关闭窗口'
    exit 1
}

Write-Host '曲栏 Barline · 预览启动器' -ForegroundColor Cyan
Write-Host '关闭本窗口 = 曲栏一起退出；曲栏退出 = 本窗口自动关闭。' -ForegroundColor DarkGray

# ---------------------------------------------------------------- 1. 关掉旧实例
Write-Step 1 '检查并关闭正在运行的曲栏'
$running = @(Get-Process -Name barline -ErrorAction SilentlyContinue)
if ($running.Count -eq 0) {
    Write-Host '    没有正在运行的实例。' -ForegroundColor Green
} else {
    foreach ($p in $running) {
        $path = '(路径不可读)'
        try { $path = $p.Path } catch {}
        Write-Host ("    结束 PID {0}：{1}" -f $p.Id, $path) -ForegroundColor DarkGray
    }
    Stop-Process -Name barline -Force -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 30 -and (Get-Process -Name barline -ErrorAction SilentlyContinue); $i++) {
        Start-Sleep -Milliseconds 100
    }
    if (Get-Process -Name barline -ErrorAction SilentlyContinue) {
        Stop-AndWait '[失败] barline.exe 还在运行（可能是管理员权限启动的）。请从托盘退出后再试。'
    }
    Write-Host '    已关闭，单实例互斥体已释放。' -ForegroundColor Green
}

# ---------------------------------------------------------------- 2. 构建最新代码
Write-Step 2 '构建最新代码（release，不打包）'
& pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'scripts\build.ps1') -Task build
if ($LASTEXITCODE -ne 0) {
    Stop-AndWait '[失败] 构建失败，错误见上方输出。'
}

# ---------------------------------------------------------------- 3. 产物信息
Write-Step 3 '将要启动的产物'
if (-not (Test-Path -LiteralPath $exe)) {
    Stop-AndWait "[失败] 构建没有产出 $exe。"
}
$file = Get-Item -LiteralPath $exe
$version = $file.VersionInfo.ProductVersion
Write-Host ("    {0}" -f $file.FullName)
Write-Host ("    版本 {0}    修改时间 {1:yyyy-MM-dd HH:mm:ss}    大小 {2:N0} 字节" -f $version, $file.LastWriteTime, $file.Length)
$commit = ''
try { $commit = (& git -C $root rev-parse --short HEAD 2>$null) } catch {}
if ($commit) { Write-Host ("    当前提交 {0}" -f $commit) }

# ---------------------------------------------------------------- 4. 启动并跟踪日志
Write-Step 4 '启动曲栏'
$env:BARLINE_LOG = 'debug'
$env:BARLINE_PREVIEW = '1'
try {
    $proc = Start-Process -FilePath $exe -WorkingDirectory (Split-Path -Parent $exe) -PassThru -ErrorAction Stop
} catch {
    Stop-AndWait ('[失败] 启动失败：' + $_.Exception.Message)
}

# 日志在 <exe 同级>\data；设置里改过数据目录就跟着 config.json 走。
$configRoot = Split-Path -Parent $exe
$dataDir = Join-Path $configRoot 'data'
$configFile = Join-Path $configRoot 'config.json'
if (Test-Path -LiteralPath $configFile) {
    try {
        $cfg = Get-Content -Raw -LiteralPath $configFile | ConvertFrom-Json
        if ($cfg.storage.data_dir) { $dataDir = [string]$cfg.storage.data_dir }
    } catch {}
}
$log = Join-Path $dataDir 'barline.log'
for ($i = 0; $i -lt 50 -and -not (Test-Path -LiteralPath $log); $i++) {
    Start-Sleep -Milliseconds 100
}

Write-Host ''
Write-Host '---------------- 实时日志 ----------------' -ForegroundColor DarkGray
$known = 0
try {
    if (Test-Path -LiteralPath $log) {
        Write-Host ("日志文件：{0}" -f $log) -ForegroundColor DarkGray
        $known = (Get-Item -LiteralPath $log).Length
        Get-Content -LiteralPath $log -Tail 20
    }
} catch {
    # 日志刚被清空或正在轮转，下一轮再看
}

# 用轮询而不是阻塞式跟踪：程序一退出就必须返回，窗口才能自动关闭。
while (-not $proc.HasExited) {
    try {
        if (Test-Path -LiteralPath $log) {
            $size = (Get-Item -LiteralPath $log).Length
            if ($size -lt $known) { $known = 0 }   # 日志 10 MB 轮转或被清空
            if ($size -gt $known) {
                $stream = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
                try {
                    [void]$stream.Seek($known, 'Begin')
                    $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8)
                    $chunk = $reader.ReadToEnd()
                    $reader.Dispose()
                } finally {
                    $stream.Dispose()
                }
                Write-Host -NoNewline $chunk
                $known = $size
            }
        }
    } catch {
        # 读失败（正在轮转 / 被占用），下一轮再试
    }
    Start-Sleep -Milliseconds 250
}

$proc.WaitForExit()
Write-Host ''
if ($proc.ExitCode -ne 0) {
    Write-Host ("曲栏异常退出（退出码 {0}），日志见上。" -f $proc.ExitCode) -ForegroundColor Red
} else {
    Write-Host '曲栏已退出，本窗口自动关闭。' -ForegroundColor Yellow
}
