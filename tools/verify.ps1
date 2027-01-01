# Run from the repository root after building the release probe example.
param([string]$OutputDirectory = (Join-Path ([IO.Path]::GetTempPath()) ("Kubost-" + [guid]::NewGuid().ToString("N"))), [switch]$CapturesOnly)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path 'target/phase3b-release/release/examples/probe.exe').Path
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
foreach ($required in 'floating-sliver','floating-glass-white','attached-glass-dark','qr-transfer','ripple','weather-rain','weather-day','weather-night','kubo-umbrella','kubo-sunglasses','prayer-night','prayer-noon','sky-auto','sky-manual',
    'live-usb','live-busy','live-ejected','live-caps-on','live-caps-off','live-bluetooth','live-timer','live-timer-music','live-long-usb','live-long-bluetooth',
    'live-agent-working','live-agent-waiting','live-agent-done','live-agent-error','live-notify',
    'live-timer-done','live-sleep-done','live-idle-obsidian','live-idle-glass','live-active-obsidian','live-active-glass','live-settings') {
    if (!(Test-Path -LiteralPath (Join-Path $OutputDirectory "$required.png"))) { throw "Missing $required" }
}
$items = Get-ChildItem -LiteralPath $OutputDirectory -Filter '*.png' -File | Sort-Object @{Expression={if ($_.BaseName -like 'live-*') {0} else {1}}},Name
$gallery = @"
<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Kubost 1.3.0 · Native captures</title>
<style>
body{background:#101114;color:#eff2f7;font:15px Segoe UI,sans-serif;margin:4vw}
h1{font-size:26px}main{display:grid;gap:18px;grid-template-columns:repeat(auto-fit,minmax(min(100%,480px),1fr))}
figure{margin:0;background:#1a1c21;padding:16px;border-radius:15px}figcaption{margin-bottom:12px;color:#ccd3df}
img{display:block;max-width:100%;margin:auto}p{color:#a6aab5}
</style><h1>Kubost 1.3.0</h1><p>Isolated native captures · Open a frame at its original size</p><main>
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
$failures = @()
try {
    while ($null -ne ($line = $probe.StandardOutput.ReadLine())) {
        if ($line -like 'sample *') {
            $samples += $line.Substring(7)
            Start-Sleep -Milliseconds 2000
            $probe.Refresh()
            $resident = $probe.WorkingSet64
            $private = [KubostResidentPages]::PrivateBytes($probe.Handle)
            $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($probe.Id) AND Name='msedgewebview2.exe'")
            if ($children.Count) { $failures += "$line WebView2 child detected" }
            if ($samples[-1] -notin 'LivePaused','ExpandedLyrics','PanelClosed','Hidden' -and $resident -ge 16MB) {
                $failures += "$line compact working set at or above 16 MiB"
            }
            "$line WS=$resident B ($([math]::Round($resident/1MB,3)) MiB) private WS=$private B ($([math]::Round($private/1MB,3)) MiB) WebView2 children=$($children.Count)"
        } else {
            $line
            if ($line -match 'cpu=([0-9.]+) ms draws=(\d+)' -and ([double]$Matches[1] -ne 0 -or [int]$Matches[2] -ne 0)) { $failures += $line }
        }
    }
    $probe.WaitForExit()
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
