# 배포 절차

배포는 사용자가 요청할 때만 한다. 결과물은 [GitHub Releases](https://github.com/zinzza/AI-Account-Switcher/releases)에 올리는 `AIAccountSwitcher.exe`와 `SHA256SUMS.txt`다.

## 준비

- PowerShell 7, Rust(stable, MSVC), Visual Studio Build Tools의 C++ 도구, [GitHub CLI](https://cli.github.com)
- `gh auth login`으로 이 저장소에 쓰기 권한이 있는 계정에 로그인한다.

## 순서

1. `Cargo.toml`의 `version`을 올리고 `cargo check`로 `Cargo.lock`에 반영한다. 첫 버전은 `0.1.0`이다.
   - 고치기만 했으면 `0.1.1`, 기능이 늘었으면 `0.2.0`처럼 올린다.
   - `0.2.0-beta.1`처럼 `-`가 있으면 시험판으로 올라가고, README의 다운로드 링크는 바뀌지 않는다.
2. `docs/releases/v<버전>.md`에 릴리즈 설명을 쓴다. 생략하면 GitHub가 자동으로 만든다.
3. 연습 실행으로 검사, 테스트, 빌드를 확인한다. GitHub에는 아무것도 올리지 않는다.

   ```powershell
   pwsh scripts/release.ps1 -DryRun
   ```

4. 커밋하고 `main`을 푸시한다.
5. 배포한다.

   ```powershell
   pwsh scripts/release.ps1 -NotesFile docs/releases/v0.1.0.md
   ```

스크립트는 커밋하지 않은 변경이 있거나, `main`이 `origin/main`과 다르거나, 같은 태그가 이미 있으면 멈춘다.
올린 뒤에는 exe를 공개 주소에서 다시 받아 SHA-256을 견준다.

## GitHub Actions로 배포

`Cargo.toml`의 버전과 같은 태그(`v0.1.0`)를 직접 푸시하면 `.github/workflows/release.yml`이 같은 빌드 스크립트로 릴리즈를 만든다.
포크한 저장소는 Actions가 꺼져 있을 수 있다. 소유자가 저장소의 Actions 탭에서 켜야 한다.
`release.ps1`로 배포했으면 릴리즈가 이미 있으므로 이 작업은 아무것도 하지 않는다.

## 문제가 생기면

이미 공개한 버전의 파일은 바꾸지 않는다. 고친 뒤 버전을 올려 새로 배포한다.
