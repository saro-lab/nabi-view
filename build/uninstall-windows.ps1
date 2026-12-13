[CmdletBinding()]
param([string]$PortableDir, [switch]$Preview)

$ErrorActionPreference = 'Stop'
$exe = 'nabi-view.exe'
$classes = 'HKCU:\Software\Classes'
$clsid = '{6B130EF4-E2C7-4BFD-A5A9-62CD3BF82F40}'
$server = "$classes\CLSID\$clsid"
$directories = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)

function Test-LinkedPath([string]$Path) {
    $entry = Get-Item -Force -LiteralPath $Path
    while ($entry) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $true }
        if ($entry -is [IO.FileInfo]) { $entry = $entry.Directory } else { $entry = $entry.Parent }
    }
    return $false
}

function Add-PortableDirectory([string]$Path) {
    if (!$Path) { return }
    $file = Join-Path $Path $exe
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        if (Test-LinkedPath $file) { throw "Linked install path, use the real directory: $file" }
        [void]$directories.Add((Get-Item -LiteralPath $file).Directory.FullName)
    }
}

function Default-Value([string]$Key) {
    if (Test-Path -LiteralPath $Key) { (Get-Item -LiteralPath $Key).GetValue('') }
}

function Remove-Registration([string]$Key) {
    if (Test-Path -LiteralPath $Key) {
        Write-Output "Unregister: $Key"
        if (!$Preview) { Remove-Item -LiteralPath $Key -Recurse -Force }
    }
}

function Remove-OwnedValue([string]$Key, [string]$Name, [string]$Value) {
    if ((Test-Path -LiteralPath $Key) -and (Get-Item -LiteralPath $Key).GetValue($Name) -eq $Value) {
        Write-Output "Unregister: $Key -> $Name"
        if (!$Preview) { Remove-ItemProperty -LiteralPath $Key -Name $Name }
    }
}

if ($PortableDir) {
    if (!(Test-Path -LiteralPath (Join-Path $PortableDir $exe) -PathType Leaf)) {
        throw "Expected $exe in $PortableDir"
    }
    Add-PortableDirectory $PortableDir
}
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
$roots = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, "$env:LOCALAPPDATA\Programs",
           $env:LOCALAPPDATA, "$env:USERPROFILE\Downloads", $desktop)
foreach ($root in $roots) {
    if (!$root -or !(Test-Path -LiteralPath $root -PathType Container)) { continue }
    foreach ($dir in Get-ChildItem -LiteralPath $root -Directory -Filter '*NABI*') {
        if ($dir.Name -match '(?i)nabi[ ._-]*view') {
            Add-PortableDirectory $dir.FullName
            Add-PortableDirectory (Join-Path $dir.FullName 'NABI View')
        }
    }
}
Add-PortableDirectory (Get-Location).Path

$handlers = @('{E357FCCD-A995-4576-B01F-234630154E96}', '{8895B1C6-B41F-4C1C-A562-0D564250836F}')
$dll = Default-Value "$server\InprocServer32"
if ($dll -and [IO.Path]::GetFileName($dll) -eq 'nabi-shell-preview.dll') {
    $dllDir = Split-Path -LiteralPath $dll
    Add-PortableDirectory (Split-Path -LiteralPath $dllDir)
}
foreach ($commandKey in @("$classes\Applications\$exe\shell\open\command", "$classes\NabiView.Image\shell\open\command")) {
    $command = Default-Value $commandKey
    if ($command -match '^\s*"([^"]+)"' -and [IO.Path]::GetFileName($Matches[1]) -eq $exe) {
        Add-PortableDirectory (Split-Path -LiteralPath $Matches[1])
    }
}

$running = @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($exe)) -ErrorAction SilentlyContinue)
foreach ($process in $running) {
    if ($process.SessionId -ne (Get-Process -Id $PID).SessionId) { continue }
    if ($process.Path -and $process.Path -notmatch '\\WindowsApps\\') {
        Add-PortableDirectory (Split-Path -LiteralPath $process.Path)
    }
    if (!$Preview -and !$process.HasExited) {
        if (!$process.CloseMainWindow() -or !$process.WaitForExit(5000)) {
            throw "Close $exe and run the uninstaller again."
        }
    }
}

$store = Get-Content -LiteralPath (Join-Path $PSScriptRoot '..\platforms\windows\store-identity.json') -Raw | ConvertFrom-Json
foreach ($identity in @($store, @{name='NabiView.Development'; publisher='CN=NabiView Development'})) {
    foreach ($package in Get-AppxPackage -Name $identity.name | Where-Object Publisher -EQ $identity.publisher) {
        Write-Output "Remove MSIX: $($package.PackageFullName)"
        if (!$Preview) { Remove-AppxPackage -Package $package.PackageFullName }
    }
}
if (Test-Path -LiteralPath $classes) {
    foreach ($ext in Get-ChildItem -LiteralPath $classes | Where-Object PSChildName -Like '.*') {
        foreach ($handler in $handlers) {
            $key = "$classes\$($ext.PSChildName)\shellex\$handler"
            if ((Default-Value $key) -eq $clsid) { Remove-Registration $key }
        }
    }
}
Remove-Registration $server
Remove-OwnedValue 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PreviewHandlers' $clsid 'NABI View preview'
Remove-OwnedValue 'HKCU:\Software\RegisteredApplications' 'NABI View' 'Software\NabiView\Capabilities'
Remove-Registration "$classes\NabiView.Image"
Remove-Registration 'HKCU:\Software\NabiView\Capabilities'
Remove-Registration "$classes\Applications\$exe"

foreach ($dir in $directories) {
    if ($dir -match '\\WindowsApps\\') { continue }
    $files = @($exe)
    $emptyDirs = @()
    $marker = Join-Path $dir '.nabi-package.json'
    if (Test-Path -LiteralPath $marker -PathType Leaf) {
        $package = Get-Content -LiteralPath $marker -Raw | ConvertFrom-Json
        if ($package.format -eq 1 -and $package.target -in @('x86_64-pc-windows-msvc','aarch64-pc-windows-msvc','x86_64-pc-windows-gnu')) {
            $files = @('icons\nabi-icon.svg','icons\nabi-icon.ico','icons\nabi-icon.icns')
            foreach ($size in @(16,20,24,32,40,48,64,128,256,512,1024)) {
                $files += "icons\png\nabi-icon-$size.png"
            }
            $files += @('previews\nabi_preview.dll','previews\nabi-shell-preview.dll','previews\register.ps1',
                        'LICENSE','THIRD_PARTY.md','THIRD_PARTY_NOTICES.txt',$exe,'.nabi-package.json')
            $emptyDirs = @('icons\png','icons','previews','')
        }
    }
    foreach ($name in $files) {
        $path = Join-Path $dir $name
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            if (Test-LinkedPath $path) { throw "Linked package resource: $path" }
            Write-Output "Remove file: $path"
            if (!$Preview) { Remove-Item -LiteralPath $path -Force }
        }
    }
    foreach ($sub in $emptyDirs) {
        $path = if ($sub) { Join-Path $dir $sub } else { $dir }
        if ([IO.Directory]::Exists($path) -and !(Test-LinkedPath $path) -and [IO.Directory]::GetFileSystemEntries($path).Length -eq 0) {
            if (!$Preview) { [IO.Directory]::Delete($path) }
        }
    }
}
if (!$Preview) {
    Add-Type -Namespace NabiUninstall -Name Shell -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr item1, System.IntPtr item2);'
    [NabiUninstall.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
}
Write-Output 'For another extracted copy, run uninstall.bat -PortableDir "path to package".'
