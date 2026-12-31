<div align="center">
  <img src="assets/prism.svg" width="80" height="80" alt="">
  <h1>PrismSearch</h1>
  <p>Self-hosted metasearch. Multiple sources, one search.</p>
  <p>
    <a href="https://github.com/toasty-dev/PrismSearch/releases/latest"><img src="https://img.shields.io/github/v/release/toasty-dev/PrismSearch?color=6e56cf" alt="Latest PrismSearch release"></a>
    <a href="https://github.com/toasty-dev/PrismSearch/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/toasty-dev/PrismSearch/build.yml?branch=main&amp;label=Build" alt="Build status"></a>
    <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/language-Rust-9e3921?logo=rust" alt="Written in Rust"></a>
  </p>
  <p><a href="#linux-setup">Linux</a> · <a href="#windows-setup">Windows</a> · <a href="#macos-setup">macOS</a> · <a href="#showcase">Showcase</a> · <a href="#privacy">Privacy</a></p>
</div>

# AI USAGE DISCLAIMER
This was a blow off project that i made for personal usage originally thus extreme AI usage. I did not care too much about this project beyond being usable and replacing SearXNG with something prettier and a bit more feature dense. Its pretty decent for what it is and does give me pretty good search results while looking okay so it gets the job done. This is like literally the only thing that hasn't been done by Chatgpt 6.2 Sol is this little notice, i didn't intend to publish this originally.

