param([switch]$SansTest, [string]$Dossier = "E:\04_Apps\Workbench")

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$nom = "Workbench"
$dist = $Dossier

$mingw = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter "BrechtSanders.WinLibs*" -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName "mingw64\bin" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $mingw) { throw "MinGW (WinLibs) introuvable : winget install BrechtSanders.WinLibs.POSIX.UCRT" }
$env:PATH = "$env:USERPROFILE\.cargo\bin;$mingw;$env:PATH"
$env:CARGO_TARGET_DIR = "$env:USERPROFILE\workbench-target"

Write-Host "== compilation ==" -ForegroundColor Cyan
$ErrorActionPreference = "Continue"
cargo build --release
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "cargo build a échoué (code $code)" }

Write-Host "== assemblage ==" -ForegroundColor Cyan
New-Item -ItemType Directory $dist -Force | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\release\$nom.exe" "$dist\$nom.exe" -Force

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

$ort = python -c "import onnxruntime, os; print(os.path.dirname(onnxruntime.__file__))" 2>$null
if ($LASTEXITCODE -eq 0 -and $ort) {
    Copy-Item "$ort\capi\onnxruntime.dll" $dist -Force
    Copy-Item "$ort\LICENSE" "$dist\onnxruntime-LICENSE.txt" -Force
    Write-Host "onnxruntime.dll copiée depuis $ort"
} elseif (-not (Test-Path "$dist\onnxruntime.dll")) {
    throw "onnxruntime.dll introuvable : pip install onnxruntime, ou posez la DLL dans $dist"
}

$cache = "$env:CARGO_TARGET_DIR\moteurs"
$pdf = "$dist\pdf"
$moteurs = @(
    @{ nom = "pdfium-8206.tgz"; url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8206/pdfium-win-x64.tgz"; empreinte = "6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489" },
    @{ nom = "qpdf-12.4.3.zip"; url = "https://github.com/qpdf/qpdf/releases/download/v12.4.3/qpdf-12.4.3-msvc64.zip"; empreinte = "ca71e0cf021ba87613d791ac4c5ce735c10b6e21aee3ed1dae40a87f48cb7e30" }
)
New-Item -ItemType Directory $cache, "$pdf\licences" -Force | Out-Null
foreach ($m in $moteurs) {
    $archive = "$cache\$($m.nom)"
    if (-not (Test-Path $archive)) {
        Write-Host "téléchargement de $($m.nom)"
        curl.exe -fL --retry 2 -o "$archive.partiel" $m.url
        if ($LASTEXITCODE -ne 0) { throw "téléchargement impossible : $($m.url)" }
        Move-Item "$archive.partiel" $archive -Force
    }
    if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $m.empreinte) { Remove-Item $archive; throw "$($m.nom) : empreinte inattendue, fichier supprimé" }
    $contenu = "$cache\$($m.nom).contenu"
    New-Item -ItemType Directory $contenu -Force | Out-Null
    & "$env:SystemRoot\System32\tar.exe" -xf $archive -C $contenu
    if ($LASTEXITCODE -ne 0) { throw "archive illisible : $archive" }
}
$pdfium = "$cache\pdfium-8206.tgz.contenu"
$qpdf = "$cache\qpdf-12.4.3.zip.contenu\qpdf-12.4.3-msvc64\bin"
Copy-Item "$pdfium\bin\pdfium.dll", "$qpdf\qpdf.exe", "$qpdf\*.dll" $pdf -Force
Copy-Item "$pdfium\LICENSE" "$pdf\licences\pdfium.txt" -Force
Copy-Item "$pdfium\licenses\*" "$pdf\licences" -Recurse -Force
Copy-Item "assets\qpdf-LICENCE.txt" "$pdf\licences\qpdf.txt" -Force
Write-Host "PDFium 8206 et qpdf 12.4.3 embarqués"

Copy-Item "assets\fonts\LICENCES.txt" "$dist\polices-LICENCES.txt" -Force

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
