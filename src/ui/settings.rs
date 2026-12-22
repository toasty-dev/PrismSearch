use std::{
    fmt::Write as _,
    net::{IpAddr, SocketAddr},
    num::NonZeroU16,
    sync::Arc,
};

use axum::{
    Form,
    extract::{ConnectInfo, State, rejection::FormRejection},
    http::{HeaderMap, StatusCode, header, uri::Authority},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;

use super::{icon::Icon, theme::Theme, view::escape};
use crate::{
    Server, build_app,
    config::{AiOverview, BrowserSearch, Config, DictionaryMode, FaviconMode, RichResults},
    same_site,
    search::providers::{ALL, Provider},
};

#[derive(Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum KeyAction {
    #[default]
    Keep,
    Remove,
}

impl KeyAction {
    fn apply(
        self,
        input: Option<String>,
        saved: Option<String>,
    ) -> Result<Option<String>, &'static str> {
        match self {
            Self::Keep => Ok(input.or(saved)),
            Self::Remove if input.is_none() => Ok(None),
            Self::Remove => {
                Err("Enter a new key or remove the saved key for a provider, not both.")
            }
        }
    }
}

#[derive(Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Toggle {
    #[default]
    Off,
    On,
}

impl Toggle {
    const fn enabled(&self) -> bool {
        matches!(self, Self::On)
    }
}

#[derive(Deserialize)]
pub struct SettingsForm {
    bind: SocketAddr,
    source_1: String,
    source_2: String,
    source_3: String,
    source_4: String,
    #[serde(default)]
    source_5: String,
    #[serde(default)]
    source_6: String,
    #[serde(default)]
    source_7: String,
    limit_google: Option<String>,
    limit_duckduckgo: Option<String>,
    limit_bing: Option<String>,
    limit_startpage: Option<String>,
    limit_yahoo: Option<String>,
    limit_brave: Option<String>,
    limit_wikipedia: Option<String>,
    #[serde(default)]
    brave_search_api_key: String,
    #[serde(default)]
    brave_key_action: KeyAction,
    #[serde(default)]
    groq_api_key: String,
    #[serde(default)]
    groq_key_action: KeyAction,
    ai_overview: Option<AiOverview>,
    local_ai_port: Option<NonZeroU16>,
    local_ai_model: Option<String>,
    #[serde(default)]
    local_ai_api_key: String,
    #[serde(default)]
    local_ai_key_action: KeyAction,
    theme_css: String,
    theme: Option<String>,
    i2p_proxy: String,
    #[serde(default)]
    require_i2p: bool,
    browser_search: Option<BrowserSearch>,
    result_limit: usize,
    timeout_seconds: u64,
    cache_seconds: Option<u64>,
    concurrent_searches: usize,
    #[serde(default)]
    weather: bool,
    #[serde(default)]
    dictionary: DictionaryMode,
    #[serde(default)]
    map_previews: bool,
    rich_controls: Option<Toggle>,
    #[serde(default)]
    rich_calculator: Toggle,
    #[serde(default)]
    rich_conversion: Toggle,
    #[serde(default)]
    rich_timer: Toggle,
    #[serde(default)]
    rich_color: Toggle,
    #[serde(default)]
    rich_wikipedia: Toggle,
    #[serde(default)]
    rich_overview: Toggle,
    #[serde(default)]
    favicon_mode: FaviconMode,
}