### Star history
[![Cumulative GitHub stars over time](https://api.star-history.com/svg?repos=toasty-dev/PrismSearch&type=Date)](https://www.star-history.com/#toasty-dev/PrismSearch&Date)

## Showcase

| Search home | Results |
| --- | --- |
| [![Search home with a search field](docs/showcase/home.png)](docs/showcase/home.png) | [![Web results with source attribution and a calculator Rich Result](docs/showcase/results.png)](docs/showcase/results.png) |
| **Image search** | **Settings and theme editor** |
| [![Image results arranged in tiles that preserve their aspect ratios](docs/showcase/images.png)](docs/showcase/images.png) | [![Settings sidebar and visual theme editor with a live preview](docs/showcase/settings.png)](docs/showcase/settings.png) |

Screenshots use sample results. Images are from the [NASA Apollo 11 archive](https://images.nasa.gov/search?q=apollo%2011). See also [provider ordering](docs/showcase/providers.png). PrismSearch supports Videos, News, Shopping, Maps, on-demand AI summaries, and local coding assistants.

## Linux setup

1. Install [stable Rust](https://rustup.rs/) and the build packages for your distribution. Reopen your terminal after installing Rust.

   <details>
   <summary>Package commands by distribution</summary>

   | Distribution | Run in your terminal |
   | --- | --- |
   | Debian / Ubuntu | `sudo apt update && sudo apt install build-essential pkg-config libssl-dev ca-certificates` |
   | Fedora | `sudo dnf install gcc pkgconf-pkg-config openssl-devel ca-certificates` |
   | Arch | `sudo pacman -S --needed base-devel openssl ca-certificates` |
   | Alpine | `sudo apk add build-base pkgconf openssl-dev ca-certificates` (or use `doas`) |
   | Void | `sudo xbps-install -S base-devel pkg-config openssl-devel ca-certificates` |

   </details>

2. Download the source with **Code → Download ZIP** and extract it, or clone the repository. Open a terminal in the extracted folder containing `Cargo.toml` and run:

   ```sh
   cargo build --release --locked
   ./target/release/prism-search
   ```

3. Open [127.0.0.1:8080](http://127.0.0.1:8080) in your browser. Keep the terminal open while searching and press `Ctrl+C` to stop. The first Settings save creates `prism.toml` in the folder you launched from.

4. To run it from any folder, add it to your PATH:

   ```sh
   install -D -m 755 target/release/prism-search "$HOME/.local/bin/prism-search"
   ```

   If `prism-search` is not found, add `export PATH="$HOME/.local/bin:$PATH"` to your shell's startup file and reopen the terminal. Prism reads and saves `prism.toml` in the folder you launch from; pass a config path to use the same one everywhere.

<details>
<summary>Use the prebuilt binary instead</summary>

For x64 distributions with glibc 2.35 or newer, such as Ubuntu 22.04 and Debian 12. Build from source on Alpine, Void musl or ARM. Download `prism-search-linux-x64.tar.gz` from [releases](https://github.com/toasty-dev/PrismSearch/releases/latest), then run in the download folder:

```sh
tar -xzf prism-search-linux-x64.tar.gz
./prism-search
```

To add it to your PATH, run `install -D -m 755 prism-search "$HOME/.local/bin/prism-search"`.

</details>

See [hosting and configuration](docs/hosting.md) to run at login with systemd or at boot with OpenRC or runit.

## Windows setup

Download [The zip from releases](https://github.com/toasty-dev/PrismSearch/releases), extract it, then open PowerShell in the extracted folder and run:

```powershell
.\prism-search.exe
```

Open [127.0.0.1:8080](http://127.0.0.1:8080) in your browser. Keep PowerShell open; press `Ctrl+C` to stop. The first Settings save creates `%LOCALAPPDATA%\PrismSearch\prism.toml`.

To run `prism-search` from any folder, add it to your PATH, then reopen PowerShell:

```powershell
$dir = "$env:LOCALAPPDATA\Programs\PrismSearch"
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item .\prism-search.exe $dir
[Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User') + ";$dir", 'User')
```

<details>
<summary>Build from source</summary>

Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio) with **Desktop development with C++** and the Windows SDK, then install [Rust](https://rustup.rs/). In the folder containing `Cargo.toml`, run:

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo build --release --locked
.\target\release\prism-search.exe
```

</details>

## macOS setup

Download `prism-search-macos-universal.tar.gz` from [releases](https://github.com/toasty-dev/PrismSearch/releases/latest). It runs on Apple Silicon and Intel Macs. Open Terminal in the download folder and run:

```sh
tar -xzf prism-search-macos-universal.tar.gz
xattr -d com.apple.quarantine prism-search 2>/dev/null
./prism-search
```

The app is not notarized by Apple; the `xattr` command lets macOS open it. Open [127.0.0.1:8080](http://127.0.0.1:8080) in your browser. Keep Terminal open; press `Ctrl+C` to stop. The first Settings save creates `prism.toml` in the folder you launched from.

To run `prism-search` from any folder, add it to your PATH:

```sh
sudo install -d /usr/local/bin
sudo install -m 755 prism-search /usr/local/bin/prism-search
```

<details>
<summary>Build from source</summary>

Run `xcode-select --install`, then install [Rust](https://rustup.rs/) and reopen Terminal. In the folder containing `Cargo.toml`, run:

```sh
cargo build --release --locked
./target/release/prism-search
```

</details>

## Search

- **Web:** DuckDuckGo, Bing, Startpage, and Yahoo are on by default. Prism pools results from the providers you select, merges duplicate links and ranks the combined list by provider order and agreement, then by its own relevance signals. Close matches from different sites can move ahead of repeated listings from one site. Optional sources: Google (no key), Wikipedia (no key) and [Brave Search](https://brave.com/search/api/) (`BRAVE_SEARCH_API_KEY` or a key in **Settings → Providers**). Google's own results page now requires JavaScript, so the Google source is served from Startpage's Google results instead. If both are on, Prism searches Startpage once. Startpage's proof-of-work check and Yahoo's browser check are handled automatically; their challenge cookies live only in memory and are never written to disk.
- **Other categories:** Images and Videos preserve thumbnail aspect ratios. Images, Videos, News, and Shopping show Bing cards. Web, Images, Videos, and News support scrolling or **Load more**, up to 20 pages.
- **Provider access:** Some sources use public HTML and can rate-limit or fail. Set optional Web result limits per provider under **Settings → Providers**; the same limits apply to each page. API sources receive the requested count up to their limits. HTML sources are capped locally, so a lower count does not send fewer requests. The first Direct Web page opens while providers are still searching, then fills in the ranked results. Prism gives a second provider extra time to contribute before skipping slow sources.
- **Address bar:** Turn on **Search by URL** under **Settings → Search**, then add `http://127.0.0.1:8080/search?q=%s` as a custom engine. URL searches can appear in browser history or proxy logs. Other categories, pagination, and MCP still use POST.

### Rich Results

| Try | What appears |
| --- | --- |
| `calculator`, `6 x 7`, `what is 15% of 20`, `30 is what % of 100` | Calculator |
| `10 km to mi` | Unit converter |
| `timer`, `timer 5 min`, `stopwatch` | Countdown or count-up timer |
| `color picker`, `color #89a1e2` | Color picker |
| `Ada Lovelace` | Article lead and available image when the first result is an English Wikipedia article |
| `hello` | Single-word definition, with **Dictionary** enabled |
| `weather in Oslo` | Forecast and hourly chart, with **Weather** enabled |
| `Oslo` in Maps | Map, with **Map previews** enabled |

Toggle individual widgets under **Settings → Rich Results**. The calculator, converter, timer, and color picker run locally; Dictionary sends single words to the Free Dictionary API, Weather sends places to Open-Meteo and defaults to the location’s temperature unit, with a °C/°F switch. Map previews also load OpenStreetMap in the browser. Dictionary, map previews, and Wikipedia cards do not run on I2P; Wikipedia and Dictionary cards are first-page Web features and are not returned by MCP.

### AI Overview

AI Overview is off by default. In **Settings → AI Overview**, choose:

- **Groq:** Enter a key or set `GROQ_API_KEY`. Uses `openai/gpt-oss-20b`; check your account’s [limits](https://console.groq.com/docs/rate-limits) and [data controls](https://console.groq.com/docs/your-data).
- **Local:** Enter a model name and port (default `11434`) for a streaming OpenAI-compatible server at `127.0.0.1:<port>/v1/chat/completions`. Optional bearer key: `LOCAL_AI_API_KEY`. Local generation times out after 15 seconds and never falls back to Groq.

Only **Request AI Overview** sends the query and up to four short public result excerpts to the selected model. Drafts stream on eligible first-page Direct Web searches. Citation links point to matching excerpts; this is not independent fact-checking. I2P, API/MCP, and later pages never call the model.

## Settings and themes

Open **Settings** from localhost. Under **Providers**, add or remove sources, then drag to reorder or use the arrow buttons. Saved changes take effect immediately except the listen address, which requires a restart. In **Theme**, choose Dark (the default), Light, or System and see changes in the preview before saving. Open **Colors** or **Type and layout** for more options. A local stylesheet (`theme_css`) takes precedence. **Display → Site icons → Favicons** sends public result domains to DuckDuckGo.

See [configuration, I2P, and remote hosting](docs/hosting.md). API keys entered in Settings are write-only in the UI but stored in the local config. Keep that file private.

## Coding assistants

Start PrismSearch, install [uv](https://docs.astral.sh/uv/getting-started/installation/), and run `uv tool install .` from the source folder. Ensure `prismsearch-mcp` is on the client’s `PATH` (use `uv tool update-shell` if needed).

| Client | Commands from the source folder |
| --- | --- |
| Claude Code | `claude plugin marketplace add "$PWD"`, then `claude plugin install prismsearch@prismsearch`; check `/mcp` in a new session. |
| OpenCode | `opencode mcp add --global prismsearch -- prismsearch-mcp`, then `opencode mcp list`. Runtime discovery in 2.4.1 is unverified. |
| Codex | `codex plugin marketplace add "$PWD"`, then `codex plugin add prismsearch@prismsearch`. Alternatively, use `codex mcp add prismsearch -- prismsearch-mcp` without the plugin. |

Ask the client to **search with PrismSearch**. The bridge exposes `web_search(query, limit)` and only connects to loopback. Set `PRISMSEARCH_PORT` if you changed the port.

## Privacy

PrismSearch writes no search history or request log. Identical searches in progress share provider requests. **Settings → Network → Result cache** optionally keeps queries and results in memory for up to 60 seconds (off by default). Direct and I2P searches never share results. It sends queries to the selected providers without forwarding browser cookies, browser user agents, or client IP headers. Those providers still see queries and the server or proxy IP. Result links use your browser’s connection. Keep the instance on localhost unless you have configured a trusted, access-controlled proxy; PrismSearch has no built-in sign-in.

If the page will not open, check [the local health endpoint](http://127.0.0.1:8080/healthz) and the server terminal. If port `8080` is in use, stop the other program or change `bind` in your config without exposing the service publicly.

## Development

- `src/search/`: provider requests, parsing, cooldowns, merging and ranking.
- `src/rich/`: local tools, definitions, weather, Wikipedia cards and AI Overview.
- `src/ui/`: results pages, Settings, themes, icons and previews.
- `src/main.rs` and `src/config.rs`: server routes, startup and configuration.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
```

Report issues with the affected provider, category, and error. Omit private queries and keys. The local test suite is not included in the public checkout.
