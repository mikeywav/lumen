# Veroeffentlicht lumen auf GitHub unter deinem Account:
# legt das Repo "lumen" an, laedt den Code hoch und erstellt ein Release mit dem Installer.
# Fehlende Tools (Git, GitHub CLI) werden automatisch per winget installiert.
# Nicht "Stop": PowerShell 5.1 wuerde sonst bei jeder Meldung von gh/git abbrechen.
# Fehler werden unten ueber $LASTEXITCODE selbst geprueft.
$ErrorActionPreference = "Continue"
Set-Location $PSScriptRoot

$RepoName    = "lumen"
$Description = "Lightweight RGB control for Windows, written in Rust. Runs on ~3 MB of RAM in the background."
$Version     = "0.1.0"

function Refresh-Path {
    $env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")
}

function Ensure-Tool($cmd, $wingetId) {
    if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) {
        Write-Host "==> $cmd fehlt, installiere $wingetId ..." -ForegroundColor Cyan
        winget install -e --id $wingetId --accept-source-agreements --accept-package-agreements
        Refresh-Path
        if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) {
            throw "$cmd wurde installiert, ist aber noch nicht verfügbar. Bitte PowerShell neu öffnen und das Skript nochmal starten."
        }
    }
}

Ensure-Tool git "Git.Git"
Ensure-Tool gh "GitHub.cli"

# Bei GitHub anmelden (öffnet den Browser, nur beim ersten Mal)
gh auth status *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Host "==> Bei GitHub anmelden ..." -ForegroundColor Cyan
    gh auth login --web --git-protocol https --hostname github.com
    if ($LASTEXITCODE -ne 0) { throw "GitHub-Anmeldung fehlgeschlagen" }
}
$login = gh api user --jq .login
Write-Host "==> Angemeldet als $login" -ForegroundColor Green

# Bilder fuers README aus dem alten Entwurf-Ordner uebernehmen
if (-not (Test-Path "docs") -and (Test-Path "lumen-github\lumen-github\docs")) {
    Copy-Item "lumen-github\lumen-github\docs" "docs" -Recurse
}

# Git-Repo vorbereiten
if (-not (Test-Path ".git")) { git init -b main | Out-Null }
git config user.name "mikey.wav"
git config user.email "$login@users.noreply.github.com"
git add -A
git diff --cached --quiet
if ($LASTEXITCODE -ne 0) {
    git commit -m "lumen $Version" | Out-Null
    Write-Host "==> Commit erstellt" -ForegroundColor Green
}

# Repo anlegen bzw. pushen
gh repo view "$login/$RepoName" *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Host "==> Lege öffentliches Repo $login/$RepoName an und lade den Code hoch ..." -ForegroundColor Cyan
    gh repo create $RepoName --public --description $Description --source . --remote origin --push
    if ($LASTEXITCODE -ne 0) { throw "Repo konnte nicht erstellt werden" }
} else {
    if (-not (git remote | Select-String -Quiet "^origin$")) {
        git remote add origin "https://github.com/$login/$RepoName.git"
    }
    git push -u origin main
    if ($LASTEXITCODE -ne 0) { throw "Push fehlgeschlagen" }
}
gh repo edit "$login/$RepoName" --description $Description | Out-Null
gh repo edit "$login/$RepoName" --add-topic rust --add-topic rgb --add-topic openrgb --add-topic egui --add-topic windows --add-topic rgb-lighting --add-topic signalrgb-alternative | Out-Null

# Release mit Installer
$setup = Get-ChildItem "installer\Output", "." -Filter "lumen-setup-*.exe" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) {
    Write-Host "Kein Installer gefunden - baue ihn zuerst mit build-installer.bat" -ForegroundColor Yellow
} else {
    gh release view "v$Version" --repo "$login/$RepoName" *> $null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "==> Erstelle Release v$Version ..." -ForegroundColor Cyan
        gh release create "v$Version" $setup.FullName --repo "$login/$RepoName" --title "lumen $Version" --notes-file "RELEASE-NOTES.md"
    } else {
        Write-Host "==> Release v$Version existiert, aktualisiere Text und Installer ..." -ForegroundColor Cyan
        gh release edit "v$Version" --repo "$login/$RepoName" --title "lumen $Version" --notes-file "RELEASE-NOTES.md" | Out-Null
        gh release upload "v$Version" $setup.FullName --repo "$login/$RepoName" --clobber
    }
}

Write-Host ""
Write-Host "Fertig: https://github.com/$login/$RepoName" -ForegroundColor Green
