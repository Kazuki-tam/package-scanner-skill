# Installs pkscan on Windows:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://github.com/Kazuki-tam/package-scanner-cli/releases/latest/download/pkscan-installer.ps1 | iex"
#
# PKSCAN_INSTALL_DIR names another folder than %LOCALAPPDATA%\Programs\pkscan. The release fills in the
# version and the checksum, so this file installs that version alone, and refuses any other content.

# In a block of its own, so that the settings do not stay in the session that runs it.
& {
  $ErrorActionPreference = "Stop"
  # The progress bar slows a download down in Windows PowerShell.
  $ProgressPreference = "SilentlyContinue"
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $version = "@VERSION@"
  # Windows on ARM runs the program for x64 as well.
  $expected = "@SHA256_WINDOWS_X64@"
  $baseUrl = $env:PKSCAN_DOWNLOAD_URL
  if (-not $baseUrl) {
    $baseUrl = "https://github.com/Kazuki-tam/package-scanner-cli/releases/download/v$version"
  }
  if (-not [Environment]::Is64BitOperatingSystem) {
    throw "There is no build of pkscan for 32-bit Windows"
  }
  $directory = $env:PKSCAN_INSTALL_DIR
  if (-not $directory) { $directory = Join-Path $env:LOCALAPPDATA "Programs\pkscan" }
  # It goes into PATH, where a relative one would depend on the directory.
  $directory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($directory)

  $temporary = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
  New-Item -ItemType Directory -Path $temporary | Out-Null
  try {
    Write-Host "Downloading pkscan $version for windows-x64"
    $archive = Join-Path $temporary "pkscan.zip"
    # With a limit on the time, so that a connection that hangs does not hold up a build.
    Invoke-WebRequest -UseBasicParsing -TimeoutSec 300 -Uri "$baseUrl/pkscan-windows-x64.zip" -OutFile $archive
    if ((Get-FileHash -Algorithm SHA256 $archive).Hash -ne $expected) {
      throw "The download does not match its checksum, so nothing was installed"
    }
    Expand-Archive -Path $archive -DestinationPath $temporary
    # Tried first, so that one that does not start replaces none that does.
    $installed = & (Join-Path $temporary "pkscan.exe") --version
    if ($LASTEXITCODE -ne 0) { throw "pkscan does not start on this computer" }
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
    Copy-Item -Force (Join-Path $temporary "pkscan.exe") $directory
  } finally {
    Remove-Item -Recurse -Force $temporary
  }
  Write-Host "Installed $installed to $(Join-Path $directory "pkscan.exe")"

  # The PATH of the person, not of the whole computer, which needs no administrator. Read without
  # filling in its variables, such as %USERPROFILE%, so that they stay.
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
  try {
    $path = [string]$key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
    if (($path -split ";") -notcontains $directory) {
      $entries = @($path -split ";" | Where-Object { $_ }) + $directory
      $key.SetValue("Path", ($entries -join ";"), "ExpandString")
      # Tells open programs about the change, which writing to the registry does not.
      [Environment]::SetEnvironmentVariable("PKSCAN_PATH_CHANGED", "1", "User")
      [Environment]::SetEnvironmentVariable("PKSCAN_PATH_CHANGED", $null, "User")
      Write-Host "Added $directory to your PATH. Open a new terminal to run it as pkscan."
    }
  } finally {
    $key.Dispose()
  }
  if (($env:Path -split ";") -notcontains $directory) { $env:Path += ";$directory" }
}
