$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root

function Write-Info([string]$Text) {
    Write-Host $Text
}

function Have-Command([string]$Name) {
    return [bool](Get-Command $Name -ErrorAction SilentlyContinue)
}

function Refresh-Path {
    $machine = [System.Environment]::GetEnvironmentVariable("Path", "Machine")
    $user = [System.Environment]::GetEnvironmentVariable("Path", "User")
    $env:Path = "$machine;$user;$env:USERPROFILE\.cargo\bin"
}

function Have-Winget {
    return (Have-Command "winget")
}

function Install-WingetPackage([string]$Id) {
    winget install --id $Id -e --accept-source-agreements --accept-package-agreements
}

function Ensure-Git {
    Refresh-Path
    if (Have-Command "git") {
        Write-Info "Git уже есть."
        return
    }
    Write-Info "Ставлю Git."
    if (Have-Winget) {
        Install-WingetPackage "Git.Git"
        Refresh-Path
    }
    if (-not (Have-Command "git")) {
        throw "Git не установился. Поставьте его с https://git-scm.com/install/windows и запустите файл ещё раз."
    }
}

function Ensure-Rust {
    Refresh-Path
    if (Have-Command "cargo") {
        Write-Info "Rust уже есть."
        return
    }
    Write-Info "Ставлю Rust. Это нужно один раз, чтобы собрать NoteSeal."
    if (Have-Winget) {
        try {
            Install-WingetPackage "Rustlang.Rustup"
            Refresh-Path
        } catch {
            Write-Info "Через winget Rust не встал, скачаю установщик сам."
        }
    }
    if (-not (Have-Command "cargo") -and -not (Have-Command "rustup")) {
        $arch = $env:PROCESSOR_ARCHITECTURE
        $url = if ($arch -eq "ARM64") {
            "https://static.rust-lang.org/rustup/dist/aarch64-pc-windows-msvc/rustup-init.exe"
        } else {
            "https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe"
        }
        $installer = Join-Path $env:TEMP "rustup-init.exe"
        Invoke-WebRequest -Uri $url -OutFile $installer
        & $installer -y --default-toolchain stable
        Refresh-Path
    }
    if (-not (Have-Command "cargo")) {
        throw "Rust установился, но команда cargo не находится. Закройте окно и запустите файл ещё раз."
    }
    Write-Info "Rust уже есть."
}

function Ensure-BuildTools {
    Refresh-Path
    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    $hasLinker = $false
    if (Test-Path $vswhere) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($installPath) { $hasLinker = $true }
    }
    if ($hasLinker) {
        Write-Info "Инструменты сборки Windows уже есть."
        return
    }
    Write-Info "Ставлю инструменты сборки Windows. Это может занять много времени."
    if (-not (Have-Winget)) {
        throw "Не найден winget. Поставьте Visual Studio Build Tools с компонентом C++ и запустите файл ещё раз."
    }
    winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-source-agreements --accept-package-agreements --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
}

try {
    Write-Info "NoteSeal"
    Write-Info "Сейчас проверю Windows и поставлю то, чего не хватает."
    Write-Info ""
    Ensure-Git
    Ensure-Rust
    Ensure-BuildTools
    Write-Info ""
    Write-Info "Собираю NoteSeal. Первый раз это может занять несколько минут."
    cargo install --path $Root --locked --force
    Refresh-Path
    if (-not (Have-Command "noteseal")) {
        throw "NoteSeal собрался, но программа не находится. Закройте окно и запустите файл ещё раз."
    }
    Write-Info ""
    Write-Info "Открываю NoteSeal. Это окно не закрывайте, пока пользуетесь программой."
    Write-Info ""
    & noteseal
} catch {
    Write-Host ""
    Write-Host $_.Exception.Message
    exit 1
}
