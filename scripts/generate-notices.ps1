# Requires cargo-about 0.9.3 with its cli feature.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tempFile = [IO.Path]::GetTempFileName()
Push-Location -LiteralPath $root
try {
    $metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc |
        Out-String | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Failed to resolve the Windows dependency graph.' }

    $template = Join-Path $PSScriptRoot 'third-party-notices.hbs'
    cargo about generate --workspace --locked --fail --output-file $tempFile $template
    if ($LASTEXITCODE) { throw 'Third-party license generation failed.' }

    $fonts = @($metadata.packages | Where-Object { $_.name -eq 'epaint_default_fonts' })
    if ($fonts.Count -ne 1) { throw 'Expected exactly one egui default-font package.' }
    $fontDirectory = Join-Path (Split-Path -Parent $fonts.manifest_path) 'fonts'
    $notices = @([IO.File]::ReadAllText($tempFile))
    foreach ($name in @('egui-icons.txt', 'emoji-icon-font-mit-license.txt', 'Hack-Regular.txt', 'OFL.txt', 'UFL.txt')) {
        $notices += ("epaint_default_fonts " + $fonts.version + " / " + $name)
        $notices += [IO.File]::ReadAllText((Join-Path $fontDirectory $name))
    }

    $text = [regex]::Replace(($notices -join "`n`n"), '[ \t]+(?=\r?$)', '', 'Multiline')
    [IO.File]::WriteAllText((Join-Path $root 'THIRD_PARTY_NOTICES.txt'), $text, [Text.UTF8Encoding]::new($false))
}
finally {
    Pop-Location
    [IO.File]::Delete($tempFile)
}
