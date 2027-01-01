# Run from the repository root after building the release probe example.
param([string]$OutputDirectory = (Join-Path ([IO.Path]::GetTempPath()) ("Kubost-" + [guid]::NewGuid().ToString("N"))), [switch]$CapturesOnly)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path 'target/phase3a-release/release/examples/probe.exe').Path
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
foreach ($required in 'floating-sliver','floating-glass-white','attached-glass-dark','qr-transfer','ripple','weather-rain','weather-day','weather-night','kubo-umbrella','kubo-sunglasses','prayer-night','prayer-noon','sky-auto','sky-manual') {
    if (!(Test-Path -LiteralPath (Join-Path $OutputDirectory "$required.png"))) { throw "Missing $required" }
}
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
try {
    while ($null -ne ($line = $probe.StandardOutput.ReadLine())) {
        if ($line -like 'sample *') {
            $samples += $line.Substring(7)
            Start-Sleep -Milliseconds 2000
            $probe.Refresh()
            $resident = $probe.WorkingSet64
            $private = [KubostResidentPages]::PrivateBytes($probe.Handle)
            $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($probe.Id) AND Name='msedgewebview2.exe'")
            "$line WS=$resident B ($([math]::Round($resident/1MB,3)) MiB) private WS=$private B ($([math]::Round($private/1MB,3)) MiB) WebView2 children=$($children.Count)"
        } else { $line }
    }
    $probe.WaitForExit()
    foreach ($required in 'Active','Idle','DeepSleep','Sliver','FloatingSliver','StaticLyrics','ExpandedLyrics','Hidden','SettledAfterClose') {
        if ($samples -notcontains $required) { throw "Missing measurement $required" }
    }
    if ($probe.ExitCode -ne 0) { throw "Live probe exited $($probe.ExitCode)" }
} finally {
    if (!$probe.HasExited) { $probe.WaitForExit() }
    $probe.Dispose()
}