impl SettingsForm {
    fn into_config(self, current: &Config) -> Result<Config, &'static str> {
        let sources = [
            self.source_1,
            self.source_2,
            self.source_3,
            self.source_4,
            self.source_5,
            self.source_6,
            self.source_7,
        ]
        .into_iter()
        .filter(|source| !source.is_empty())
        .map(|source| {
            ALL.into_iter()
                .find(|provider| provider.id() == source.trim())
                .ok_or("Unknown search source.")
        })
        .collect::<Result<Vec<_>, _>>()?;
        let mut provider_limits = current.provider_limits.clone();
        for (provider, value) in [
            (Provider::DuckDuckGo, self.limit_duckduckgo),
            (Provider::Bing, self.limit_bing),
            (Provider::Startpage, self.limit_startpage),
            (Provider::Yahoo, self.limit_yahoo),
            (Provider::Google, self.limit_google),
            (Provider::Brave, self.limit_brave),
            (Provider::Wikipedia, self.limit_wikipedia),
        ] {
            let Some(value) = value else { continue };
            if value.is_empty() {
                provider_limits.remove(&provider);
            } else {
                let count = value
                    .parse::<usize>()
                    .ok()
                    .filter(|count| (1..=40).contains(count))
                    .ok_or("Enter a Web result limit from 1 to 40, or leave it blank.")?;
                provider_limits.insert(provider, count);
            }
        }
        let optional = |value: String| (!value.trim().is_empty()).then(|| value.trim().to_owned());
        let theme = match self.theme.as_deref() {
            Some("") => None,
            Some(value) => {
                let theme: Theme = serde_json::from_str(value).map_err(|_| "Invalid theme.")?;
                if !theme.valid() {
                    return Err("Check the theme colors and size limits.");
                }
                Some(theme)
            }
            None => current.visual_theme.clone(),
        };
        Ok(Config {
            bind: self.bind,
            sources,
            provider_limits,
            brave_search_api_key: self.brave_key_action.apply(
                optional(self.brave_search_api_key),
                current.brave_search_api_key.clone(),
            )?,
            groq_api_key: self
                .groq_key_action
                .apply(optional(self.groq_api_key), current.groq_api_key.clone())?,
            ai_overview: self.ai_overview.unwrap_or(current.ai_overview),
            local_ai_port: self.local_ai_port.unwrap_or(current.local_ai_port),
            local_ai_model: self
                .local_ai_model
                .map_or_else(|| current.local_ai_model.clone(), optional),
            local_ai_api_key: self.local_ai_key_action.apply(
                optional(self.local_ai_api_key),
                current.local_ai_api_key.clone(),
            )?,
            theme_css: optional(self.theme_css),
            visual_theme: theme,
            i2p_proxy: optional(self.i2p_proxy),
            require_i2p: self.require_i2p,
            browser_search: self.browser_search.unwrap_or(current.browser_search),
            result_limit: self.result_limit,
            timeout_seconds: self.timeout_seconds,
            cache_seconds: self.cache_seconds.unwrap_or(current.cache_seconds),
            concurrent_searches: self.concurrent_searches,
            weather: self.weather,
            dictionary: self.dictionary,
            map_previews: self.map_previews,
            rich_results: if self.rich_controls == Some(Toggle::On) {
                RichResults {
                    tools: crate::rich::Tools {
                        calculator: self.rich_calculator.enabled(),
                        conversion: self.rich_conversion.enabled(),
                        timer: self.rich_timer.enabled(),
                        color: self.rich_color.enabled(),
                    },
                    wikipedia: self.rich_wikipedia.enabled(),
                    overview: self.rich_overview.enabled(),
                }
            } else {
                current.rich_results
            },
            favicon_mode: self.favicon_mode,
            custom_css: String::new(),
        })
    }
}

pub async fn show(
    State(server): State<Arc<Server>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !local_request(peer, &headers) {
        return local_only();
    }
    let app = server.app.read().await;
    render(StatusCode::OK, Some(&app.config), None)
}

pub async fn save(
    State(server): State<Arc<Server>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    form: Result<Form<SettingsForm>, FormRejection>,
) -> Response {
    if !local_request(peer, &headers) {
        return local_only();
    }
    if !same_site(&headers)
        || (!headers.contains_key(header::ORIGIN)
            && headers
                .get("sec-fetch-site")
                .is_none_or(|site| site != "same-origin"))
    {
        return render(
            StatusCode::FORBIDDEN,
            None,
            Some("Settings can only be saved from this site."),
        );
    }
    let mut current = server.app.write().await;
    let error = |message: &str| {
        render(
            StatusCode::BAD_REQUEST,
            Some(&current.config),
            Some(message),
        )
    };
    let Ok(Form(form)) = form else {
        return error("Invalid settings. Check the listen address and numeric fields.");
    };
    let mut config = match form.into_config(&current.config) {
        Ok(config) => config,
        Err(message) => return error(message),
    };
    if let Err(err) = config.validate() {
        return error(&err.to_string());
    }
    if config.load_css(&server.config_path).is_err() {
        return error("The stylesheet must be a readable CSS file of at most 64 KiB.");
    }
    let Ok(app) = build_app(config) else {
        return error("Could not configure the search clients.");
    };
    if app.config.rich_results.overview
        && app.config.ai_overview == AiOverview::Groq
        && app.overview.is_none()
    {
        return error("Add a Groq API key before enabling AI Overview.");
    }
    if app.config.save(&server.config_path).is_err() {
        return error("Could not save the configuration file. Running settings are unchanged.");
    }
    let message = if server.bind == app.config.bind {
        "Settings saved."
    } else {
        "Settings saved. Restart PrismSearch to change the listen address."
    };
    *current = Arc::new(app);
    render(StatusCode::OK, Some(&current.config), Some(message))
}

