<div align="center">

<img src="assets/icon.png" width="96" alt="AI Account Switcher 아이콘">

<a href="assets/intro.mp4">
  <img src="assets/intro.webp" width="880" alt="AI Account Switcher 사용 예시. Windows 트레이에서 Codex 계정별 사용량과 초기화 시각을 확인하고 개인 계정에서 회사 계정으로 전환한다.">
</a>

[16초 소개 영상 보기 (MP4 · 소리 포함)](assets/intro.mp4)

[![최신 릴리즈](https://img.shields.io/github/v/release/zinzza/AI-Account-Switcher)](https://github.com/zinzza/AI-Account-Switcher/releases/latest)
[![다운로드 수](https://img.shields.io/github/downloads/zinzza/AI-Account-Switcher/total)](https://github.com/zinzza/AI-Account-Switcher/releases)
[![테스트](https://github.com/zinzza/AI-Account-Switcher/actions/workflows/test.yml/badge.svg)](https://github.com/zinzza/AI-Account-Switcher/actions/workflows/test.yml)
[![라이선스: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Windows 10 | 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-lightgrey)

**Codex 와 Claude 의 사용량을 트레이에서 본다. 한도에 닿으면 다음 계정으로 넘어간다. 클릭 한 번이고, 다시 로그인하지 않는다.**

Codex(데스크톱 앱 · CLI), Claude 데스크톱 앱, 터미널 Claude Code 를 위한 Windows 트레이 프로그램이다.

**계정 전환:** 계정 여러 개를 등록해 두고 패널에서 고르면 앱을 닫고, 로그인을 바꾸고, 다시 켠다.

**사용량:** 등록한 모든 계정의 사용률을 막대로, 초기화 시각을 그 옆에 나란히 보여 준다. 아이콘의 막대는 지금 계정의 사용률이다.

**보관한 로그인은 이 PC 안에 있다.** Windows 사용자 계정으로만 풀리게 잠겨 있고, 사용량을 물을 때 그 서비스의 주소로만 보낸다.

[![Windows용 다운로드](https://img.shields.io/badge/Windows%EC%9A%A9_%EB%8B%A4%EC%9A%B4%EB%A1%9C%EB%93%9C-.exe-2ea44f?style=for-the-badge)](https://github.com/zinzza/AI-Account-Switcher/releases/latest/download/AIAccountSwitcher.exe)

[설치](#설치) · [처음 쓰기](#처음-쓰기) · [동작 방식](#동작-방식) · [데이터](#데이터) · [주의사항](#주의사항) · [빌드](#빌드) · [원본과 라이선스](#원본과-라이선스)

비공식 프로그램이다. OpenAI · Anthropic 과 관계가 없다.

[logsim5295/AI-Account-Switcher](https://github.com/logsim5295/AI-Account-Switcher) 를 포크해 Rust 로 포팅한 버전이다.

</div>

---

## 왜 만들었나

계정을 둘 이상 쓰면 계정을 바꿀 때마다 같은 일을 되풀이한다.

1. **로그아웃한다.** 그 계정의 로그인이 사라진다. 다음에 쓸 때 처음부터 다시 로그인해야 한다.
2. **다른 계정으로 로그인한다.** 브라우저가 열리고, 계정을 고르고, 인증을 거친다.
3. **어느 계정에 여유가 있는지 짐작한다.** 사용량은 로그인한 계정 것만 보인다.

이 프로그램은 계정마다 로그인을 보관해 두었다가 바꿔 끼운다. 로그인은 계정마다 한 번만 한다.

## Rust 포팅

원본은 C#(.NET)으로 만든 프로그램이다. 이 저장소는 같은 기능을 Rust 와 Windows API 로 다시 썼다.

- **파일 하나로 돈다.** exe 가 약 0.8MB 이고, .NET 이나 VC++ 재배포 패키지를 따로 깔지 않는다.
- **보관해 둔 계정을 이어서 쓴다.** 데이터 폴더와 형식이 원본과 같아, 원본에서 등록한 계정을 읽는다.
- **버전은 따로 매긴다.** 이 저장소의 버전은 0.1 부터 시작하고, 원본의 버전 번호와 관계가 없다.
- **자동 업데이트는 없다.** 원본 v1.2.0 에 들어간 새 버전 알림과 자동 업데이트는 옮기지 않았다. 새 버전은 [릴리즈](https://github.com/zinzza/AI-Account-Switcher/releases)에서 받는다.

## 설치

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

## 처음 쓰기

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

## 동작 방식

### Codex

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

### Claude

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

### Claude Code (터미널)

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

### 사용량

| 서비스 | 묻는 주소 | 싣는 것 |
|---|---|---|
| Codex | `https://chatgpt.com/backend-api/wham/usage` | 보관한 로그인의 access token |
| Claude | `https://api.anthropic.com/api/oauth/usage` | 잠긴 토큰 묶음을 풀어 꺼낸 그 계정의 토큰 |
| Claude Code | `https://api.anthropic.com/api/oauth/usage` | 그 계정의 access token |

지금 계정은 2분, 나머지 계정은 10분마다 묻는다. Claude 와 Claude Code 는 로그인을 처음 볼 때 누구 것인지와 요금제를 알려고
`https://api.anthropic.com/api/oauth/profile` 에 한 번 묻는다.
이 주소들은 공개 문서에 없다. 서비스가 바꾸면 사용량이 `조회 실패` 로 보이고 전환 기능은 그대로 돈다.

## 데이터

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

## 주의사항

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

## 빌드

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
| `scripts\` | 배포용 빌드와 GitHub 배포, 아이콘 그리기 |
| `docs\` | 배포 절차와 작업 규칙 |

## 원본과 라이선스

- 원본: [logsim5295/AI-Account-Switcher](https://github.com/logsim5295/AI-Account-Switcher)
- 이 저장소: [zinzza/AI-Account-Switcher](https://github.com/zinzza/AI-Account-Switcher) (원본의 포크, Rust 포팅)

[MIT 라이선스](LICENSE)를 따른다. 원저작자의 저작권 표시를 그대로 둔다.
