[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?$')]
    [string]$Version,

    [Parameter(Mandatory)]
    [string]$Executable,

    [string]$OutputDirectory = (Join-Path $PSScriptRoot '../dist')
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
$programName = "$packageName.exe"

$output = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
foreach ($name in @($archiveName, $digestName, $programName)) {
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

    $program = Join-Path $stage $programName
    $archive = Join-Path $stage $archiveName
    $digest = Join-Path $stage $digestName
    Copy-Item -LiteralPath $binary -Destination $program
    Compress-Archive -LiteralPath $contents -DestinationPath $archive
    $sums = foreach ($file in @($program, $archive)) {
        $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $([IO.Path]::GetFileName($file))"
    }
    Set-Content -LiteralPath $digest -Value $sums -Encoding ASCII

    foreach ($asset in @($program, $archive, $digest)) {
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