fn local_request(peer: SocketAddr, headers: &HeaderMap) -> bool {
    peer.ip().to_canonical().is_loopback()
        && !["forwarded", "x-forwarded-for", "x-forwarded-host"]
            .iter()
            .any(|name| headers.contains_key(*name))
        && headers
            .get(header::HOST)
            .and_then(|host| host.to_str().ok())
            .and_then(|host| host.parse::<Authority>().ok())
            .is_some_and(|authority| {
                let host = authority.host();
                host.eq_ignore_ascii_case("localhost")
                    || host
                        .trim_matches(['[', ']'])
                        .parse::<IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
            })
}

fn local_only() -> Response {
    render(
        StatusCode::FORBIDDEN,
        None,
        Some("Settings are only available over localhost."),
    )
}

fn provider_controls(config: &Config) -> String {
    let mut html = String::from(
        r#"<section id="providers" class="settings-section"><h2>Providers</h2><p>Choose which sites to search. Higher priority breaks ties. Web result limits apply per page; blank uses the default.</p><fieldset class="settings-group"><legend>Search order</legend><div data-provider-fallback>"#,
    );
    for index in 0..ALL.len() {
        let slot = index + 1;
        let _ = write!(
            html,
            r#"<label>Priority {slot}<select name="source_{slot}" title="Provider at priority {slot}"><option value="">Off</option>"#
        );
        for provider in ALL {
            let selected = if config.sources.get(index) == Some(&provider) {
                " selected"
            } else {
                ""
            };
            let _ = write!(
                html,
                r#"<option value="{}"{selected}>{}</option>"#,
                provider.id(),
                provider.label()
            );
        }
        html.push_str("</select></label>");
    }
    html.push_str("</div><div data-provider-limit-pool>");
    for provider in ALL {
        let value = config
            .provider_limits
            .get(&provider)
            .map_or_else(String::new, usize::to_string);
        let _ = write!(
            html,
            r#"<label data-provider-limit="{}"><span class="provider-limit-name">{} Web results</span><input type="number" name="limit_{}" min="1" max="40" placeholder="Auto" value="{value}"></label>"#,
            provider.id(),
            provider.label(),
            provider.id()
        );
    }
    let _ = write!(
        html,
        r#"</div><div data-provider-editor hidden><ol class="provider-order" data-provider-list></ol>
<div class="provider-add"><label>Add a provider<select data-provider-available></select></label><button class="settings-secondary" type="button" data-provider-add>{}Add</button></div>
<p class="sr-only" role="status" data-provider-status></p>
<template data-provider-template><li class="provider-row"><span class="provider-grip" draggable="true" aria-hidden="true" title="Drag to reorder">{}</span><span data-provider-name></span><div class="provider-actions"><button type="button" data-provider-action="up" title="Move up">{}</button><button type="button" data-provider-action="down" title="Move down">{}</button><button type="button" data-provider-action="remove" title="Remove">{}</button></div></li></template></div></fieldset>"#,
        Icon::Add,
        Icon::Grip,
        Icon::Up,
        Icon::Down,
        Icon::Trash
    );
    key_controls(
        &mut html,
        "Brave Search",
        "brave_search_api_key",
        "brave_key_action",
        config.brave_search_api_key.is_some(),
        "No key is saved here. Brave can also use a key from the service environment.",
    );
    html.push_str("</section>");
    html
}

