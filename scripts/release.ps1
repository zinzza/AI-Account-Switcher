#requires -Version 7.0
<#
.SYNOPSIS
  이 PC 에서 빌드해 GitHub Releases 에 올리고, 올라간 파일을 다시 받아 확인한다.
.DESCRIPTION
  버전은 Cargo.toml 에서 읽는다. 커밋과 푸시를 마친 main 에서만 배포한다.
.PARAMETER DryRun
  빌드까지만 하고 GitHub 에는 아무것도 올리지 않는다.
.PARAMETER NotesFile
  릴리즈 설명으로 쓸 Markdown 파일. 없으면 GitHub 가 커밋 목록으로 만든다.
.EXAMPLE
  pwsh scripts/release.ps1 -DryRun
.EXAMPLE
  pwsh scripts/release.ps1 -NotesFile docs/releases/v0.1.0.md
#>
param([switch]$DryRun, [string]$NotesFile)

$ErrorActionPreference = 'Stop'
if ($NotesFile) { $NotesFile = (Resolve-Path $NotesFile).Path }

function Invoke-Checked([string]$Name, [scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE) { throw "$Name 실패 (종료 코드 $LASTEXITCODE)" }
}

Push-Location (Split-Path $PSScriptRoot)
try {
    # 포크에서는 gh 가 원본 저장소를 고를 수 있어, 대상을 origin 으로 못 박는다
    $origin = Invoke-Checked 'origin 확인' { git remote get-url origin }
    if ($origin -notmatch 'github\.com[:/](.+?)(\.git)?/?$') { throw "origin 이 GitHub 주소가 아닙니다: $origin" }
    $repo = $Matches[1]
    $metadata = Invoke-Checked '버전 확인' { cargo metadata --no-deps --format-version 1 --locked }
    $tag = 'v' + ($metadata | ConvertFrom-Json).packages[0].version
    $head = Invoke-Checked '커밋 확인' { git rev-parse HEAD }
    Write-Host "== $repo $tag ($($head.Substring(0, 7)))"

    if (-not $DryRun) {
        if ((Invoke-Checked '브랜치 확인' { git branch --show-current }) -ne 'main') { throw 'main 브랜치에서 배포해 주세요.' }
        if (Invoke-Checked '변경 확인' { git status --porcelain }) { throw '커밋하지 않은 변경이 있습니다.' }
        Invoke-Checked 'fetch' { git fetch --quiet origin main }
        if ($head -ne (Invoke-Checked 'origin/main 확인' { git rev-parse origin/main })) {
            throw 'main 이 origin/main 과 다릅니다. 먼저 푸시하거나 받아 주세요.'
        }
        $permission = Invoke-Checked '권한 확인' { gh repo view $repo --json viewerPermission --jq .viewerPermission }
        if ($permission -notin 'WRITE', 'MAINTAIN', 'ADMIN') { throw "$repo 에 쓰기 권한이 없습니다. gh auth status 를 확인해 주세요." }
        if (Invoke-Checked '태그 확인' { git ls-remote --tags origin "refs/tags/$tag" }) {
            throw "$tag 태그가 이미 있습니다. Cargo.toml 의 버전을 올려 주세요."
        }
    }

    & "$PSScriptRoot/package.ps1" -Tag $tag
    if ($DryRun) { return Write-Host '== 연습 실행이라 올리지 않았습니다.' }

    $options = @('--repo', $repo, '--target', $head, '--title', $tag)
    $options += $NotesFile ? @('--notes-file', $NotesFile) : @('--generate-notes')
    if ($tag.Contains('-')) { $options += '--prerelease' }
    Invoke-Checked '릴리즈 만들기' {
        gh release create $tag publish/AIAccountSwitcher.exe publish/SHA256SUMS.txt @options
    }

    # 로그인 없이 사용자가 받는 주소 그대로 받아 견준다
    $download = New-TemporaryFile
    try {
        $url = "https://github.com/$repo/releases/download/$tag/AIAccountSwitcher.exe"
        Invoke-WebRequest $url -OutFile $download -MaximumRetryCount 5 -RetryIntervalSec 3
        $expected = (Get-FileHash publish/AIAccountSwitcher.exe -Algorithm SHA256).Hash
        if ((Get-FileHash $download -Algorithm SHA256).Hash -ne $expected) { throw "받은 파일이 올린 파일과 다릅니다: $url" }
    }
    finally { Remove-Item $download }
    Write-Host "== 배포 완료 https://github.com/$repo/releases/tag/$tag"
}
finally { Pop-Location }
