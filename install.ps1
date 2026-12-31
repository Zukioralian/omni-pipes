<#
.SYNOPSIS
    Installer for rustpipes by Zukioralian (Windows).

.EXAMPLE
    .\install.ps1                 # interactive
    .\install.ps1 -Yes
    .\install.ps1 -FromSource -Prefix C:\tools\rustpipes

    Installs from GitHub Releases, from source (git clone + cargo build),
    or from crates.io (cargo install). Default target:
    %LOCALAPPDATA%\rustpipes\bin
#>
[CmdletBinding()]
param(
    [switch]$FromRelease,
    [switch]$FromSource,
    [switch]$FromCrates,
    [string]$Prefix,
    [switch]$Yes,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'

$Project = 'rustpipes'
$Alias = 'pipes'
$Crate = 'rustpipes'
$GitHubUser = 'Zukioralian'
$Ru = ($env:LANG -like 'ru*') -or ((Get-Culture).Name -like 'ru*')

function Msg([string]$RuText, [string]$EnText) {
    if ($Ru) { $RuText } else { $EnText }
}
function Info([string]$Text) { Write-Host "==> $Text" -ForegroundColor Cyan }
function Ok([string]$Text)   { Write-Host " ok $Text" -ForegroundColor Green }
function Warn([string]$Text) { Write-Host "warn $Text" -ForegroundColor Yellow }
function Err([string]$Text)  { Write-Host "err $Text" -ForegroundColor Red }

function Show-Usage {
    if ($Ru) {
        @"
Установщик $Project (github.com/$GitHubUser/$Project)

Использование: .\install.ps1 [опции]

Опции:
  -FromRelease   готовый архив из GitHub Releases (по умолчанию)
  -FromSource    собрать из исходников (git clone + cargo build)
  -FromCrates    cargo install с crates.io
  -Prefix DIR    куда ставить (по умолчанию %LOCALAPPDATA%\rustpipes\bin)
  -Yes           без вопросов: релиз и алиас $Alias
  -Help          эта справка

Без аргументов скрипт спросит способ установки, папку и алиас.
"@
    } else {
        @"
Installer for $Project (github.com/$GitHubUser/$Project)

Usage: .\install.ps1 [options]

Options:
  -FromRelease   prebuilt archive from GitHub Releases (default)
  -FromSource    build from source (git clone + cargo build)
  -FromCrates    cargo install from crates.io
  -Prefix DIR    install directory (default %LOCALAPPDATA%\rustpipes\bin)
  -Yes           no questions: release and the $Alias alias
  -Help          this help

With no arguments the script asks for the method, directory, and alias.
"@
    }
}

if ($Help) { Show-Usage; exit 0 }

function Ask([string]$Question, [string]$Default) {
    $answer = Read-Host "$Question [$Default]"
    if ([string]::IsNullOrWhiteSpace($answer)) { return $Default }
    return $answer.Trim()
}

function Ask-Yes([string]$Question, [bool]$DefaultYes) {
    $hint = if ($DefaultYes) { 'Y/n' } else { 'y/N' }
    $answer = Read-Host "$Question [$hint]"
    if ([string]::IsNullOrWhiteSpace($answer)) { return $DefaultYes }
    return $answer.Trim() -match '^(y|yes|д|да)$'
}

function Get-CrateName([string]$Project) {
    return $Crate
}

$Selected = @($Project)
$Interactive = -not $Yes

# ------------------------------------------------------------ pick mode
$Mode = $null
if ($FromRelease) { $Mode = 'release' }
if ($FromSource)  { $Mode = 'source' }
if ($FromCrates)  { $Mode = 'crates' }
if (-not $Mode) {
    if ($Interactive) {
        Write-Host (Msg 'Как устанавливать?' 'How should I install?')
        Write-Host (Msg '  1) из GitHub Releases (готовые бинарники, быстро)' '  1) from GitHub Releases (prebuilt binaries, fast)')
        Write-Host (Msg '  2) из исходников (git clone + cargo build --release)' '  2) from source (git clone + cargo build --release)')
        Write-Host (Msg '  3) cargo install с crates.io' '  3) cargo install from crates.io')
        switch (Ask (Msg 'Выбор' 'Choice') '1') {
            '1' { $Mode = 'release' }
            '2' { $Mode = 'source' }
            '3' { $Mode = 'crates' }
            default { Warn 'unknown choice, using releases'; $Mode = 'release' }
        }
    } else {
        $Mode = 'release'
    }
}

# ------------------------------------------------------------ pick prefix
if (-not $Prefix) {
    $Prefix = Join-Path $env:LOCALAPPDATA 'rustpipes\bin'
    if ($Interactive) {
        $Prefix = Ask (Msg 'Куда ставить' 'Install directory') $Prefix
    }
}
New-Item -ItemType Directory -Force -Path $Prefix | Out-Null

# ------------------------------------------------------------ installers
function Install-Release([string]$Project) {
    $asset = "$Project-x86_64-pc-windows-gnu.tar.gz"
    $binNames = @("$Project.exe")
    $url = "https://github.com/$GitHubUser/$Project/releases/latest/download/$asset"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("rustpipes-install-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    try {
        Info "${Project}: $asset"
        $archive = Join-Path $tmp $asset
        try {
            Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
        } catch {
            Err "${Project}: no Windows archive in the latest release ($asset). Try -FromSource or -FromCrates."
            return $false
        }
        $unpacked = Join-Path $tmp 'unpacked'
        New-Item -ItemType Directory -Force -Path $unpacked | Out-Null
        if ($asset -like '*.zip') {
            Expand-Archive -Path $archive -DestinationPath $unpacked -Force
        } else {
            & tar -xzf $archive -C $unpacked
            if ($LASTEXITCODE -ne 0) { Err "${Project}: cannot unpack archive"; return $false }
        }
        $found = $null
        foreach ($name in $binNames) {
            $found = Get-ChildItem -Path $unpacked -Recurse -File -Filter $name |
                     Select-Object -First 1
            if ($found) { break }
        }
        if (-not $found) { Err "${Project}: binary not found in archive"; return $false }
        Copy-Item $found.FullName (Join-Path $Prefix "$Project.exe") -Force
        return $true
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Install-Source([string]$Project) {
    if (-not (Get-Command git -ErrorAction SilentlyContinue))   { Err 'git not found'; return $false }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Err 'cargo not found (https://rustup.rs)'; return $false }
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("rustpipes-install-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    try {
        Info "${Project}: git clone"
        & git clone --depth 1 "https://github.com/$GitHubUser/$Project.git" (Join-Path $tmp 'src')
        if ($LASTEXITCODE -ne 0) { Err "${Project}: clone failed"; return $false }
        Push-Location (Join-Path $tmp 'src')
        try {
            # no_std: nightly + build-std, same as build-small.sh.
            Info "${Project}: cargo +nightly build (build-std)"
            $env:RUSTFLAGS = '-Zunstable-options -Cpanic=immediate-abort -Copt-level=z -Cstrip=symbols -Zlocation-detail=none -Zfmt-debug=none'
            & cargo +nightly build --release -Z build-std=core,alloc,panic_abort
            Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
            if ($LASTEXITCODE -ne 0) { Err "${Project}: build failed"; return $false }
        } finally {
            Pop-Location
        }
        $built = Get-ChildItem -Path (Join-Path $tmp 'src\target') -Recurse -File `
                     -Filter "$Project.exe" |
                 Where-Object { $_.FullName -like '*\release\*' } |
                 Select-Object -First 1
        if (-not $built) { Err "${Project}: binary missing after build"; return $false }
        Copy-Item $built.FullName (Join-Path $Prefix "$Project.exe") -Force
        return $true
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Install-Crates([string]$Project) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Err 'cargo not found (https://rustup.rs)'; return $false }
    $crate = Get-CrateName $Project
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("rustpipes-install-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    try {
        Info "${Project}: cargo install $crate"
        & cargo install --root (Join-Path $tmp 'root') $crate
        if ($LASTEXITCODE -ne 0) { Err "${Project}: cargo install failed"; return $false }
        $built = Join-Path $tmp "root\bin\$Project.exe"
        if (-not (Test-Path $built)) { Err "${Project}: binary not produced by cargo install"; return $false }
        Copy-Item $built (Join-Path $Prefix "$Project.exe") -Force
        return $true
    } finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Verify-Install([string]$Project) {
    $bin = Join-Path $Prefix "$Project.exe"
    if (-not (Test-Path $bin)) { return }
    $line = $null
    foreach ($arg in @('--version', '-v', '--help', '-h')) {
        try {
            $out = & $bin $arg 2>&1 | Select-Object -First 1
            if ($LASTEXITCODE -eq 0 -and $out) { $line = "$out"; break }
        } catch { }
    }
    if ($line) { Ok "$Project -> $bin ($line)" } else { Ok "$Project -> $bin" }
}

# ------------------------------------------------------------ run installs
Write-Host ((Msg "Ставлю в $Prefix, способ: $Mode" "Installing into $Prefix, method: $Mode"))

$Installed = @()
$Failed = @()
foreach ($project in $Selected) {
    $done = switch ($Mode) {
        'release' { Install-Release $project }
        'source'  { Install-Source $project }
        'crates'  { Install-Crates $project }
    }
    if ($done) {
        Verify-Install $project
        $Installed += $project
    } else {
        $Failed += $project
    }
}

# ------------------------------------------------------------ alias (.cmd wrapper)
function New-AliasWrapper([string]$Project) {
    $wrapper = Join-Path $Prefix "$Alias.cmd"
    $existing = Get-Command $Alias -ErrorAction SilentlyContinue
    if ($existing -and $existing.Source -ne $wrapper) {
        Warn "${Alias}: already found at $($existing.Source), the new alias will shadow it if $Prefix comes first in PATH"
    }
    $content = "@echo off`r`n`"%~dp0$Project.exe`" %*`r`n"
    Set-Content -Path $wrapper -Value $content -Encoding Ascii -NoNewline
    Ok "$Alias -> $Project"
}

if ($Installed.Count -gt 0) {
    if ($Yes) {
        New-AliasWrapper $Project
    } elseif ($Interactive) {
        if (Ask-Yes ((Msg "Создать короткий алиас $Alias -> ${Project}?" "Create the short alias $Alias -> ${Project}?")) $true) {
            New-AliasWrapper $Project
        }
    }
}

# ------------------------------------------------------------ PATH
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$pathParts = @()
if ($userPath) { $pathParts = $userPath -split ';' | Where-Object { $_ } }
if ($pathParts -notcontains $Prefix) {
    Write-Host ''
    Write-Host (Msg "$Prefix нет в PATH пользователя." "$Prefix is not in your user PATH.")
    $addToPath = $false
    if ($Interactive) {
        $addToPath = Ask-Yes (Msg 'Добавить в PATH пользователя?' 'Add it to your user PATH?') $true
    }
    if ($addToPath) {
        $newPath = (@($pathParts) + $Prefix) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        $env:Path = "$env:Path;$Prefix"
        Ok (Msg 'Добавил в PATH, перезапусти терминал.' 'Added to PATH, restart your terminal.')
    } else {
        Write-Host (Msg 'Добавь вручную: Параметры -> Переменные среды -> Path, или:' `
                        'Add it manually via Environment Variables, or:')
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"`$env:Path;$Prefix`", 'User')"
    }
}

# ------------------------------------------------------------ summary
Write-Host ''
if ($Installed.Count -gt 0) {
    Write-Host ((Msg 'Готово: ' 'Done: ') + ($Installed -join ' '))
}
if ($Failed.Count -gt 0) {
    Err ((Msg 'Не получилось: ' 'Failed: ') + ($Failed -join ' '))
    exit 1
}
exit 0