fn key_controls(
    html: &mut String,
    label: &str,
    field: &str,
    action: &str,
    is_saved: bool,
    fallback: &str,
) {
    let _ = write!(
        html,
        r#"<fieldset class="settings-group"><legend>{label}</legend><div><label>API key<input type="password" name="{field}" maxlength="512" autocomplete="new-password" spellcheck="false"></label>"#
    );
    if is_saved {
        let _ = write!(
            html,
            r#"<label><input type="checkbox" name="{action}" value="remove"> Remove saved key</label></div><p>A key is saved. Leave the field blank to keep it.</p>"#
        );
    } else {
        let _ = write!(html, "</div><p>{fallback}</p>");
    }
    html.push_str("</fieldset>");
}

fn overview_controls(config: &Config) -> String {
    let selected = |provider| {
        if config.ai_overview == provider {
            " selected"
        } else {
            ""
        }
    };
    let mut html = format!(
        r#"<fieldset class="settings-group"><legend>AI Overview</legend><div><label>Overview provider <select name="ai_overview"><option value="off"{}>Off</option><option value="groq"{}>Groq (use a free-plan key)</option><option value="local"{}>Local (OpenAI-compatible)</option></select></label></div><p>When you select Request AI Overview, Groq receives the query and selected public excerpts, or Local sends them to your model server on this machine. Neither mode runs on I2P searches.</p></fieldset>"#,
        selected(AiOverview::Off),
        selected(AiOverview::Groq),
        selected(AiOverview::Local)
    );
    key_controls(
        &mut html,
        "Groq",
        "groq_api_key",
        "groq_key_action",
        config.groq_api_key.is_some(),
        "Requires a Groq API key. You can also set GROQ_API_KEY in the service environment.",
    );
    let _ = write!(
        html,
        r#"<fieldset class="settings-group"><legend>Local model server</legend><div><label>Local API port<input type="number" name="local_ai_port" min="1" max="65535" value="{}" required></label><label>Model name<input name="local_ai_model" maxlength="128" spellcheck="false" value="{}"></label></div><p>The server must accept OpenAI-compatible chat requests at <code>127.0.0.1:{}/v1/chat/completions</code>.</p></fieldset>"#,
        config.local_ai_port,
        escape(config.local_ai_model.as_deref().unwrap_or_default()),
        config.local_ai_port
    );
    key_controls(
        &mut html,
        "Local model authentication",
        "local_ai_api_key",
        "local_ai_key_action",
        config.local_ai_api_key.is_some(),
        "Optional. Leave blank if your local server does not require a bearer key.",
    );
    html
}

fn rich_controls(config: &Config) -> String {
    let tools = config.rich_results.tools;
    let mut html = String::from(
        r#"<section id="rich-results" class="settings-section"><h2>Rich Results</h2><input type="hidden" name="rich_controls" value="on"><fieldset class="settings-group"><legend class="sr-only">Enabled Rich Results</legend><div>"#,
    );
    for (name, value, label, enabled) in [
        ("rich_calculator", "on", "Calculator", tools.calculator),
        ("rich_conversion", "on", "Unit conversion", tools.conversion),
        ("rich_timer", "on", "Timer and stopwatch", tools.timer),
        ("rich_color", "on", "Color picker", tools.color),
        ("weather", "true", "Weather", config.weather),
        (
            "dictionary",
            "free",
            "Dictionary",
            config.dictionary == DictionaryMode::Free,
        ),
        (
            "rich_wikipedia",
            "on",
            "Wikipedia",
            config.rich_results.wikipedia,
        ),
        ("map_previews", "true", "Map previews", config.map_previews),
        (
            "rich_overview",
            "on",
            "AI Overview",
            config.rich_results.overview,
        ),
    ] {
        let checked = if enabled { " checked" } else { "" };
        let _ = write!(
            html,
            r#"<label><input type="checkbox" name="{name}" value="{value}"{checked}> {label}</label>"#
        );
    }
    html.push_str("</div></fieldset><p>APIs: Open-Meteo, OpenStreetMap, Free Dictionary API, Wikimedia, and your AI Overview provider.</p></section>");
    html
}

