# Configuration and hosting

Start with the [setup guide](../README.md). You can run without a config file; the first Settings save creates it. To start with an explicit file, copy [`examples/default.toml`](../examples/default.toml) to a private location and pass its path to the executable.

## Configuration reference

| Key | Default | Purpose |
| --- | --- | --- |
| `bind` | `"127.0.0.1:8080"` | Local IP and port to listen on. |
| `sources` | DuckDuckGo, Bing, Startpage, Yahoo | Enabled providers, in preference order for equal scores. Prism merges and reranks results from all responding providers that support the category. |
| `favicon_mode` | `"local"` | `"duckduckgo"` opts into remote favicons; `"local"` uses no network for icons. |
| `visual_theme` | Unset | Theme saved by the visual editor. |
| `theme_css` | Unset | Local `.css` file loaded after the visual theme; relative paths resolve beside the config. |
| `browser_search` | `"post_only"` | Set `"url"` to allow `/search?q=%s` for browser address bars. |
| `result_limit` | `24` | Merged results per search (1–40). |
| `provider_limits` | Provider defaults | Optional Web results per provider per page, such as `provider_limits = { bing = 10, duckduckgo = 5, startpage = 2 }`. Counts must be 1–40 and are capped by the provider. `result_limit` still caps the merged page. |
| `timeout_seconds` | `7` | Deadline per upstream request (1–60 seconds). |
| `cache_seconds` | `0` | Off by default. Set 1–60 to reuse up to 64 nonempty provider responses in memory across users of this instance. Entries match the provider, route, exact query, category, page and limit. Saving Settings clears the cache. |
| `concurrent_searches` | `2` | Active searches per process (1–16); excess searches get a busy response instead of queuing. |
| `i2p_proxy` | Unset | HTTP(S) proxy URL for the I2P route. |
| `require_i2p` | `false` | Force all upstream requests through the configured proxy. |
| `weather` | `false` | Enable weather Rich Results for named places using Open-Meteo. |
| `dictionary` | `"off"` | Set `"free"` to enable definitions for single words using the Free Dictionary API, Direct only. |
| `rich_results` | Local tools, Wikipedia, and the AI Overview button enabled | Disable individual widgets in **Settings → Rich Results**, or set `rich_results.wikipedia`, `rich_results.overview`, or a key under `rich_results.tools` (`calculator`, `conversion`, `timer`, `color`) to `false`. The AI Overview button still needs a configured model. |
| `map_previews` | `false` | Enable interactive place previews using Open-Meteo and OpenStreetMap, Direct only. |

## Search over I2P

Use an I2P HTTP proxy and a clearnet outproxy that supports HTTPS CONNECT:

```toml
i2p_proxy = "http://127.0.0.1:4444"
require_i2p = true
```

Leave `require_i2p` off to choose Direct or I2P per search. I2P searches never fall back to Direct and do not change the route your browser uses for result links.

## Provider requests

Overlapping identical provider searches share a single fetch, even with caching off. Each provider has a separate rolling one-second budget on each route: one search for Brave, two for Google, Startpage and Yahoo, and four for the others. A search can involve multiple HTTP requests, such as loading a form before submitting it. Over-budget providers are skipped, not queued.

Rate limits and access denials pause a provider for 60 seconds, and challenges for 120 seconds. Repeated blocks double the pause up to 15 minutes. Prism honors longer `Retry-After` values on HTTP 429 or 503. There are no automatic retries.

## Remote access

PrismSearch has no accounts or built-in inbound TLS. Keep it on loopback, or use a trusted TLS reverse proxy with access control and request limits. Preserve the public `Host`, avoid logging request bodies, and never expose `/settings` through a public proxy. Use localhost or an SSH tunnel to manage settings. Keep configs containing credentials private; the app saves with mode `600` on Unix and uses the user’s local profile by default on Windows.

## Run at login with systemd

On a systemd-based Linux distribution, stop the foreground server first. Save Settings once or copy `examples/default.toml` to `prism.toml` if you have no config yet. If you downloaded the prebuilt binary, use its path instead of `target/release/prism-search` below. From the repository root, install the binary, config, and user service:

```sh
install -D -m 755 target/release/prism-search "$HOME/.local/bin/prism-search"
config_dir="$HOME/.config/prism-search"
install -d -m 700 "$config_dir"
[ -e "$config_dir/config.toml" ] || install -m 600 prism.toml "$config_dir/config.toml"
install -D -m 644 examples/prism-search.service "$HOME/.config/systemd/user/prism-search.service"
systemctl --user daemon-reload
systemctl --user enable --now prism-search.service
```

Check it with `systemctl --user status prism-search.service`. To stop it and disable startup at login, run `systemctl --user disable --now prism-search.service`.

## Run at boot with OpenRC or runit

Stop the foreground server first. Save Settings once or copy `examples/default.toml` to `prism.toml` if needed. From the repository root, create a dedicated service account. On Alpine, use `doas` instead of `sudo` if that is how you run administrative commands. Run the account commands only on the first install.

**Alpine Linux:**

```sh
sudo addgroup -S prism-search
sudo adduser -S -D -H -s /bin/false -G prism-search prism-search
```

**Distributions with `useradd`, including Void:**

```sh
sudo useradd --system --user-group --no-create-home --shell /bin/false prism-search
```

Install the binary and configuration. The service account needs to own the config directory so Settings can save changes. If your configuration uses a custom CSS file, put it where the service account can read it and update `theme_css` for the new location.

```sh
sudo install -D -m 755 target/release/prism-search /usr/local/bin/prism-search
sudo install -d -m 700 -o prism-search -g prism-search /etc/prism-search
sudo test -e /etc/prism-search/config.toml || \
  sudo install -m 600 -o prism-search -g prism-search prism.toml /etc/prism-search/config.toml
```

**OpenRC:** Install the [OpenRC service](../examples/prism-search.openrc) and add it to the default runlevel:

```sh
sudo install -m 755 examples/prism-search.openrc /etc/init.d/prism-search
sudo rc-update add prism-search default
sudo rc-service prism-search start
sudo rc-service prism-search status
```

To stop it and disable startup, run `sudo rc-service prism-search stop` and `sudo rc-update del prism-search default`.

**runit on Void Linux:** Install the [runit service](../examples/prism-search.runit) and enable it in the current runsvdir:

```sh
sudo install -D -m 755 examples/prism-search.runit /etc/sv/prism-search/run
sudo ln -s /etc/sv/prism-search /var/service/prism-search
sudo sv status prism-search
```

To stop it and disable startup, run `sudo sv down prism-search` and `sudo unlink /var/service/prism-search`.

With either service, open [PrismSearch](http://127.0.0.1:8080) once it is running. Both examples keep the app unprivileged and preserve the localhost bind from the default config.
