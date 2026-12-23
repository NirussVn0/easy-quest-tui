<div align="center">

# 🚀 Easy Quest TUI

[![Rust](https://img.shields.io/badge/Rust-1.85%2B-dea584?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Cargo](https://img.shields.io/badge/Cargo-crates.io-2f6f4f?style=for-the-badge&logo=rust&logoColor=white)](https://crates.io/)
[![License](https://img.shields.io/badge/License-GPL--3.0-F59E0B?style=for-the-badge)](./LICENSE)

**A fast, interactive terminal dashboard for viewing and running Discord Quest progress across multiple accounts.**

[Features](#-features) • [Quick Start](#-quick-start) • [Configuration](#-configuration) • [Install](#-install) • [Development](#-development) • [Release](#-release)

</div>

---

## 📸 Showcase

<div align="center">
  <img src="./screenshot/preview.png" alt="Easy Quest TUI main menu" width="900" />
</div>

## ✨ Features

- **Native Rust TUI** (ratatui + crossterm) with keyboard navigation and live status updates.
- **Multi-account execution** with configurable per-account concurrency.
- **Quest discovery and progress tracking** from Discord quest metadata.
- **Proxy support** through HTTP, HTTPS, and SOCKS5 agents.
- **Anti-detect** randomized profiles, user agents, locales, timezones, headers, and staggered starts.
- **Flexible configuration** through `tokens.txt`, `proxies.txt`, or environment variables.
- **Verified** with `cargo test` (50 tests, including TypeScript output-parity corpus tests), `cargo clippy -- -D warnings`, and `cargo build --release` (no `unsafe` code).

## ⚡ Quick Start

```bash
git clone https://github.com/NirussVn0/easy-quest-tui.git
cd easy-quest-tui
cargo build --release
cp .env.example .env
./target/release/easy-quest
```

The TUI can add an account interactively, or you can configure accounts before launch.

## 🔑 Configuration

### Token file

Create `tokens.txt` in the project directory with one token per line:

```text
token-for-account-1
token-for-account-2|http://user:password@host:port
```

You can instead place one proxy per line in `proxies.txt`; each proxy is matched to the
token on the same line. Both files are ignored by Git.

### Environment variables

```env
TOKEN_1=token-for-account-1
PROXY_1=http://user:password@host:port
TOKEN_2=token-for-account-2
CONCURRENCY=3
REQUEST_TIMEOUT_SECONDS=30
GATEWAY_TIMEOUT_SECONDS=90
QUEST_TIMEOUT_MINUTES=30
```

`CONCURRENCY` is applied independently to each account. For example, `CONCURRENCY=3`
lets every account process up to three quests at once; a failed or timed-out quest does not
stop the other quests or accounts. Request and quest deadlines prevent a stalled network call
from leaving the TUI waiting indefinitely. Gateway startup has a separate, longer timeout so a
slow proxy does not fail just because REST requests use a short deadline.

Also supported: `TOKENS`/`PROXIES` comma-separated lists, legacy `TOKEN`/`PROXY`, and
`TOKENS_FILE` for a custom token-file path. See [`.env.example`](./.env.example).

## 📦 Install

Build the release binary:

```bash
cargo build --release
```

The binary is written to `target/release/easy-quest`. Copy it anywhere and run:

```bash
./easy-quest
```

Requires a Rust toolchain (1.85+). No Node.js or npm needed — the original TypeScript
implementation remains under [`legacy-typescript/`](./legacy-typescript) as a reference.

## 🧰 Development

| Command                         | Purpose                          |
| ------------------------------- | -------------------------------- |
| `cargo run`                     | Run the TUI directly             |
| `cargo test`                    | Run the full test suite (50)     |
| `cargo clippy -- -D warnings`   | Lint (no warnings)               |
| `cargo fmt`                     | Format code                      |
| `cargo build --release`         | Produce the release binary        |

```text
src/
├── config/     Runtime configuration and client constants
├── core/       Account orchestration and anti-detection behavior
│   ├── orchestrator.rs   Quest ordering, concurrency, and completion handling
│   └── anti_detect.rs    Randomized profiles, UA, locale, timezone, headers
├── discord/    Discord client, gateway, quest manager, and executor
├── tui/        ratatui rendering (menu, add-token, accounts, farming)
├── utils/      Formatting, proxy, and helper utilities (TS-parity tested)
└── app.rs      Application state machine and event loop
```

## 🚢 Release

Tag a release with `git tag v2.0.1 && git push origin v2.0.1`. Builds are reproducible via
`cargo build --release` with the committed `Cargo.lock`; the binary is self-contained and
needs no runtime dependency.

## ⚠️ Disclaimer

Selfbots and user-token automation violate Discord's Terms of Service. This repository is
provided for educational TypeScript and CLI architecture work only. Use it at your own risk;
the maintainer is not responsible for account restrictions or bans.

## 🙏 Credits

- Inspired by [lfathh/Auto-Quest-Discord](https://github.com/lfathh/Auto-Quest-Discord)
- Built and maintained by [NirussVn0](https://github.com/NirussVn0)

## 📄 License

Licensed under [GPL-3.0](./LICENSE).
