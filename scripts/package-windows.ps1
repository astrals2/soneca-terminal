[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?$')]
    [string]$Version,

    [Parameter(Mandatory)]
    [string]$Executable,

    [string]$OutputDirectory = (Join-Path $PSScriptRoot '../dist'),

    [switch]$IncludeInstaller
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$binary = (Get-Item -LiteralPath $Executable).FullName
if ([IO.Path]::GetExtension($binary) -ne '.exe') {
    throw 'Select a Windows executable.'
}

$documents = foreach ($name in @('LICENSE', 'THIRD_PARTY_NOTICES.txt', 'README.md', 'README.pt-BR.md')) {
    (Get-Item -LiteralPath (Join-Path $root $name)).FullName
}

$packageName = "soneca-$Version-windows-x64"
$archiveName = "$packageName.zip"
$digestName = "$packageName-SHA256SUMS.txt"

$setupName = "$packageName-setup.exe"
$assetNames = @($archiveName, $digestName)
if ($IncludeInstaller) {
    $assetNames += $setupName
}

$output = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
foreach ($name in $assetNames) {
    if (Test-Path -LiteralPath (Join-Path $output $name)) {
        throw "Release asset already exists: $name"
    }
}

$stageName = "soneca-package-" + [guid]::NewGuid()
$temp = (Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName
$stage = (New-Item -ItemType Directory -Path (Join-Path $temp $stageName)).FullName
try {
    $contents = (New-Item -ItemType Directory -Path (Join-Path $stage $packageName)).FullName
    Copy-Item -LiteralPath $binary -Destination (Join-Path $contents 'Soneca.exe')
    Copy-Item -LiteralPath $documents -Destination $contents

    $archive = Join-Path $stage $archiveName
    $digest = Join-Path $stage $digestName
    Compress-Archive -LiteralPath $contents -DestinationPath $archive
    $artifacts = @($archive)
    if ($IncludeInstaller) {
        $compiler = (Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue).Source
        if (-not $compiler) {
            $compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'
        }
        if (-not (Test-Path -LiteralPath $compiler -PathType Leaf)) {
            throw 'Inno Setup 6 command-line compiler was not found.'
        }

        $setup = Join-Path $stage $setupName
        $script = Join-Path $PSScriptRoot 'soneca.iss'
        & $compiler "/DVersion=$Version" "/DPayload=$contents" "/O$stage" "/F$([IO.Path]::GetFileNameWithoutExtension($setupName))" $script
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $setup -PathType Leaf)) {
            throw 'Could not compile the Soneca installer.'
        }
        $artifacts += $setup
    }

    $sums = foreach ($asset in $artifacts) {
        $hash = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $([IO.Path]::GetFileName($asset))"
    }
    Set-Content -LiteralPath $digest -Value $sums -Encoding ASCII

    foreach ($asset in ($artifacts + $digest)) {
        $destination = Join-Path $output ([IO.Path]::GetFileName($asset))
        [IO.File]::Copy($asset, $destination, $false)
        Get-Item -LiteralPath $destination
    }
}
finally {
    $resolvedStage = (Get-Item -LiteralPath $stage).FullName
    if ($resolvedStage -eq (Join-Path $temp $stageName)) {
        Remove-Item -LiteralPath $resolvedStage -Recurse
    }
}
