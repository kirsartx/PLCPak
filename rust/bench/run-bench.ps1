param(
    [string]$Root = (Join-Path $env:TEMP 'plcpak-bench'),
    [int]$S1Files = 30000,
    [int]$S1TotalMB = 2048,
    [int]$S2GB = 10,
    [int]$Runs = 3,
    [switch]$SkipS2
)
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$rust = Join-Path $repo 'rust'

Write-Host '构建 v1.0.75 CLI 与 Rust CLI…'
$csApp = Join-Path $Root 'cs\app'
$csData = Join-Path $Root 'cs\data'
$rsData = Join-Path $Root 'rs-data'
dotnet publish (Join-Path $repo 'winui\src\PLCPak.Cli\PLCPak.Cli.csproj') -c Release -r win-x64 --self-contained true -o $csApp | Out-Null
Push-Location $rust
cargo build --release -p plcpak-cli -p plcpak-benchgen
Pop-Location
$rsExe = Join-Path $rust 'target\release\plcpak-cli.exe'
$csExe = Join-Path $csApp 'PLCPak.Cli.exe'
$gen = Join-Path $rust 'target\release\plcpak-benchgen.exe'

$s1 = Join-Path $Root 's1\game'
$s2 = Join-Path $Root 's2\pack'
if (-not (Test-Path $s1)) {
    Write-Host "生成 S1（$S1Files 个文件，约 $S1TotalMB MB）…"
    & $gen s1 --out $s1 --data $rsData --files $S1Files --total-mb $S1TotalMB
}
if (-not $SkipS2 -and -not (Test-Path $s2)) {
    Write-Host "生成 S2（$S2GB GB）…"
    & $gen s2 --out $s2 --gb $S2GB
}

New-Item -ItemType Directory -Force $csData | Out-Null
Copy-Item (Join-Path $rsData 'AD-Samples') $csData -Recurse -Force
foreach ($d in @($csData, $rsData)) {
    Copy-Item (Join-Path $repo 'dev\7-Zip-Zstandard') $d -Recurse -Force
}
'{ "UseRecycleBin": false, "AdConfirmThreshold": 1000000, "UseScanCache": false }' | Set-Content -Encoding utf8 (Join-Path $csData 'compress-config.json')

function Measure-Median([scriptblock]$Block, [scriptblock]$Before = {}) {
    $times = @()
    for ($i = 0; $i -lt $Runs; $i++) {
        & $Before
        $times += (Measure-Command $Block).TotalSeconds
    }
    ($times | Sort-Object)[[int][math]::Floor($times.Count / 2)]
}

function Rs([string[]]$a) { $env:PLCPAK_DATA_DIR = $rsData; & $rsExe @a | Out-Null; Remove-Item Env:PLCPAK_DATA_DIR }
function Cs([string[]]$a) { & $csExe @a | Out-Null }
function Clear-Outputs { Get-ChildItem (Split-Path $s2) -File | Remove-Item -Force }

$rows = @()
function Add-Row($name, $cs, $rs) {
    $script:rows += [pscustomobject]@{ 项 = $name; 'v1.0.75 (s)' = [math]::Round($cs, 2); 'Rust (s)' = [math]::Round($rs, 2); 倍数 = [math]::Round($cs / [math]::Max($rs, 0.001), 1) }
}

Write-Host '启动（--version × 10）…'
$csStart = (Measure-Median { 1..10 | ForEach-Object { Cs @('--version') } }) / 10
$rsStart = (Measure-Median { 1..10 | ForEach-Object { Rs @('--version') } }) / 10
Add-Row '进程启动' $csStart $rsStart

Write-Host 'S1 首次扫描…'
Cs @('-Preview', '-Json', '-Path', $s1); Rs @('-Preview', '-Json', '-Path', $s1)
$csScan = Measure-Median { Cs @('-Preview', '-Json', '-Path', $s1) }
$rsScan = Measure-Median { Rs @('-Preview', '-Json', '-Path', $s1) } { Remove-Item (Join-Path $rsData 'plcpak.db*') -Force -ErrorAction SilentlyContinue }
Add-Row 'S1 首次扫描' $csScan $rsScan

Write-Host 'S1 重复预览…'
Rs @('-Preview', '-Json', '-Path', $s1)
$rsRepeat = Measure-Median { Rs @('-Preview', '-Json', '-Path', $s1) }
Add-Row 'S1 重复预览（v1.0.75 关闭缓存）' $csScan $rsRepeat

if (-not $SkipS2) {
    Write-Host 'S2 7z（v1.0.75 参数 vs Rust 最小体积 / 极速）…'
    $cs7z = Measure-Median { Cs @('-Compress', '-Format', '7z', '-Force', '-Path', $s2) } { Clear-Outputs }
    $rs7zSmall = Measure-Median { Rs @('-Compress', '-Format', '7z', '-Preset', 'smallest', '-Force', '-Path', $s2) } { Clear-Outputs }
    $rs7zFast = Measure-Median { Rs @('-Compress', '-Format', '7z', '-Preset', 'fastest', '-Force', '-Path', $s2) } { Clear-Outputs }
    $fastSize = (Get-ChildItem (Split-Path $s2) -File | Measure-Object Length -Sum).Sum
    Clear-Outputs; Cs @('-Compress', '-Format', '7z', '-Force', '-Path', $s2)
    $csSize = (Get-ChildItem (Split-Path $s2) -File | Measure-Object Length -Sum).Sum
    Add-Row 'S2 7z 最小体积' $cs7z $rs7zSmall
    Add-Row ("S2 7z 极速（体积 +{0:P0}）" -f (($fastSize - $csSize) / $csSize)) $cs7z $rs7zFast

    Write-Host 'S2 tar.zst…'
    $csTar = Measure-Median { Cs @('-Compress', '-Format', 'tar.zst', '-Force', '-Path', $s2) } { Clear-Outputs }
    $rsTar = Measure-Median { Rs @('-Compress', '-Format', 'tar.zst', '-Preset', 'smallest', '-Force', '-Path', $s2) } { Clear-Outputs }
    Add-Row 'S2 tar.zst（同级别）' $csTar $rsTar
    Clear-Outputs
}

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
$mem = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
$table = $rows | ConvertTo-Csv -NoTypeInformation | ConvertFrom-Csv
$md = @("# 里程碑 1 基准结果", "", "日期：$(Get-Date -Format 'yyyy-MM-dd HH:mm')；CPU：$cpu；内存：$mem GB；每项取 $Runs 次中位数。", "", "| 项 | v1.0.75 (s) | Rust (s) | 倍数 |", "|----|-------------|----------|------|")
foreach ($r in $table) { $md += "| $($r.项) | $($r.'v1.0.75 (s)') | $($r.'Rust (s)') | $($r.倍数)× |" }
$outFile = Join-Path $repo 'docs\superpowers\bench\m1-results.md'
New-Item -ItemType Directory -Force (Split-Path $outFile) | Out-Null
$md -join "`n" | Set-Content -Encoding utf8 $outFile
$rows | Format-Table -AutoSize
Write-Host "结果已写入 $outFile"
