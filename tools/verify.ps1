# Run from the repository root after building the release probe example.
param([string]$OutputDirectory = (Join-Path ([IO.Path]::GetTempPath()) ("Kubost-" + [guid]::NewGuid().ToString("N"))), [switch]$CapturesOnly)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path 'target/phase5-release/release/examples/probe.exe').Path
if (!(Test-Path -LiteralPath $OutputDirectory)) { New-Item -ItemType Directory -Path $OutputDirectory | Out-Null }
$OutputDirectory = (Resolve-Path -LiteralPath $OutputDirectory).Path
if ($OutputDirectory.StartsWith((Get-Location).Path + '\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Choose a new temporary directory outside the repository.' }
if (Get-ChildItem -LiteralPath $OutputDirectory -Force) { throw 'Use a fresh directory.' }
& $exe $OutputDirectory
if ($LASTEXITCODE -ne 0) { throw "Surface capture exited $LASTEXITCODE" }
Add-Type -AssemblyName System.Drawing
foreach ($file in (Get-ChildItem -LiteralPath $OutputDirectory -Filter '*.bmp' -File)) {
    $bitmap = [Drawing.Bitmap]::FromFile($file.FullName)
    try { $bitmap.Save([IO.Path]::ChangeExtension($file.FullName, '.png'), [Drawing.Imaging.ImageFormat]::Png) }
    finally { $bitmap.Dispose() }
    Remove-Item -LiteralPath $file.FullName
}
"Captured native surfaces in $OutputDirectory"
foreach ($required in 'shelf-six-glass','shelf-six-obsidian','shelf-last-glass','shelf-last-obsidian','shelf-qr-wifi','shelf-qr-internet','shelf-connecting','shelf-missing','shelf-beam-link','shelf-beam-note',
    'astrolabe-glass-before-subuh','astrolabe-obsidian-before-subuh','astrolabe-glass-before-ashar','astrolabe-obsidian-before-ashar','astrolabe-glass-after-isya','astrolabe-obsidian-after-isya',
    'external-player','clip-attached-white','clip-island-white','clip-sliver-white','clip-floating-sliver-white','clip-lean-white','clip-slide-white',
    'floating-sliver','floating-glass-white','attached-glass-dark','qr-transfer','ripple','weather-rain','weather-day','weather-night','kubo-umbrella','kubo-sunglasses','prayer-night','prayer-noon','sky-auto','sky-manual',
    'live-usb','live-busy','live-ejected','live-caps-on','live-caps-off','live-bluetooth','live-timer','live-timer-music','live-long-usb','live-long-bluetooth',
    'live-agent-working','live-agent-waiting','live-agent-done','live-agent-error','live-notify',
    'live-timer-done','live-sleep-done','live-idle-obsidian','live-idle-glass','live-active-obsidian','live-active-glass','live-settings') {
    if (!(Test-Path -LiteralPath (Join-Path $OutputDirectory "$required.png"))) { throw "Missing $required" }
}
$items = Get-ChildItem -LiteralPath $OutputDirectory -Filter '*.png' -File | Sort-Object @{Expression={if ($_.BaseName -like 'shelf-*') {-1} elseif ($_.BaseName -like 'astrolabe-*') {0} elseif ($_.BaseName -like 'clip-*') {1} else {2}}},Name
$gallery = @"
<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Kubost 1.5.0 · Native captures</title>
<style>
body{background:#101114;color:#eff2f7;font:15px Segoe UI,sans-serif;margin:4vw}
h1{font-size:26px}main{display:grid;gap:18px;grid-template-columns:repeat(auto-fit,minmax(min(100%,480px),1fr))}
figure{margin:0;background:#1a1c21;padding:16px;border-radius:15px}figcaption{margin-bottom:12px;color:#ccd3df}
img{display:block;max-width:100%;margin:auto}p{color:#a6aab5}
</style><h1>Kubost 1.5.0</h1><p>Isolated native captures · Open a frame at its original size</p><main>
"@
foreach ($item in $items) {
    $file = [Net.WebUtility]::HtmlEncode($item.Name)
    $label = [Net.WebUtility]::HtmlEncode(($item.BaseName -replace '-',' '))
    $gallery += "<figure><figcaption>$label</figcaption><a href='$file'><img loading='lazy' alt='$label' src='$file'></a></figure>"
}
$gallery += '</main></html>'
Set-Content -LiteralPath (Join-Path $OutputDirectory 'index.html') -Value $gallery -Encoding utf8
"Gallery $OutputDirectory\index.html ($($items.Count) frames)"
if ($CapturesOnly) { return }
if (-not ('KubostResidentPages' -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class KubostResidentPages {
 [DllImport("psapi.dll",SetLastError=true)]
 static extern bool QueryWorkingSet(IntPtr hProcess,[Out] IntPtr[] info, int bytes);
 public static long PrivateBytes(IntPtr handle) {
   IntPtr[] pages = new IntPtr[131072];
   if(!QueryWorkingSet(handle, pages, pages.Length * IntPtr.Size))
     throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
   long count=0;
   for(int i=1; i<=pages[0].ToInt64(); i++)
     if ((pages[i].ToInt64() & 0x100)==0) count++;
   return count*Environment.SystemPageSize;
 }
}
"@
}
$start = [Diagnostics.ProcessStartInfo]::new($exe)
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$start.CreateNoWindow = $true
$probe = [Diagnostics.Process]::Start($start)
$samples = @()
$nonzero = 0
$fullWindow = 0
$measured = @{}
$failures = @()
try {
    while ($null -ne ($line = $probe.StandardOutput.ReadLine())) {
        if ($line -like 'sample *') {
            $samples += $line.Substring(7)
            # Measure inside the blocked pump. Keep the full in-process delta below too.
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $duration = if ($samples[-1] -eq 'Critical') { 2000 } else { 4000 }
            [Threading.Thread]::Sleep(500)
            $probe.Refresh()
            $before = $probe.TotalProcessorTime
            $begin = $clock.ElapsedMilliseconds
            [Threading.Thread]::Sleep(1400)
            $probe.Refresh()
            $resident = $probe.WorkingSet64
            $private = [KubostResidentPages]::PrivateBytes($probe.Handle)
            $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($probe.Id) AND Name='msedgewebview2.exe'")
            $remaining = $begin + $duration - $clock.ElapsedMilliseconds
            if ($remaining -gt 0) { [Threading.Thread]::Sleep([int]$remaining) }
            $probe.Refresh()
            $cpu = ($probe.TotalProcessorTime - $before).TotalMilliseconds
            $end = $clock.ElapsedMilliseconds
            $measured[$samples[-1]] = $end
            "observer $($samples[-1]) from=$begin to=$end ms cpu_ms=$($cpu.ToString('F4',[Globalization.CultureInfo]::InvariantCulture))"
            if ($cpu -ne 0) { $nonzero++; $failures += "$line independent CPU $cpu ms" }
            if ($children.Count) { $failures += "$line WebView2 child detected" }
            if ($samples[-1] -notin 'LivePaused','ExpandedLyrics','PanelClosed','Hidden' -and $resident -ge 16MB) {
                $failures += "$line compact working set at or above 16 MiB"
            }
            "$line WS=$resident B ($([math]::Round($resident/1MB,3)) MiB) private WS=$private B ($([math]::Round($private/1MB,3)) MiB) WebView2 children=$($children.Count)"
        } else {
            $line
            if ($line -match '^(\w+) elapsed=(\d+) ms cpu=([0-9.]+) ms draws=(\d+)') {
                if (!$measured.ContainsKey($Matches[1]) -or $measured[$Matches[1]] -ge [int]$Matches[2]) { $failures += "Observer timing outside $line" }
                if ([double]::Parse($Matches[3], [Globalization.CultureInfo]::InvariantCulture) -ne 0) {
                    $fullWindow++
                    $failures += "$line full process CPU delta"
                }
                if ([int]$Matches[4] -ne 0) { $failures += $line }
            }
        }
    }
    $probe.WaitForExit()
    "Independent observer: $($measured.Count) samples, $nonzero nonzero CPU deltas. Full-window process counters: $fullWindow nonzero deltas."
    if ($measured.Count -ne 16) { throw 'Incomplete observations' }
    foreach ($required in 'Active','Idle','DeepSleep','Sliver','FloatingSliver','StaticLyrics','ExpandedLyrics','Hidden','LivePaused','AgentRest','SettledAfterClose') {
        if ($samples -notcontains $required) { throw "Missing measurement $required" }
    }
    if ($probe.ExitCode -ne 0) { throw "Live probe exited $($probe.ExitCode)" }
} finally {
    if (!$probe.HasExited) { $probe.WaitForExit() }
    $probe.Dispose()
}
& $exe --gpu
if ($LASTEXITCODE -ne 0) { throw "GPU stress exited $LASTEXITCODE" }
if ($failures.Count) { throw ($failures -join [Environment]::NewLine) }
