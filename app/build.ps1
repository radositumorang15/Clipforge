# ============================================================================
# ClipForge - app/build.ps1 Wrapper
# Memungkinkan eksekusi .\build.ps1 langsung dari dalam direktori /app
# ============================================================================

param(
    [switch]$SkipBuild,
    [switch]$Stop,
    [switch]$Status,
    [switch]$Clean,
    [string]$Only = ""
)

$rootDir = (Get-Item "$PSScriptRoot\..").FullName
Write-Host "Mengarahkan ke root ClipForge di: $rootDir" -ForegroundColor DarkGray
Set-Location $rootDir

$params = @{}
if ($SkipBuild) { $params["SkipBuild"] = $true }
if ($Stop)      { $params["Stop"] = $true }
if ($Status)    { $params["Status"] = $true }
if ($Clean)     { $params["Clean"] = $true }
if ($Only)      { $params["Only"] = $Only }

& "$rootDir\build.ps1" @params
