# start-test.ps1 <folder>: installs and starts the finished Windows files of a release, on a throw-away machine at GitHub.
# <folder>/store holds the .msix, <folder>/direct the Setup.exe, the .msi and the ZIP. Builds nothing, publishes nothing.
param([Parameter(Mandatory)] [string] $Root)
$ErrorActionPreference = 'Stop'
$failed = [Collections.Generic.List[string]]::new()
$say = { param($text) Write-Host "RESULT $text" }
$scratch = Join-Path $env:RUNNER_TEMP 'start-test'; New-Item -ItemType Directory -Path $scratch | Out-Null
$sdk = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\10.*\x64' -Directory | Sort-Object { [version](Split-Path $_.Parent.FullName -Leaf) } -Descending)[0].FullName
$sum = { param($path) (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }

# Starts a program as smoke_msix.ps1 starts the unpacked one: own data folder, no sending. A window, and still there after 10 seconds.
function Test-Start([string] $Name, [string] $Exe) {
    $data = Join-Path $scratch ("data-" + [guid]::NewGuid().ToString('N')); New-Item -ItemType Directory -Path $data | Out-Null
    $info = [Diagnostics.ProcessStartInfo]::new(); $info.FileName = $Exe; $info.WorkingDirectory = Join-Path $env:WINDIR 'System32'; $info.UseShellExecute = $false
    $info.Environment['LOCALAPPDATA'] = $data; $info.Environment['BIR_DATABASE_PATH'] = Join-Path $data 'test.db'
    foreach ($key in 'BIR_SFTP_DRY_RUN', 'BUWIZ_NO_KEYCHAIN', 'EBIR_TEST_ENV') { $info.Environment[$key] = '1' }
    $process = [Diagnostics.Process]::Start($info)
    try {
        $until = (Get-Date).AddSeconds(60)
        while ((Get-Date) -lt $until -and -not $process.HasExited -and $process.MainWindowHandle -eq [IntPtr]::Zero) { Start-Sleep 1; $process.Refresh() }
        if ($process.HasExited) { throw "$Name ended before it showed a window, exit code $($process.ExitCode)" }
        if ($process.MainWindowHandle -eq [IntPtr]::Zero) { throw "$Name showed no window within 60 seconds" }
        $title = $process.MainWindowTitle; Start-Sleep 10; $process.Refresh()
        if ($process.HasExited) { throw "$Name ended within 10 seconds, exit code $($process.ExitCode)" }
        & $say "$($Name): started, window '$title', still there after 10 seconds, answers: $($process.Responding), exe $(& $sum $Exe)"
    } finally { if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() } }
}
function Step([string] $Name, [scriptblock] $Do) {
    Write-Host "== $Name"
    try { & $Do } catch { $failed.Add($Name); & $say "$Name FAILED: $($_.Exception.Message)" }
}
function Only([string] $Folder, [string] $Filter) {
    $found = @(Get-ChildItem (Join-Path $Root $Folder) -Filter $Filter -File -Recurse); if ($found.Count -ne 1) { throw "$($found.Count) files $Filter in $Folder" }; $found[0].FullName
}
function Programs { @(Get-ChildItem "$env:LOCALAPPDATA", "$env:APPDATA", $env:ProgramFiles, ${env:ProgramFiles(x86)} -Filter eBIRForms.exe -File -Recurse -ErrorAction SilentlyContinue) }