fn theme_controls(config: &Config) -> String {
    let defaults = serde_json::to_string(&Theme::default()).unwrap_or_default();
    let theme = config
        .visual_theme
        .as_ref()
        .and_then(|theme| serde_json::to_string(theme).ok())
        .unwrap_or_default();
    let mut html = format!(
        r#"<section id="theme" class="settings-section"><h2>Theme</h2><p>Set your colors and layout without writing CSS.</p>
<input type="hidden" name="theme" value="{}" data-theme-default="{}">
<noscript><p>The visual editor needs JavaScript. Your saved theme still applies.</p></noscript>
<div class="theme-editor" hidden><div class="theme-top">
<label>Appearance<select data-theme-key="mode"><option value="dark">Dark</option><option value="light">Light</option><option value="system">System</option></select></label>
<button class="settings-secondary" type="button" data-theme-reset>Restore defaults</button></div>
<div class="theme-preview" data-theme-preview><p class="theme-preview-label">Preview</p><div><p class="theme-preview-field">Search the web</p><span class="theme-preview-button">Search</span></div><p class="theme-preview-link">Example search result</p><p class="theme-preview-muted">Preview of text, links, and controls.</p></div>
<details class="settings-advanced"><summary>Colors <small>Customize the light and dark palettes</small></summary><div class="theme-palette"><label>Palette<select data-theme-palette><option value="dark">Dark</option><option value="light">Light</option></select></label><p>Use contrasting colors to keep text readable.</p></div><div class="theme-colors">"#,
        escape(&theme),
        escape(&defaults)
    );
    for (key, label, help) in [
        ("background", "Page", "Main page background"),
        ("surface", "Fields", "Search fields and cards"),
        ("surface_soft", "Highlights", "Soft panels and hover states"),
        ("border", "Borders", "Edges of fields and cards"),
        ("text", "Text", "Main text on pages and fields"),
        ("muted", "Muted text", "Descriptions and secondary text"),
        ("accent", "Accent", "Links, buttons, and focus outlines"),
        (
            "accent_text",
            "Button text",
            "Text on accent-colored buttons",
        ),
    ] {
        let _ = write!(
            html,
            r#"<label>{label}<input type="color" data-theme-color="{key}" title="{help}"></label>"#
        );
    }
    let _ = write!(
        html,
        r#"</div></details><details class="settings-advanced"><summary>Type and layout <small>Fonts, text size, and spacing</small></summary><div class="theme-types">
<label>Font<select data-theme-key="font"><option value="system">System</option><option value="serif">Serif</option><option value="mono">Monospace</option></select></label>
<label>Text size (px)<input type="number" min="14" max="22" step="1" required data-theme-key="text_size"></label>
<label>Corner radius (px)<input type="number" min="0" max="32" step="1" required data-theme-key="radius"></label>
<label>Search width (rem)<input type="number" min="36" max="80" step="1" required data-theme-key="width" title="Maximum width of the search bar and Web results"></label>
</div></details></div>
<details class="settings-advanced"><summary>Custom CSS <small>Advanced overrides</small></summary><label>Stylesheet path<input name="theme_css" value="{}" spellcheck="false" title="Local CSS file; overrides the visual theme"></label><p>Optional local CSS file. Its rules take precedence over the visual theme.</p></details></section>"#,
        escape(config.theme_css.as_deref().unwrap_or_default())
    );
    html
}

