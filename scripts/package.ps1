param(
    [string]$Iscc = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$iss = Join-Path $repoRoot "installer\NewEnv.iss"
foreach ($notice in "LICENSE", "THIRD-PARTY-NOTICES.txt", "licenses/INDEX.txt") {
    if (-not (Test-Path -LiteralPath (Join-Path $repoRoot $notice))) { throw "Missing release notice: $notice" }
}

if (-not $SkipBuild) {
    Push-Location $repoRoot
    try {
        cargo build --release --workspace -j 1
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }
    }
    finally {
        Pop-Location
    }
}

$appManifest = Join-Path $repoRoot "crates\devhub-app\Cargo.toml"
$versionMatch = Select-String -Path $appManifest -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionMatch) {
    throw "Could not read version from $appManifest"
}
$version = $versionMatch.Matches[0].Groups[1].Value

foreach ($name in "newenv-app.exe", "newenv.exe") {
    $path = Join-Path $repoRoot "target\release\$name"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Missing build output: $path"
    }
}

if (-not $Iscc) {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        "C:\Program Files\Inno Setup 6\ISCC.exe"
    )
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { $candidates = @($cmd.Source) + $candidates }
    $Iscc = $candidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
}
if (-not $Iscc -or -not (Test-Path -LiteralPath $Iscc -PathType Leaf)) {
    throw "ISCC.exe not found. Install Inno Setup 6 or pass -Iscc <path>."
}

$dist = Join-Path $repoRoot "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null

& $Iscc "/DRepoRoot=$repoRoot" "/DAppVersion=$version" $iss
if ($LASTEXITCODE -ne 0) {
    throw "ISCC failed with exit code $LASTEXITCODE"
}

$output = Join-Path $dist "NewEnv_x64_setup.exe"
if (-not (Test-Path -LiteralPath $output -PathType Leaf)) {
    throw "Installer was not produced: $output"
}

Write-Host "Built $output (NewEnv $version)"
