# Construit dist\Workbench\ (Workbench.exe + ffmpeg + onnxruntime.dll) puis le vérifie.
#   .\build.ps1            construit et teste
#   .\build.ps1 -SansTest  construit seulement
#
# Le dossier embarque ffmpeg + ffprobe (build « full » de gyan.dev, celui installé sur cette
# machine, ~425 Mo) dans dist\Workbench\ffmpeg\ : rien à installer sur la machine cible.
# Le modèle u2net (176 Mo) n'est pas embarqué : il se télécharge au premier détourage.
param([switch]$SansTest)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$nom = "Workbench"
$dist = Join-Path $PSScriptRoot "dist\$nom"

# Rust : cargo et MinGW (WinLibs, installé par winget) dans le PATH. Le dossier de compilation
# est sur C: parce que E: est en exFAT, qui n'a pas les liens physiques dont cargo se sert.
$mingw = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter "BrechtSanders.WinLibs*" -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName "mingw64\bin" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $mingw) { throw "MinGW (WinLibs) introuvable : winget install BrechtSanders.WinLibs.POSIX.UCRT" }
$env:PATH = "$env:USERPROFILE\.cargo\bin;$mingw;$env:PATH"
$env:CARGO_TARGET_DIR = "$env:USERPROFILE\workbench-target"

Write-Host "== compilation ==" -ForegroundColor Cyan
# cargo écrit sa progression sur stderr ; en PowerShell 5.1 cela suffit à déclencher une
# NativeCommandError, d'où le passage en "Continue" le temps de l'appel.
$ErrorActionPreference = "Continue"
cargo build --release
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "cargo build a échoué (code $code)" }

Write-Host "== assemblage ==" -ForegroundColor Cyan
New-Item -ItemType Directory $dist -Force | Out-Null
# échoue ici, avec un message clair, si un Workbench est resté ouvert (son .exe est verrouillé)
Copy-Item "$env:CARGO_TARGET_DIR\release\$nom.exe" "$dist\$nom.exe" -Force

# ffmpeg embarqué : on copie celui de cette machine (le lien winget pointe sur le vrai dossier).
# ffplay n'est pas utilisé. La licence GPL voyage avec les binaires, c'est une condition de
# leur redistribution. Déjà en place et de la même taille : on ne recopie pas 425 Mo.
$lien = (Get-Command ffmpeg -ErrorAction SilentlyContinue).Source
if (-not $lien) { throw "ffmpeg introuvable sur cette machine : impossible de l'embarquer" }
$cible = (Get-Item $lien).Target
$bin = Split-Path $(if ($cible) { @($cible)[0] } else { $lien })
$ff = "$dist\ffmpeg"
New-Item -ItemType Directory $ff -Force | Out-Null
foreach ($f in "ffmpeg.exe", "ffprobe.exe") {
    $deja = Get-Item "$ff\$f" -ErrorAction SilentlyContinue
    if (-not $deja -or $deja.Length -ne (Get-Item "$bin\$f").Length) { Copy-Item "$bin\$f" $ff -Force }
}
$licence = Join-Path (Split-Path $bin) "LICENSE"
if (Test-Path $licence) { Copy-Item $licence "$ff\LICENSE.txt" -Force }
Write-Host "ffmpeg embarqué depuis $bin"

# ONNX Runtime (détourage) : la DLL du paquet Python onnxruntime de cette machine, avec sa
# licence MIT. Workbench la charge depuis son propre dossier, jamais celle de Windows\System32
# (trop ancienne). Sans Python ici, on garde celle qui est déjà dans dist.
$ort = python -c "import onnxruntime, os; print(os.path.dirname(onnxruntime.__file__))" 2>$null
if ($LASTEXITCODE -eq 0 -and $ort) {
    Copy-Item "$ort\capi\onnxruntime.dll" $dist -Force
    Copy-Item "$ort\LICENSE" "$dist\onnxruntime-LICENSE.txt" -Force
    Write-Host "onnxruntime.dll copiée depuis $ort"
} elseif (-not (Test-Path "$dist\onnxruntime.dll")) {
    throw "onnxruntime.dll introuvable : pip install onnxruntime, ou posez la DLL dans $dist"
}

# Les polices (Syne, Geist, JetBrains Mono) sont dans le .exe ; leur licence OFL doit voyager avec.
Copy-Item "assets\fonts\LICENCES.txt" "$dist\polices-LICENCES.txt" -Force

# restes de l'ancienne version Python (PyInstaller) : plus rien ne s'en sert
foreach ($vieux in "_internal", "fonts") {
    if (Test-Path "$dist\$vieux") { Remove-Item "$dist\$vieux" -Recurse -Force }
}

$taille = [math]::Round((Get-ChildItem $dist -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)
$exe = "$dist\$nom.exe"
Write-Host "== construit : $exe ($([math]::Round((Get-Item $exe).Length / 1MB, 1)) Mo, dossier $taille Mo) ==" -ForegroundColor Green

if ($SansTest) { return }

Write-Host "== vérification (--smoke) ==" -ForegroundColor Cyan
$journal = "$env:TEMP\workbench_smoke.txt"
Remove-Item $journal -ErrorAction SilentlyContinue
$p = Start-Process $exe -ArgumentList "--smoke" -PassThru
if (-not $p.WaitForExit(180000)) { $p | Stop-Process -Force; throw "le .exe ne répond pas" }
if (-not (Test-Path $journal)) { throw "aucun journal : le .exe n'a pas démarré" }
Get-Content $journal -Encoding UTF8
if ((Get-Content $journal -Raw -Encoding UTF8) -notmatch "SMOKE OK") { throw "vérification échouée" }
Write-Host "== OK ==" -ForegroundColor Green