fn render(status: StatusCode, config: Option<&Config>, notice: Option<&str>) -> Response {
    let mut html = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Settings · PrismSearch</title><link rel="icon" href="/prism.svg"><link rel="stylesheet" href="/style.css"><script src="/settings.js" defer></script></head><body><header class="site-header"><a class="wordmark" href="/"><img src="/prism.svg" width="24" height="24" alt=""><span>PrismSearch</span></a><a class="settings-link" href="/">{}Back to search</a></header><main class="container settings-page"><div class="settings-heading"><h1>Settings</h1><p>Personalize search on this instance.</p></div>"#,
        Icon::Back
    );
    if let Some(notice) = notice {
        let _ = write!(
            html,
            r#"<p class="notice" role="status">{}</p>"#,
            escape(notice)
        );
    }
    if let Some(config) = config {
        let selected_icon = |mode| {
            if config.favicon_mode == mode {
                " selected"
            } else {
                ""
            }
        };
        let url_search = config.browser_search == BrowserSearch::Url;
        let checked = |enabled| if enabled { " checked" } else { "" };
        let _ = write!(
            html,
            r##"<form class="settings-form" action="/settings" method="post"><nav class="settings-nav" aria-label="Settings sections"><p>On this page</p><a href="#providers">{}Providers</a><a href="#behavior">{}Search</a><a href="#rich-results">{}Rich Results</a><a href="#appearance">{}Display</a><a href="#theme">{}Theme</a><a href="#overview">{}AI Overview</a><a href="#network">{}Network</a></nav><div class="settings-content">{}
<section id="behavior" class="settings-section"><h2>Search</h2><fieldset class="settings-group"><legend>Results</legend><div>
<label>Search by URL <select name="browser_search" aria-describedby="browser-search-note" title="Enable the address-bar search template"><option value="post_only"{}>Off</option><option value="url"{}>On</option></select></label>
<label>Results per page <input type="number" name="result_limit" min="1" max="40" required value="{}" title="Number of merged results on each page"></label></div><p id="browser-search-note">Uses <code>/search?q=%s</code>. Queries may appear in browser history or proxy logs.</p></fieldset>
</section>
{}
<section id="appearance" class="settings-section"><h2>Display</h2><p>Choose what appears beside Web results.</p><fieldset class="settings-group"><legend>Site icons</legend><div>
<label>Icon style <select name="favicon_mode" title="Use initials or fetch site favicons"><option value="local"{}>Initials</option><option value="duckduckgo"{}>Favicons</option></select></label></div><p>Favicons send public result domains to DuckDuckGo.</p></fieldset></section>
{}
<section id="overview" class="settings-section"><h2>AI Overview</h2><p>Choose a model for summaries you request.</p>{}</section>
<section id="network" class="settings-section"><h2>Network</h2><p>Manage connections and limits.</p><fieldset class="settings-group"><legend>Connections</legend><div>
<label>Listen address <input name="bind" required value="{}" spellcheck="false" title="Address and port; changes require a restart"></label>
<label>I2P proxy <input type="url" name="i2p_proxy" value="{}" spellcheck="false" title="HTTP or HTTPS address of your I2P proxy"></label>
<label>Timeout (seconds) <input type="number" name="timeout_seconds" min="1" max="60" required value="{}" title="Time limit for each provider request"></label>
<label>Result cache (seconds) <input type="number" name="cache_seconds" min="0" max="60" required value="{}" aria-describedby="cache-note"></label>
<label>Parallel searches <input type="number" name="concurrent_searches" min="1" max="16" required value="{}" title="Maximum number of active searches"></label>
<label><input type="checkbox" name="require_i2p" value="true"{}> <span title="Never send searches over the Direct route">Require I2P</span></label></div><p id="cache-note">0 turns caching off. Otherwise, queries and provider results stay in memory for up to 60 seconds, shared by searches on the same route.</p></fieldset></section>
<div class="settings-actions"><button type="submit">Save settings</button><span>Applies to this instance.</span></div></div></form>"##,
            Icon::Layers,
            Icon::Search,
            Icon::Calculator,
            Icon::Display,
            Icon::Palette,
            Icon::Sparkles,
            Icon::Network,
            provider_controls(config),
            if url_search { "" } else { " selected" },
            if url_search { " selected" } else { "" },
            config.result_limit,
            rich_controls(config),
            selected_icon(FaviconMode::Local),
            selected_icon(FaviconMode::DuckDuckGo),
            theme_controls(config),
            overview_controls(config),
            config.bind,
            escape(config.i2p_proxy.as_deref().unwrap_or_default()),
            config.timeout_seconds,
            config.cache_seconds,
            config.concurrent_searches,
            checked(config.require_i2p)
        );
    }
    html.push_str("</main></body></html>");
    (status, Html(html)).into_response()
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/settings.rs");
}
