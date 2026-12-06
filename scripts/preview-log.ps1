# 预览 bat 的实时日志：解析当前数据目录（兼容自定义），跟踪 barline.log。
# 程序退出（包括被下一次启动关闭）后，本脚本立即返回，cmd 窗口随之关闭。
$ErrorActionPreference = 'SilentlyContinue'

$root = Join-Path $env:LOCALAPPDATA 'Barline'
$dir = $root
$cfg = Join-Path $root 'config.json'
if (Test-Path -LiteralPath $cfg) {
    try {
        $j = Get-Content -Raw -LiteralPath $cfg | ConvertFrom-Json
        if ($j.storage.data_dir) { $dir = [string]$j.storage.data_dir }
    } catch {}
}

$log = Join-Path $dir 'barline.log'
for ($i = 0; $i -lt 50 -and -not (Test-Path -LiteralPath $log); $i++) {
    Start-Sleep -Milliseconds 200
}
if (-not (Test-Path -LiteralPath $log)) {
    $log = Join-Path $root 'barline.log'
}

function Get-BarlineProcess {
    Get-Process -Name barline -ErrorAction SilentlyContinue | Select-Object -First 1
}

# 等程序起来，最多 5 秒。
$proc = Get-BarlineProcess
for ($i = 0; $i -lt 25 -and -not $proc; $i++) {
    Start-Sleep -Milliseconds 200
    $proc = Get-BarlineProcess
}
if (-not $proc) {
    Write-Host '[WARN] barline.exe 没有启动 - 请检查上面的构建输出。'
    Read-Host '按 Enter 关闭窗口'
    exit 1
}

Write-Host ('Log: ' + $log)
$known = 0
if (Test-Path -LiteralPath $log) {
    # 先给出尾部 20 行作为上下文，之后只追加新内容。
    $known = (Get-Item -LiteralPath $log).Length
    Get-Content -LiteralPath $log -Tail 20
}

$goneNotice = 'barline.exe 已退出，预览窗口自动关闭。'
while ($true) {
    if (-not (Get-BarlineProcess)) {
        Write-Host ''
        Write-Host $goneNotice
        break
    }
    if (Test-Path -LiteralPath $log) {
        $size = (Get-Item -LiteralPath $log).Length
        if ($size -lt $known) { $known = 0 }   # 日志被轮转或清空
        if ($size -gt $known) {
            $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
            try {
                [void]$fs.Seek($known, 'Begin')
                $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)
                $chunk = $sr.ReadToEnd()
                $sr.Dispose()
            } finally {
                $fs.Dispose()
            }
            if ($chunk) { Write-Host -NoNewline $chunk }
            $known = $size
        }
    }
    Start-Sleep -Milliseconds 250
}
