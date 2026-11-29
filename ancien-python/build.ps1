param([switch]$SansTest)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$nom = "Workbench"
$dist = Join-Path (Split-Path $PSScriptRoot -Parent) "dist"

Write-Host "== nettoyage ==" -ForegroundColor Cyan
foreach ($d in @("build", "__pycache__", "$dist\$nom")) {
    if (Test-Path $d) { Remove-Item $d -Recurse -Force }
}

Write-Host "== PyInstaller ==" -ForegroundColor Cyan
$ErrorActionPreference = "Continue"

$inutiles = @(
    "onnxruntime.transformers", "onnxruntime.tools", "onnxruntime.quantization",
    "numba", "llvmlite", "scipy", "cryptography", "jinja2", "psutil",
    "win32com", "Pythonwin", "pandas", "matplotlib", "IPython", "pytest"
)
$exclus = $inutiles | ForEach-Object { "--exclude-module", $_ }

python -c "import Workbench; Workbench.image_logo(256).save('logo.ico', sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])"
if ($LASTEXITCODE -ne 0) { $ErrorActionPreference = "Stop"; throw "icone non generee" }
python -m PyInstaller --noconfirm --windowed --clean `
    --name $nom `
    --icon logo.ico `
    --distpath $dist `
    --collect-all tkinterdnd2 `
    --collect-binaries onnxruntime `
    --collect-data onnxruntime `
    @exclus `
    Workbench.py
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "PyInstaller a échoué (code $code)" }

$tz = "$dist\$nom\_internal\_tcl_data\tzdata"
if (Test-Path $tz) { Remove-Item $tz -Recurse -Force }

$lien = (Get-Command ffmpeg -ErrorAction SilentlyContinue).Source
if (-not $lien) { throw "ffmpeg introuvable sur cette machine : impossible de l'embarquer" }
$cible = (Get-Item $lien).Target
$bin = Split-Path $(if ($cible) { @($cible)[0] } else { $lien })
$ff = "$dist\$nom\ffmpeg"
New-Item -ItemType Directory $ff -Force | Out-Null
Copy-Item "$bin\ffmpeg.exe", "$bin\ffprobe.exe" $ff
$licence = Join-Path (Split-Path $bin) "LICENSE"
if (Test-Path $licence) { Copy-Item $licence "$ff\LICENSE.txt" }
Write-Host "ffmpeg embarqué depuis $bin" -ForegroundColor Cyan

Copy-Item "$PSScriptRoot\fonts" "$dist\$nom\fonts" -Recurse -Force
Write-Host "polices copiées dans $dist\$nom\fonts" -ForegroundColor Cyan

Remove-Item "build" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item "$nom.spec" -Force -ErrorAction SilentlyContinue
Remove-Item "logo.ico" -Force -ErrorAction SilentlyContinue
Remove-Item "__pycache__" -Recurse -Force -ErrorAction SilentlyContinue

$exe = "$dist\$nom\$nom.exe"
$taille = [math]::Round((Get-ChildItem "$dist\$nom" -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)
Write-Host "== construit : $exe ($taille Mo) ==" -ForegroundColor Green

if ($SansTest) { return }

Write-Host "== vérification (--smoke) ==" -ForegroundColor Cyan
$journal = "$env:TEMP\workbench_smoke.txt"
Remove-Item $journal -ErrorAction SilentlyContinue
$p = Start-Process $exe -ArgumentList "--smoke" -PassThru
if (-not $p.WaitForExit(180000)) { $p | Stop-Process -Force; throw "le .exe ne répond pas" }
if (-not (Test-Path $journal)) { throw "aucun journal : le .exe n'a pas démarré" }
Get-Content $journal
if ((Get-Content $journal -Raw) -notmatch "SMOKE OK") { throw "vérification échouée" }
Write-Host "== OK ==" -ForegroundColor Green
