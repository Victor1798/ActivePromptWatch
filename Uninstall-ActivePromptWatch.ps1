$ErrorActionPreference = 'Stop'

$profilePath = $PROFILE.CurrentUserAllHosts
$startMarker = '# >>> ActivePromptWatch >>>'
$endMarker = '# <<< ActivePromptWatch <<<'

if (Test-Path -LiteralPath $profilePath) {
    $profileText = Get-Content -LiteralPath $profilePath -Raw
    $pattern = '(?ms)^' + [regex]::Escape($startMarker) + '\r?\n.*?^' + [regex]::Escape($endMarker) + '\r?\n?'
    $updatedText = [regex]::Replace($profileText, $pattern, '')
    if ($updatedText -ne $profileText) {
        $backupPath = "$profilePath.activepromptwatch-backup-$(Get-Date -Format 'yyyyMMdd-HHmmss')"
        Copy-Item -LiteralPath $profilePath -Destination $backupPath
        Set-Content -LiteralPath $profilePath -Value $updatedText -Encoding UTF8
        Write-Output "Se quitó la integración del perfil. Copia de seguridad: $backupPath"
    }
}

$profileDirectory = Split-Path -Parent $profilePath
$moduleBase = Join-Path $profileDirectory 'Modules'
$moduleDirectory = Join-Path $moduleBase 'ActivePromptWatch'
if (Test-Path -LiteralPath $moduleDirectory) {
    foreach ($fileName in @('ActivePromptWatch.psm1', 'activepromptwatch.exe')) {
        $ownedFile = Join-Path $moduleDirectory $fileName
        if (Test-Path -LiteralPath $ownedFile -PathType Leaf) {
            Remove-Item -LiteralPath $ownedFile -Force
        }
    }

    if (-not (Get-ChildItem -LiteralPath $moduleDirectory -Force | Select-Object -First 1)) {
        Remove-Item -LiteralPath $moduleDirectory -Force
    }
}

Write-Output 'ActivePromptWatch se desinstaló de este perfil de PowerShell.'
