# 预览 bat 的实时日志：解析当前数据目录（兼容自定义），跟踪 barline.log。
# Ctrl+C 只停止查看，不会关闭曲栏。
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
$n = 0
while (-not (Test-Path -LiteralPath $log) -and $n -lt 50) {
    Start-Sleep -Milliseconds 200
    $n++
}
if (-not (Test-Path -LiteralPath $log)) {
    $log = Join-Path $root 'barline.log'
}

Write-Host ('Log: ' + $log)
if (Test-Path -LiteralPath $log) {
    Get-Content -LiteralPath $log -Tail 20 -Wait
} else {
    Write-Host '[WARN] log not found - check whether barline.exe is running.'
    Read-Host 'Press Enter to exit'
}
