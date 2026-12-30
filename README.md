<div align="center">

<img src="assets/icon.png" width="96" alt="AI Account Switcher icon">

<h1>AI Account Switcher</h1>

<a href="assets/intro.en.mp4">
  <img src="assets/intro.en.webp" width="880" alt="AI Account Switcher demo: check each Codex account's usage and reset time from the Windows tray, then switch from a personal account to a work account. Windows 트레이에서 Codex 계정별 사용량과 초기화 시각을 확인하고 개인 계정에서 회사 계정으로 전환한다.">
</a>

[Watch the 16-second intro (MP4, sound)](assets/intro.en.mp4) · [한국어 소개 영상 보기 (MP4, 소리 포함)](assets/intro.mp4)

[![Latest release](https://img.shields.io/github/v/release/zinzza/AI-Account-Switcher)](https://github.com/zinzza/AI-Account-Switcher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/zinzza/AI-Account-Switcher/total)](https://github.com/zinzza/AI-Account-Switcher/releases)
[![Test](https://github.com/zinzza/AI-Account-Switcher/actions/workflows/test.yml/badge.svg)](https://github.com/zinzza/AI-Account-Switcher/actions/workflows/test.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Windows 10 | 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-lightgrey)

**See your Codex and Claude usage in the tray. When you hit a limit, switch to the next account with one click and no new login.**<br>
**Codex 와 Claude 의 사용량을 트레이에서 본다. 한도에 닿으면 다음 계정으로 넘어간다. 클릭 한 번이고, 다시 로그인하지 않는다.**

[![Download for Windows · Windows용 다운로드](https://img.shields.io/badge/Download_for_Windows_%C2%B7_%EB%8B%A4%EC%9A%B4%EB%A1%9C%EB%93%9C-.exe-2ea44f?style=for-the-badge)](https://github.com/zinzza/AI-Account-Switcher/releases/latest/download/AIAccountSwitcher.exe)

**[English](#english)** · **[한국어](#한국어)**

Unofficial. Not affiliated with OpenAI or Anthropic. · 비공식 프로그램이며 OpenAI · Anthropic 과 관계가 없다.

A Rust port of [logsim5295/AI-Account-Switcher](https://github.com/logsim5295/AI-Account-Switcher), forked from it. · [logsim5295/AI-Account-Switcher](https://github.com/logsim5295/AI-Account-Switcher) 를 포크해 Rust 로 포팅한 버전이다.

</div>

---

## English

[Install](#install) · [Getting started](#getting-started) · [How it works](#how-it-works) · [Data](#data) · [Good to know](#good-to-know) · [Build](#build)

A Windows tray program for Codex (desktop app and CLI), the Claude desktop app, and Claude Code in the terminal.

- **Account switching.** Register several accounts, then pick one in the panel. The program closes the app, swaps the login, and starts the app again.
- **Usage.** Every registered account's usage is shown as a bar with its reset time next to it. The bar on the tray icon is the current account's usage.
- **Saved logins stay on this PC.** They are locked so that only your Windows user account can open them, and they are sent only to the service's own address when the program asks for usage.

The app's interface is in Korean. The intro video shows the panel in English for illustration, and this guide gives each label in Korean with its meaning in English.

### Why

With two or more accounts, every switch means repeating the same steps.

1. **Log out.** That account's login is gone, so next time you have to log in from scratch.
2. **Log in to the other account.** A browser opens, you pick the account, and you go through verification.
3. **Guess which account has room left.** You can only see the usage of the account you are logged in to.

This program saves each account's login and swaps it in when you switch. You log in once per account.

### The Rust port

The original is a C# (.NET) program. This repository rewrites the same features in Rust on the Windows API.

- **One file.** The exe is about 0.8 MB and needs neither .NET nor the VC++ redistributable.
- **Your saved accounts carry over.** The data folder and format match the original, so accounts registered there are read as they are.
- **Versions are separate.** This repository starts at 0.1 and its version numbers are unrelated to the original's.
- **No auto-update.** The new-version notice and auto-update added in the original's v1.2.0 were not ported. Get new versions from [Releases](https://github.com/zinzza/AI-Account-Switcher/releases).

### Install

1. Download [`AIAccountSwitcher.exe`](https://github.com/zinzza/AI-Account-Switcher/releases/latest/download/AIAccountSwitcher.exe).
2. Put it in any folder and run it. There is no installer and nothing else to install.
3. An icon appears in the notification area at the right end of the taskbar. Windows 11 hides new icons behind `^`, so drag it out onto the taskbar.

The program is not code-signed, so Windows may show "Windows protected your PC" the first time. Click `More info`, then `Run anyway`. You can check the file against [`SHA256SUMS.txt`](https://github.com/zinzza/AI-Account-Switcher/releases/latest/download/SHA256SUMS.txt).

| You need | Details |
|---|---|
| Windows | 10 or 11, 64-bit |
| Codex | The Store desktop app or the CLI, signed in with a ChatGPT account |
| Claude | The desktop app. Without it, the panel has no Claude section |
| Claude Code | The `claude` command in a terminal. If you have never logged in, the panel has no Claude Code section |

### Getting started

Click the icon to open the panel. Left and right click do the same thing. The panel has Codex, Claude, and Claude Code (terminal) sections, and all three work the same way. A section with no account and no login is hidden.

1. The account you are logged in to now appears as a `등록 안 된 로그인` (unregistered login) card. Click `등록` (Register) to add it to the list.
2. Click `계정 추가` (Add account) at the bottom and choose a service. For Codex and Claude the app opens at its login screen. For Claude Code a terminal opens and starts `claude auth login`. Log in with another account and it is registered automatically. You do this once per account.
3. From then on, click an account card to switch. The current account has an accent-colored border and the label `사용 중` (in use).

| Panel | What it does |
|---|---|
| Account card | Click to switch to that account. Shows usage for each window as a bar, a percentage, and a reset time. The bar turns yellow at 70% and red at 90% |
| `⋯` on a card | Rename the account or delete its saved login |
| `등록 안 된 로그인` card | Shown only while you are logged in to an account that is not registered |
| `계정 추가` (Add account) | Saves the current login and opens the login screen (a terminal for Claude Code) |
| Refresh, at the top | Fetches every account's usage again now |
| Settings, at the top | Run at Windows startup (turned on at first run), appearance (follow Windows, light, or dark), open the data folder, show the version, view on GitHub, get the latest version, and quit |

The panel closes when you click outside it or press Esc. You can also choose with the arrow keys and Enter. If there are more accounts than fit on the screen, only the cards scroll with the mouse wheel; the header and `계정 추가` at the bottom stay in place. Window corners are rounded only on Windows 11.

The icon shows the first letter of the current account's name. That is the first account found in the order Codex, Claude, Claude Code. The bar under it is that account's usage, and it turns yellow above 90%. Hover over the icon to see the current account and usage for each service. If an account has no 5-hour window, only the weekly window is shown. If a Claude account has a weekly limit that applies to a single model (for example Fable), that usage is listed too.

### How it works

#### Codex

Codex keeps its login in a single file, `.codex\auth.json`, in your user folder. This program keeps a copy of that file for each account and puts the chosen account's copy in its place.

1. If Codex is running, it asks whether it may close it, then closes it.
2. It saves the outgoing account's `auth.json` back to the store.
3. It puts the chosen account's copy where `auth.json` goes.
4. If the Codex desktop app was running, it starts it again.

Codex refreshes its login while in use, and a refresh invalidates the old value. That is why the login is saved back when you leave an account, and why, while Codex is running, the program checks every 3 seconds whether the file changed and updates the store.

Codex is closed for one reason: if the file is replaced while Codex is running, Codex overwrites it with the old account's values from memory. What gets closed is the Codex desktop app with its child processes, and any `codex.exe` running in a terminal.

#### Claude

The Claude desktop app keeps its login in two places in its data folder.

| Place | Contents |
|---|---|
| Three entries in `config.json` | `oauth:tokenCache`, `oauth:tokenCacheV2`, `lastKnownAccountUuid`. The tokens are stored locked by Claude |
| `Network\Cookies`, `Network\Cookies-journal` | The claude.ai web login |

This program saves only those three entries and the cookie files per account, and swaps them. The rest of `config.json` is app settings unrelated to the account and is left alone.

1. It first rules out cases where it cannot switch. If there is no saved login, or Claude keeps its login in a way the program does not recognize, Claude is not closed.
2. If Claude is running, it asks whether it may close it, then ends it. Closing the window alone leaves Claude in the notification area, so it ends Claude the way Windows does when it closes an app.
3. It copies `config.json` and the cookie files. The 10 most recent copies are kept.
4. It handles the settings journal Claude left on exit (`config.json.journal`) the same way Claude would at its next start.
5. It saves the outgoing account's login and puts in the chosen account's.
6. If Claude was running, it starts it again.

If step 5 fails, it restores the copy from step 3. If the restore fails too, it does not start Claude and tells you where the copy is.

While Claude is running, the account you are logged in to is only added to the list. The cookie file is locked, so the login files are saved at the next switch.

If you start this program from a terminal inside Claude, it restarts itself through Explorer. Claude ends the programs it started when it exits, so otherwise this program would die in the middle of a switch.

The Claude part was written from scratch with [SnlperStripes/claude-account-switcher](https://github.com/SnlperStripes/claude-account-switcher) (Apache-2.0) as a reference.

#### Claude Code (terminal)

Claude Code in the terminal keeps its login in two places in your user folder.

| Place | Contents |
|---|---|
| The `claudeAiOauth` entry in `.claude\.credentials.json` | The login token. The same file also holds MCP server tokens (`mcpOAuth`) |
| The `oauthAccount` entry in `.claude.json` | Display information such as the account email and organization. The same file holds all of Claude Code's settings |

This program changes only those two entries. Everything else in the files, including the indentation, is left as it is.

1. It goes ahead only when it has confirmed whose login is current. The login file has no account name, so it trusts only what `https://api.anthropic.com/api/oauth/profile` answers. `oauthAccount` is not used to tell accounts apart, because the desktop app's Code tab also rewrites it with its own account.
2. If Claude Code is running, it asks whether it may close it, then ends it. If the login is swapped while it runs, Claude Code overwrites it with the old account's values when it refreshes its token. The desktop app, and the Claude Code the desktop app started for its Code tab, are not ended.
3. It saves the outgoing account's two entries, locked to your Windows user account.
4. It puts in the chosen account's entries. If `oauthAccount` was never saved for that account, it removes the entry so that Claude Code fetches it again.

`.claude.json` is rewritten often by Claude Code and by the desktop app's Code tab. If the file changed after it was read, the program starts over, and if changing the second file fails, it restores the first.

A login whose token has expired and whose owner is not yet known cannot be checked with the server. The panel then shows `지금 로그인을 확인할 수 없습니다` (can't verify the current login) and blocks switching. Running `claude` once in a terminal clears it.

#### Usage

| Service | Address asked | What is sent |
|---|---|---|
| Codex | `https://chatgpt.com/backend-api/wham/usage` | The access token from the saved login |
| Claude | `https://api.anthropic.com/api/oauth/usage` | That account's token, taken out of the unlocked token bundle |
| Claude Code | `https://api.anthropic.com/api/oauth/usage` | That account's access token |

The current account is asked every 2 minutes and the others every 10 minutes. For Claude and Claude Code, the first time a login is seen the program asks `https://api.anthropic.com/api/oauth/profile` once to learn whose it is and which plan it has. These addresses are not publicly documented. If a service changes them, usage shows `조회 실패` (lookup failed) and switching keeps working.

### Data

| Place | Contents |
|---|---|
| `%USERPROFILE%\.ai-account-switcher\accounts.json` | Names, emails, and plans of the Codex accounts. No tokens |
| `%USERPROFILE%\.ai-account-switcher\accounts\*.bin` | A login copy per Codex account, encrypted so that only your Windows user account can open it |
| `%USERPROFILE%\.ai-account-switcher\backups\*.bin` | Copies of Codex login files whose account could not be identified, encrypted the same way |
| `%USERPROFILE%\.ai-account-switcher\claude\accounts.json` | Names, emails, and plans of the Claude accounts. No tokens |
| `%USERPROFILE%\.ai-account-switcher\claude\accounts\` | Login entries and cookie files per Claude account, still locked as Claude left them |
| `%USERPROFILE%\.ai-account-switcher\claude\backups\` | Copies of the Claude files made before switching. The 10 most recent |
| `%USERPROFILE%\.ai-account-switcher\claude-code\accounts.json` | Names, emails, and plans of the Claude Code accounts. No tokens |
| `%USERPROFILE%\.ai-account-switcher\claude-code\accounts\` | Login entries per Claude Code account, encrypted so that only your Windows user account can open them |
| `%USERPROFILE%\.ai-account-switcher\settings.json` | The panel's appearance, and whether run-at-startup has been turned on the first time |
| `%USERPROFILE%\.ai-account-switcher\usage.json` | The last usage read. Only percentages and times, shown right after a restart |
| `%USERPROFILE%\.ai-account-switcher\switcher.log` | Activity log. Token values are never written |

The network is used only to look up usage and Claude and Claude Code account information. Tokens go only to the addresses in the table above, and responses that redirect to another address are not followed. Saved copies cannot be opened on another PC or under another Windows user. Claude's tokens are never written to disk unlocked; they are unlocked only in memory when usage is asked.

To remove the program, turn off `Windows 시작 시 실행` (Run at Windows startup) in the settings, quit, then delete the exe and the data folder above.

### Good to know

All services

- Switching interrupts work in progress. Switch after the work is done.
- This program does not refresh the tokens of accounts you are not using. An account left unused for a long time shows `로그인 갱신 필요` (login needs refreshing) in place of its usage. Switch to it and the app refreshes the login, and usage shows again.
- An account left unused for a long time may have an expired login. If the app asks you to log in after a switch, log in again.
- Whether using several accounts is allowed is up to each service's terms. Check before you use this.

Codex

- Don't log out inside Codex. If logging out ends that login on the server, the saved copy stops working too. Whether it really does has not been confirmed. If a copy doesn't work, choose Codex under `계정 추가` and log in again.
- Accounts logged in with an API key show no usage.
- If the `CODEX_HOME` environment variable is set, the `auth.json` in that folder is used.
- It does not work if Codex is set to keep its login in the Windows credential store rather than in a file.

Claude

- Don't use Log out in Claude's menu. Logging out ends that login on the server, which makes the saved copy useless as well. To add an account, choose Claude under `계정 추가`.
- Claude keeps a separate conversation list per account in its Code tab. After a switch, conversations from the other account are not in the list. They are still on disk and show again when you switch back.
- The desktop app's Code tab uses the desktop app's login. It switches separately from the terminal Claude Code account.
- Claude's file layout is not a published format. If an update changes it, the program stops switching and tells you. Wait for a new version of this program.

Claude Code (terminal)

- **Switching between two real accounts has not been confirmed yet.** It was tested only with fake config folders.
- Don't use Claude Code's `/logout`. If logging out ends that login on the server, the saved copy stops working too. Whether it really does has not been confirmed. To add an account, choose Claude Code under `계정 추가`.
- Switching ends Claude Code running in terminals and editor extensions (VS Code and others). You can pick a conversation back up with `claude --resume`.
- Claude Code installed with npm and running as `node.exe` is not detected. Close it yourself before switching.
- If the `CLAUDE_CONFIG_DIR` environment variable is set, the `.credentials.json` and `.claude.json` in that folder are used.
- Claude Code used with an API key or a cloud provider (Bedrock and others) is not covered.

### Build

You need [Rust](https://rustup.rs) (stable, MSVC) and the C++ tools from Visual Studio Build Tools.

```powershell
cargo test
```

```powershell
cargo build --release
```

This creates `target\release\AIAccountSwitcher.exe`.

The tests use only temporary folders and fake responses. They do not touch the real login files of Codex, Claude, or Claude Code, and they do not contact any server. Quit the running program before building again.

Releases are made with `scripts\release.ps1`. It runs the checks, tests, and build, then publishes to GitHub Releases. See the [release guide](docs/release.md) (Korean).

| File | Contents |
|---|---|
| `src\auth_file.rs` | Works out which account a Codex `auth.json` belongs to |
| `src\account_store.rs` | Saving, switching, and saving back Codex accounts |
| `src\codex_processes.rs` | Finds, closes, and restarts a running Codex |
| `src\claude_desktop.rs` | Claude's file locations, `config.json` handling, token unlocking, and the settings journal |
| `src\claude_store.rs` | The shared part of the Claude account lists, and saving, switching, and restoring desktop app accounts |
| `src\claude_code.rs` | Where terminal Claude Code keeps its login, and saving and switching its accounts |
| `src\claude_processes.rs` | Finds and ends a running Claude and terminal Claude Code. Restarts Claude |
| `src\processes.rs` | The shared part of finding and ending processes |
| `src\usage.rs` | Looking up and reading usage, and the polling intervals |
| `src\http.rs` | HTTPS requests (WinHTTP) |
| `src\app.rs` | What the panel shows, and the switch and register actions |
| `src\flyout.rs` | The panel window: drawing cards and bars, mouse and keyboard |
| `src\gfx.rs` | Drawing shapes and text (GDI+ and GDI) |
| `src\ui.rs` | The notification area icon, confirmation dialogs, and the name prompt |
| `src\settings.rs` | Appearance and colors, and run at Windows startup |
| `src\tests\` | Tests |
| `assets\icon.ico` | The program icon, drawn by `scripts\make-icon.py` |
| `scripts\` | The release build, publishing to GitHub, drawing the icon, and rendering the English intro video |
| `docs\` | The release guide and working rules (Korean) |

---

## 한국어

[설치](#설치) · [처음 쓰기](#처음-쓰기) · [동작 방식](#동작-방식) · [데이터](#데이터) · [주의사항](#주의사항) · [빌드](#빌드)

Codex(데스크톱 앱 · CLI), Claude 데스크톱 앱, 터미널 Claude Code 를 위한 Windows 트레이 프로그램이다.

- **계정 전환.** 계정 여러 개를 등록해 두고 패널에서 고르면 앱을 닫고, 로그인을 바꾸고, 다시 켠다.
- **사용량.** 등록한 모든 계정의 사용률을 막대로, 초기화 시각을 그 옆에 나란히 보여 준다. 아이콘의 막대는 지금 계정의 사용률이다.
- **보관한 로그인은 이 PC 안에 있다.** Windows 사용자 계정으로만 풀리게 잠겨 있고, 사용량을 물을 때 그 서비스의 주소로만 보낸다.

### 왜 만들었나

계정을 둘 이상 쓰면 계정을 바꿀 때마다 같은 일을 되풀이한다.

1. **로그아웃한다.** 그 계정의 로그인이 사라진다. 다음에 쓸 때 처음부터 다시 로그인해야 한다.
2. **다른 계정으로 로그인한다.** 브라우저가 열리고, 계정을 고르고, 인증을 거친다.
3. **어느 계정에 여유가 있는지 짐작한다.** 사용량은 로그인한 계정 것만 보인다.

이 프로그램은 계정마다 로그인을 보관해 두었다가 바꿔 끼운다. 로그인은 계정마다 한 번만 한다.

### Rust 포팅

원본은 C#(.NET)으로 만든 프로그램이다. 이 저장소는 같은 기능을 Rust 와 Windows API 로 다시 썼다.

- **파일 하나로 돈다.** exe 가 약 0.8MB 이고, .NET 이나 VC++ 재배포 패키지를 따로 깔지 않는다.
- **보관해 둔 계정을 이어서 쓴다.** 데이터 폴더와 형식이 원본과 같아, 원본에서 등록한 계정을 읽는다.
- **버전은 따로 매긴다.** 이 저장소의 버전은 0.1 부터 시작하고, 원본의 버전 번호와 관계가 없다.
- **자동 업데이트는 없다.** 원본 v1.2.0 에 들어간 새 버전 알림과 자동 업데이트는 옮기지 않았다. 새 버전은 [릴리즈](https://github.com/zinzza/AI-Account-Switcher/releases)에서 받는다.

### 설치

1. [`AIAccountSwitcher.exe`](https://github.com/zinzza/AI-Account-Switcher/releases/latest/download/AIAccountSwitcher.exe) 를 받는다.
2. 원하는 폴더에 두고 실행한다. 설치 과정이 없고 따로 깔 것도 없다.
3. 작업표시줄 오른쪽 알림 영역에 아이콘이 생긴다. Windows 11 은 새 아이콘을 `^` 안에 숨긴다.
   끌어서 작업표시줄에 꺼내 둔다.

서명하지 않은 프로그램이라 처음 실행할 때 Windows 가 "PC 보호" 창을 띄울 수 있다.
`추가 정보` 를 누른 뒤 `실행` 을 누른다. 받은 파일은 릴리즈의 [`SHA256SUMS.txt`](https://github.com/zinzza/AI-Account-Switcher/releases/latest/download/SHA256SUMS.txt) 로 대조할 수 있다.

| 필요한 것 | 내용 |
|---|---|
| Windows | 10 또는 11, 64비트 |
| Codex | 스토어판 데스크톱 앱이나 CLI. ChatGPT 계정으로 로그인해 쓰는 경우 |
| Claude | 데스크톱 앱. 없으면 패널에 Claude 구역이 보이지 않는다 |
| Claude Code | 터미널에서 쓰는 `claude` 명령. 로그인한 적이 없으면 패널에 Claude Code 구역이 보이지 않는다 |

### 처음 쓰기

아이콘을 누르면 패널이 뜬다. 왼쪽 · 오른쪽 어느 쪽으로 눌러도 같다. 패널은 Codex, Claude, Claude Code (터미널) 구역으로 나뉘고, 세 구역의 쓰는 법은 같다.
계정도 로그인도 없는 구역은 보이지 않는다.

1. 지금 로그인된 계정이 `등록 안 된 로그인` 카드로 보인다. `등록` 을 누르면 목록에 오른다.
2. 맨 아래 `계정 추가` 를 누르고 서비스를 고른다. Codex 와 Claude 는 앱이 로그인 화면으로 열리고,
   Claude Code 는 터미널이 열려 `claude auth login` 을 시작한다.
   다른 계정으로 로그인하면 그 계정이 자동으로 등록된다. 계정마다 한 번만 한다.
3. 그 뒤로는 계정 카드를 누르면 바뀐다. 지금 쓰는 계정은 강조색 테두리와 `사용 중` 으로 표시한다.

| 패널 | 하는 일 |
|---|---|
| 계정 카드 | 누르면 그 계정으로 전환한다. 사용량을 창마다 막대 · 퍼센트 · 초기화 시각으로 보여 준다. 막대는 70% 부터 노란색, 90% 부터 빨간색이다 |
| 카드의 `⋯` | 이름을 바꾸거나 보관한 로그인을 지운다 |
| `등록 안 된 로그인` 카드 | 등록 안 된 계정으로 로그인돼 있을 때만 보인다 |
| 계정 추가 | 지금 로그인을 보관하고 로그인 화면(Claude Code 는 터미널)을 연다 |
| 위쪽의 새로 고침 | 모든 계정의 사용량을 지금 다시 받는다 |
| 위쪽의 설정 | Windows 시작 시 실행(처음 실행할 때 켜진다), 화면 모드(Windows 설정 따름 · 밝게 · 어둡게), 데이터 폴더 열기, 버전 확인, GitHub 에서 보기, 최신 버전 받기, 프로그램 종료 |

패널은 바깥을 누르거나 Esc 를 누르면 닫힌다. 화살표 키와 Enter 로도 고를 수 있다.
계정이 많아 화면 높이를 넘으면 카드만 마우스 휠로 넘어가고, 위쪽 머리줄과 맨 아래 `계정 추가` 는 제자리에 남는다.
창 모서리는 Windows 11 에서만 둥글다.

아이콘에는 지금 계정 이름의 첫 글자가 보인다. Codex, Claude, Claude Code 순서로 처음 나오는 계정이다.
아이콘 아래의 막대는 그 계정의 사용률이고, 90% 를 넘으면 노란색이 된다.
아이콘에 마우스를 올리면 서비스마다 지금 계정과 사용량이 보인다. 계정에 5시간 창이 없으면 주간 창만 보인다. Claude 계정에 모델 하나에만 걸린 주간 한도가 있으면(예: Fable) 그 사용률도 옆에 적는다.

### 동작 방식

#### Codex

Codex 는 로그인 정보를 사용자 폴더의 `.codex\auth.json` 하나에 둔다.
이 프로그램은 계정마다 그 파일의 사본을 보관했다가, 고른 계정의 사본으로 바꿔 끼운다.

1. Codex 가 켜져 있으면 닫아도 되는지 묻고 닫는다.
2. 떠나는 계정의 `auth.json` 을 보관함에 되저장한다.
3. 고른 계정의 사본을 `auth.json` 자리에 놓는다.
4. Codex 데스크톱 앱이 켜져 있었으면 다시 켠다.

Codex 는 쓰는 동안 로그인을 갱신하고, 갱신하면 옛 값은 무효가 된다.
그래서 떠날 때 되저장하고, 켜져 있는 동안에도 3초마다 파일이 바뀌었는지 보고 보관함에 반영한다.

Codex 를 닫는 이유는 하나다. 켜진 채로 파일을 바꾸면 Codex 가 메모리에 든 옛 계정 값으로 파일을 덮어쓴다.
닫는 대상은 Codex 데스크톱 앱과 그 하위 프로세스, 그리고 터미널에서 도는 `codex.exe` 다.

#### Claude

Claude 데스크톱 앱은 로그인을 데이터 폴더의 두 군데에 둔다.

| 자리 | 내용 |
|---|---|
| `config.json` 의 항목 3개 | `oauth:tokenCache`, `oauth:tokenCacheV2`, `lastKnownAccountUuid`. 토큰은 Claude 가 잠근 채로 들어 있다 |
| `Network\Cookies`, `Network\Cookies-journal` | claude.ai 웹 로그인 |

이 프로그램은 그 항목 3개와 쿠키 파일만 계정별로 보관했다가 바꿔 끼운다.
`config.json` 의 나머지 항목은 계정과 상관없는 앱 설정이라 그대로 둔다.

1. 전환할 수 없는 경우를 먼저 가린다. 보관한 로그인이 없거나 Claude 가 모르는 방식으로 로그인을 두고 있으면 Claude 를 끄지 않는다.
2. Claude 가 켜져 있으면 닫아도 되는지 묻고 끝낸다. 창을 닫는 것만으로는 Claude 가 알림 영역에 남으므로, Windows 가 앱을 닫을 때와 같은 방식으로 끝낸다.
3. `config.json` 과 쿠키 파일의 사본을 뜬다. 최근 10개를 남긴다.
4. Claude 가 끝나면서 남긴 설정 저널(`config.json.journal`)을 Claude 가 다음 시작 때 할 대로 처리한다.
5. 떠나는 계정의 로그인을 보관하고, 고른 계정의 것을 넣는다.
6. Claude 가 켜져 있었으면 다시 켠다.

5번에서 실패하면 3번의 사본으로 되돌린다. 되돌리기도 실패하면 Claude 를 켜지 않고 사본의 자리를 알려 준다.

지금 로그인한 계정은 Claude 가 켜져 있는 동안 목록에만 오른다. 쿠키 파일이 잠겨 있어서, 로그인 파일은 다음 전환 때 보관한다.

Claude 안의 터미널에서 이 프로그램을 띄우면 스스로 탐색기를 거쳐 다시 시작한다.
Claude 는 끝날 때 자기가 띄운 프로그램도 끝내므로, 그대로 두면 전환 도중에 이 프로그램이 죽는다.

Claude 쪽 방식은 [SnlperStripes/claude-account-switcher](https://github.com/SnlperStripes/claude-account-switcher)(Apache-2.0)를 참고해 새로 썼다.

#### Claude Code (터미널)

터미널 Claude Code 는 로그인을 사용자 폴더의 두 군데에 둔다.

| 자리 | 내용 |
|---|---|
| `.claude\.credentials.json` 의 `claudeAiOauth` 항목 | 로그인 토큰. 같은 파일에 MCP 서버 토큰(`mcpOAuth`)도 있다 |
| `.claude.json` 의 `oauthAccount` 항목 | 계정 이메일 · 조직 같은 표시용 정보. 같은 파일에 Claude Code 의 설정 전부가 있다 |

이 프로그램은 그 두 항목만 바꾼다. 파일의 나머지 항목과 들여쓰기는 그대로 둔다.

1. 지금 로그인이 누구 것인지 확인된 경우에만 진행한다. 로그인 파일에는 계정 이름이 없어서,
   `https://api.anthropic.com/api/oauth/profile` 에 물어 확인한 것만 믿는다.
   `oauthAccount` 는 데스크톱 앱의 Code 탭도 자기 계정으로 고쳐 쓰므로 누구 것인지 가리는 데 쓰지 않는다.
2. Claude Code 가 켜져 있으면 닫아도 되는지 묻고 끝낸다. 켜진 채로 바꾸면 Claude Code 가 토큰을 새로 받으면서 옛 계정 값으로 덮어쓴다.
   데스크톱 앱과, 데스크톱 앱이 Code 탭용으로 띄운 Claude Code 는 끝내지 않는다.
3. 떠나는 계정의 두 항목을 Windows 사용자 계정으로 잠가 보관한다.
4. 고른 계정의 항목을 넣는다. `oauthAccount` 를 보관한 적이 없는 계정이면 그 항목을 지워 Claude Code 가 다시 받게 한다.

`.claude.json` 은 Claude Code 와 데스크톱 앱의 Code 탭이 수시로 고쳐 쓴다. 읽은 뒤에 파일이 바뀌었으면 처음부터 다시 하고,
둘째 파일을 고치다 실패하면 첫째 파일을 되돌린다.

로그인 토큰의 기한이 지났는데 누구 것인지 아직 모르는 로그인은 서버에 물을 수 없다.
이때는 패널에 `지금 로그인을 확인할 수 없습니다` 가 보이고 전환을 막는다. 터미널에서 `claude` 를 한 번 실행하면 풀린다.

#### 사용량

| 서비스 | 묻는 주소 | 싣는 것 |
|---|---|---|
| Codex | `https://chatgpt.com/backend-api/wham/usage` | 보관한 로그인의 access token |
| Claude | `https://api.anthropic.com/api/oauth/usage` | 잠긴 토큰 묶음을 풀어 꺼낸 그 계정의 토큰 |
| Claude Code | `https://api.anthropic.com/api/oauth/usage` | 그 계정의 access token |

지금 계정은 2분, 나머지 계정은 10분마다 묻는다. Claude 와 Claude Code 는 로그인을 처음 볼 때 누구 것인지와 요금제를 알려고
`https://api.anthropic.com/api/oauth/profile` 에 한 번 묻는다.
이 주소들은 공개 문서에 없다. 서비스가 바꾸면 사용량이 `조회 실패` 로 보이고 전환 기능은 그대로 돈다.

### 데이터

| 자리 | 내용 |
|---|---|
| `%USERPROFILE%\.ai-account-switcher\accounts.json` | Codex 계정의 이름 · 이메일 · 요금제 목록. 토큰은 없다 |
| `%USERPROFILE%\.ai-account-switcher\accounts\*.bin` | Codex 계정별 로그인 사본. Windows 사용자 계정으로만 풀리게 암호화돼 있다 |
| `%USERPROFILE%\.ai-account-switcher\backups\*.bin` | 어느 계정 것인지 알 수 없는 Codex 로그인 파일의 사본. 같은 방식으로 암호화돼 있다 |
| `%USERPROFILE%\.ai-account-switcher\claude\accounts.json` | Claude 계정의 이름 · 이메일 · 요금제 목록. 토큰은 없다 |
| `%USERPROFILE%\.ai-account-switcher\claude\accounts\` | Claude 계정별 로그인 항목과 쿠키 파일. Claude 가 잠근 그대로다 |
| `%USERPROFILE%\.ai-account-switcher\claude\backups\` | 전환 전에 뜬 Claude 파일 사본. 최근 10개 |
| `%USERPROFILE%\.ai-account-switcher\claude-code\accounts.json` | Claude Code 계정의 이름 · 이메일 · 요금제 목록. 토큰은 없다 |
| `%USERPROFILE%\.ai-account-switcher\claude-code\accounts\` | Claude Code 계정별 로그인 항목. Windows 사용자 계정으로만 풀리게 암호화돼 있다 |
| `%USERPROFILE%\.ai-account-switcher\settings.json` | 패널의 화면 모드, Windows 시작 시 실행을 처음 한 번 켰는지 |
| `%USERPROFILE%\.ai-account-switcher\usage.json` | 마지막으로 읽은 사용량. 퍼센트와 시각만 담고, 다시 띄운 직후에 보인다 |
| `%USERPROFILE%\.ai-account-switcher\switcher.log` | 동작 기록. 토큰 값은 적지 않는다 |

네트워크는 사용량과 Claude · Claude Code 계정 정보 조회에만 쓴다. 토큰은 위 표의 주소로만 나가고, 다른 주소로 넘기는 응답은 따라가지 않는다.
보관한 사본은 다른 PC 나 다른 Windows 사용자로 옮기면 풀리지 않는다.
Claude 의 토큰은 풀어서 디스크에 적지 않는다. 사용량을 물을 때 메모리에서만 푼다.

지우려면 `Windows 시작 시 실행` 을 끄고 종료한 뒤, exe 와 위의 데이터 폴더를 지운다.

### 주의사항

공통

- 전환하면 진행 중이던 작업이 끊긴다. 작업이 끝난 뒤에 전환한다.
- 안 쓰는 계정의 토큰은 이 프로그램이 갱신하지 않는다. 오래 안 쓴 계정은 사용량 자리에 `로그인 갱신 필요` 가 보인다.
  그 계정으로 전환하면 앱이 갱신하고 사용량도 다시 보인다.
- 오래 쓰지 않은 계정은 로그인 기한이 지나 있을 수 있다. 전환한 뒤 앱이 로그인을 요구하면 다시 로그인한다.
- 계정을 여럿 쓰는 것이 약관에 맞는지는 각 서비스가 정한다. 쓰기 전에 확인한다.

Codex

- Codex 안에서 로그아웃하지 않는다. 로그아웃이 그 로그인을 서버에서 끊으면 보관한 사본도 못 쓰게 된다.
  실제로 끊는지는 확인하지 못했다. 사본이 안 먹으면 `계정 추가` 에서 Codex 를 골라 다시 로그인한다.
- API 키로 로그인한 계정은 사용량이 보이지 않는다.
- `CODEX_HOME` 환경 변수가 있으면 그 폴더의 `auth.json` 을 쓴다.
- Codex 가 로그인 정보를 파일이 아니라 Windows 자격 증명 저장소에 두도록 설정돼 있으면 동작하지 않는다.

Claude

- Claude 메뉴의 로그아웃을 쓰지 않는다. 로그아웃은 그 로그인을 서버에서 끊어, 보관한 사본까지 못 쓰게 만든다.
  계정을 더할 때는 `계정 추가` 에서 Claude 를 고른다.
- Claude 는 Code 탭의 대화 목록을 계정별로 따로 둔다. 계정을 바꾸면 다른 계정에서 하던 대화는 목록에 보이지 않는다.
  대화는 디스크에 남아 있고, 그 계정으로 돌아가면 다시 보인다.
- 데스크톱 앱의 Code 탭은 데스크톱 앱의 로그인을 쓴다. 터미널 Claude Code 의 계정과는 따로 바뀐다.
- Claude 의 파일 구성은 공개된 규격이 아니다. Claude 가 업데이트로 구성을 바꾸면 전환을 그만두고 알린다.
  그때는 이 프로그램의 새 버전을 기다린다.

Claude Code (터미널)

- 실제 계정 둘로 전환해 보는 확인은 아직 하지 못했다. 테스트는 가짜 설정 폴더로만 했다.
- Claude Code 의 `/logout` 을 쓰지 않는다. 로그아웃이 그 로그인을 서버에서 끊으면 보관한 사본도 못 쓰게 된다.
  실제로 끊는지는 확인하지 못했다. 계정을 더할 때는 `계정 추가` 에서 Claude Code 를 고른다.
- 전환할 때 터미널과 편집기 확장(VS Code 등)에서 도는 Claude Code 를 끝낸다. 대화는 `claude --resume` 으로 이어 갈 수 있다.
- npm 으로 설치해 `node.exe` 로 도는 Claude Code 는 찾지 못한다. 이 경우 전환 전에 직접 닫는다.
- `CLAUDE_CONFIG_DIR` 환경 변수가 있으면 그 폴더의 `.credentials.json` 과 `.claude.json` 을 쓴다.
- API 키나 클라우드 제공자(Bedrock 등)로 쓰는 Claude Code 는 대상이 아니다.

### 빌드

[Rust](https://rustup.rs)(stable, MSVC)와 Visual Studio Build Tools 의 C++ 도구가 필요하다.

```powershell
cargo test
```

```powershell
cargo build --release
```

`target\release\AIAccountSwitcher.exe` 가 만들어진다.

테스트는 임시 폴더와 가짜 응답만 쓴다. 실제 Codex · Claude · Claude Code 의 로그인 파일을 건드리지 않고 서버에도 묻지 않는다.
다시 빌드할 때는 실행 중인 프로그램을 먼저 종료한다.

배포는 `scripts\release.ps1` 로 한다. 검사 · 테스트 · 빌드를 거쳐 GitHub Releases 에 올린다. 자세한 것은 [배포 절차](docs/release.md)에 있다.

| 파일 | 내용 |
|---|---|
| `src\auth_file.rs` | Codex 의 `auth.json` 이 어느 계정의 것인지 가려낸다 |
| `src\account_store.rs` | Codex 계정 보관 · 전환 · 되저장 |
| `src\codex_processes.rs` | 실행 중인 Codex 를 찾고 닫고 다시 켠다 |
| `src\claude_desktop.rs` | Claude 의 파일 자리, `config.json` 다루기, 토큰 풀기, 설정 저널 처리 |
| `src\claude_store.rs` | Claude 계정 목록의 공통 부분, 데스크톱 앱 계정 보관 · 전환 · 되돌리기 |
| `src\claude_code.rs` | 터미널 Claude Code 의 로그인 자리, 계정 보관 · 전환 |
| `src\claude_processes.rs` | 실행 중인 Claude 와 터미널 Claude Code 를 찾고 끝낸다. Claude 는 다시 켠다 |
| `src\processes.rs` | 프로세스 찾기 · 끝내기의 공통 부분 |
| `src\usage.rs` | 사용량 조회 · 해석 · 조회 주기 |
| `src\http.rs` | HTTPS 요청 (WinHTTP) |
| `src\app.rs` | 패널에 보일 내용, 전환 · 등록 동작 |
| `src\flyout.rs` | 패널 창. 카드 · 막대 그리기, 마우스 · 키보드 |
| `src\gfx.rs` | 도형 · 글자 그리기 (GDI+ · GDI) |
| `src\ui.rs` | 알림 영역 아이콘, 확인 창, 이름 입력 창 |
| `src\settings.rs` | 화면 모드와 색, Windows 시작 시 실행 |
| `src\tests\` | 테스트 |
| `assets\icon.ico` | 프로그램 아이콘. `scripts\make-icon.py` 로 그린다 |
| `scripts\` | 배포용 빌드와 GitHub 배포, 아이콘 그리기, 영문 소개 영상 만들기 |
| `docs\` | 배포 절차와 작업 규칙 |

---

## License · 라이선스

[MIT](LICENSE). The original author's copyright notice is kept as it is. · [MIT 라이선스](LICENSE)를 따른다. 원저작자의 저작권 표시를 그대로 둔다.

## Credits · 출처

- [logsim5295/AI-Account-Switcher](https://github.com/logsim5295/AI-Account-Switcher) (MIT) — the original C# program · 원본 C# 프로그램
- [zinzza/AI-Account-Switcher](https://github.com/zinzza/AI-Account-Switcher) — this repository, a fork of the original ported to Rust · 이 저장소. 원본의 포크이며 Rust 로 포팅했다.
- [SnlperStripes/claude-account-switcher](https://github.com/SnlperStripes/claude-account-switcher) (Apache-2.0) — reference for the Claude desktop part, which was written from scratch · Claude 데스크톱 앱 쪽 방식을 참고해 새로 썼다.