Step 'sums' {
    foreach ($list in Get-ChildItem $Root -Filter 'SHA256SUMS*.txt' -File -Recurse) {
        foreach ($line in Get-Content $list.FullName) {
            $want, $name = $line -split '\s+', 2; $file = Join-Path $list.DirectoryName $name.Trim()
            if ((& $sum $file) -ne $want) { throw "$name is not the file of its list" }
            & $say "sum $name $want as in its list; signature: $((Get-AuthenticodeSignature $file).Status)"
        }
    }
}
Step 'Store package' {
    $msix = Only 'store' '*.msix'; $layout = Join-Path $scratch 'layout'
    & "$sdk\MakeAppx.exe" unpack /p $msix /d $layout /o | Select-Object -Last 1; if ($LASTEXITCODE) { throw 'unpack failed' }
    foreach ($made in 'AppxBlockMap.xml', '[Content_Types].xml', 'AppxSignature.p7x') { Remove-Item -LiteralPath (Join-Path $layout $made) -ErrorAction SilentlyContinue }
    & $say "Store package: exe $(& $sum (Join-Path $layout 'eBIRForms.exe'))"
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Buwiz Forms start test' -CertStoreLocation 'Cert:\CurrentUser\My'
    try {
        $manifest = Join-Path $layout 'AppxManifest.xml'; $text = [IO.File]::ReadAllText($manifest)
        $new = $text.Replace('Publisher="CN=04F86D81-D5D3-4477-A363-0CAE79356A84"', "Publisher=`"$($cert.Subject)`""); if ($new -ceq $text) { throw 'publisher not found' }
        [IO.File]::WriteAllText($manifest, $new, [Text.UTF8Encoding]::new($false))
        $copy = Join-Path $scratch 'copy.msix'; & "$sdk\MakeAppx.exe" pack /d $layout /p $copy /o | Select-Object -Last 1; if ($LASTEXITCODE) { throw 'pack failed' }
        & "$sdk\signtool.exe" sign /fd SHA256 /sha1 $cert.Thumbprint $copy; if ($LASTEXITCODE) { throw 'sign failed' }
        $cer = Join-Path $scratch 'copy.cer'; Export-Certificate -Cert $cert -FilePath $cer | Out-Null
        & powershell.exe -NoProfile -File scripts/smoke_msix.ps1 -Package $copy -Certificate $cer -RequireActivation | Where-Object { $_ -notmatch '^Extracting file' }
        if ($LASTEXITCODE) { throw "smoke_msix.ps1 ended with $LASTEXITCODE" }
        & $say 'Store package: smoke_msix.ps1 passed (install, start unpacked, start as an installed app)'
    } finally { Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey }
}
Step 'Setup.exe' {
    if (Programs) { throw 'a copy is already installed' }
    $setup = Start-Process (Only 'direct' '*-Setup.exe') -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    if ($setup.ExitCode) { throw "Setup ended with $($setup.ExitCode)" }
    Get-Process eBIRForms -ErrorAction SilentlyContinue | Stop-Process -Force
    $exe = Programs; if ($exe.Count -ne 1) { throw "$($exe.Count) installed programs" }
    & $say "Setup.exe: installed to $($exe[0].DirectoryName.Replace($env:LOCALAPPDATA, '%LOCALAPPDATA%'))"
    try { Test-Start 'Setup.exe' $exe[0].FullName } finally {
        $remover = @(Get-ChildItem (Split-Path $exe[0].DirectoryName) -Filter 'unins*.exe' -File)[0].FullName
        $gone = Start-Process $remover -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru; Start-Sleep 3
    }
    if ($gone.ExitCode -or (Programs)) { throw 'the removal left the program' }
    & $say 'Setup.exe: removed again'
}
Step 'msi' {
    if (Programs) { throw 'a copy is already installed' }
    $msi = Only 'direct' '*.msi'; $log = Join-Path $scratch 'msi.log'
    $run = Start-Process msiexec.exe -ArgumentList '/i', "`"$msi`"", '/qn', '/norestart', '/l*v', "`"$log`"" -Wait -PassThru
    if ($run.ExitCode -notin 0, 3010) { Get-Content $log -Tail 60; throw "msiexec ended with $($run.ExitCode)" }
    $exe = Programs; if ($exe.Count -ne 1) { throw "$($exe.Count) installed programs" }
    & $say "msi: installed to $($exe[0].DirectoryName.Replace($env:LOCALAPPDATA, '%LOCALAPPDATA%')), exit code $($run.ExitCode)"
    try { Test-Start 'msi' $exe[0].FullName } finally { $gone = Start-Process msiexec.exe -ArgumentList '/x', "`"$msi`"", '/qn', '/norestart' -Wait -PassThru }
    if ($gone.ExitCode -notin 0, 3010 -or (Programs)) { throw "the removal ended with $($gone.ExitCode) or left the program" }
    & $say 'msi: removed again'
}
Step 'ZIP' {
    $zip = Join-Path $scratch 'zip'; Expand-Archive -LiteralPath (Only 'direct' '*-windows-x86_64.zip') -DestinationPath $zip
    $exe = @(Get-ChildItem $zip -Filter eBIRForms.exe -File -Recurse); if ($exe.Count -ne 1) { throw "$($exe.Count) programs" }
    Test-Start 'ZIP' $exe[0].FullName
}
& $say "all: $(if ($failed.Count) { 'FAILED: ' + ($failed -join ', ') } else { 'passed' })"
exit $failed.Count
