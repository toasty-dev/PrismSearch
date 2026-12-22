use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    net::SocketAddr,
    num::NonZeroU16,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use reqwest::{Url, header::HeaderValue};
use serde::{Deserialize, Serialize};

use crate::{
    rich::Tools,
    search::providers::{DEFAULT_PROVIDERS, Provider},
    ui::theme::Theme,
};

#[derive(Deserialize, Serialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaviconMode {
    #[default]
    Local,
    #[serde(rename = "duckduckgo")]
    DuckDuckGo,
}

#[derive(Deserialize, Serialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiOverview {
    #[default]
    Off,
    Groq,
    Local,
}

#[derive(Deserialize, Serialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BrowserSearch {
    #[default]
    PostOnly,
    Url,
}

#[derive(Deserialize, Serialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DictionaryMode {
    #[default]
    Off,
    Free,
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(default, deny_unknown_fields)]
pub struct RichResults {
    pub tools: Tools,
    pub wikipedia: bool,
    pub overview: bool,
}

impl Default for RichResults {
    fn default() -> Self {
        Self {
            tools: Tools::default(),
            wikipedia: true,
            overview: true,
        }
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub bind: SocketAddr,
    pub sources: Vec<Provider>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub provider_limits: BTreeMap<Provider, usize>,
    pub brave_search_api_key: Option<String>,
    pub groq_api_key: Option<String>,
    pub ai_overview: AiOverview,
    pub local_ai_port: NonZeroU16,
    pub local_ai_model: Option<String>,
    pub local_ai_api_key: Option<String>,
    pub theme_css: Option<String>,
    pub visual_theme: Option<Theme>,
    pub i2p_proxy: Option<String>,
    pub require_i2p: bool,
    pub browser_search: BrowserSearch,
    pub result_limit: usize,
    pub timeout_seconds: u64,
    pub cache_seconds: u64,
    pub concurrent_searches: usize,
    pub weather: bool,
    pub dictionary: DictionaryMode,
    pub map_previews: bool,
    pub rich_results: RichResults,
    pub favicon_mode: FaviconMode,
    #[serde(skip)]
    pub custom_css: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 8080)),
            sources: DEFAULT_PROVIDERS.to_vec(),
            provider_limits: BTreeMap::new(),
            brave_search_api_key: None,
            groq_api_key: None,
            ai_overview: AiOverview::Off,
            local_ai_port: NonZeroU16::new(11434).expect("nonzero default local AI port"),
            local_ai_model: None,
            local_ai_api_key: None,
            theme_css: None,
            visual_theme: None,
            i2p_proxy: None,
            require_i2p: false,
            browser_search: BrowserSearch::PostOnly,
            result_limit: 24,
            timeout_seconds: 7,
            cache_seconds: 0,
            concurrent_searches: 2,
            weather: false,
            dictionary: DictionaryMode::Off,
            map_previews: false,
            rich_results: RichResults::default(),
            favicon_mode: FaviconMode::Local,
            custom_css: String::new(),
        }
    }
}

impl Config {
    pub fn default_path() -> io::Result<PathBuf> {
        if cfg!(windows) {
            let base = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| io::Error::other("LOCALAPPDATA must be an absolute path"))?;
            return Ok(base.join("PrismSearch").join("prism.toml"));
        }
        Ok(PathBuf::from("prism.toml"))
    }

    pub fn load(path: Option<&Path>) -> io::Result<Self> {
        let file = path.map_or_else(Self::default_path, |path| Ok(path.to_path_buf()))?;
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) if path.is_none() && error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{}: {error}", file.display()),
                ));
            }
        };
        let mut config = Self::parse(&text)?;
        config.load_css(&file)?;
        Ok(config)
    }

    pub fn load_css(&mut self, file: &Path) -> io::Result<()> {
        self.custom_css.clear();
        if let Some(css) = &self.theme_css {
            let css = file.parent().unwrap_or_else(|| Path::new("")).join(css);
            let css = fs::canonicalize(css)?;
            let metadata = fs::metadata(&css)?;
            // This file is served publicly. Never publish the configuration as CSS.
            let invalid_css = || invalid("theme_css must refer to a separate regular .css file");
            if css.extension().is_none_or(|ext| ext != "css") || !metadata.is_file() {
                return Err(invalid_css());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                if fs::metadata(file).is_ok_and(|config| {
                    (config.dev(), config.ino()) == (metadata.dev(), metadata.ino())
                }) {
                    return Err(invalid_css());
                }
            }
            let mut stylesheet = String::new();
            File::open(css)?
                .take(65_537)
                .read_to_string(&mut stylesheet)?;
            if stylesheet.len() > 65_536 {
                return Err(invalid("theme_css exceeds 64 KiB"));
            }
            #[cfg(not(unix))]
            match File::open(file) {
                Ok(config) => {
                    // Stable Windows Rust does not expose file IDs, so reject identical content as well as aliases.
                    let mut contents = Vec::new();
                    config.take(65_537).read_to_end(&mut contents)?;
                    if contents == stylesheet.as_bytes() {
                        return Err(invalid_css());
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            self.custom_css = stylesheet;
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let text = toml::to_string(self).map_err(io::Error::other)?;
        if cfg!(windows)
            && Self::default_path().is_ok_and(|default| path == default)
            && let Some(parent) = path.parent()
        {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension(format!(
            "toml.{}.{}.tmp",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        let result = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }

    pub fn parse(text: &str) -> io::Result<Self> {
        let invalid_toml = |error: toml::de::Error| {
            invalid(&format!(
                "Invalid configuration TOML at byte {}",
                error.span().map_or(0, |span| span.start)
            ))
        };
        let mut values: toml::Table = toml::from_str(text).map_err(invalid_toml)?;
        for retired in [
            "marginalia_api_key",
            "yacy_port",
            "merriam_webster_api_key",
            "theme",
        ] {
            values.remove(retired);
        }
        if let Some(toml::Value::Array(sources)) = values.get_mut("sources") {
            let had_sources = !sources.is_empty();
            sources.retain(|source| !matches!(source.as_str(), Some("marginalia" | "yacy")));
            if had_sources && sources.is_empty() {
                return Err(invalid(
                    "No configured search providers remain. Choose a supported source in the configuration.",
                ));
            }
        }
        let config: Self = values.try_into().map_err(invalid_toml)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> io::Result<()> {
        if self
            .visual_theme
            .as_ref()
            .is_some_and(|theme| !theme.valid())
        {
            return Err(invalid("Invalid visual_theme colors or dimensions."));
        }
        if self
            .brave_search_api_key
            .as_deref()
            .is_some_and(|key| api_key_header(key).is_none())
        {
            return Err(invalid("Invalid Brave Search API key format."));
        }
        if self
            .groq_api_key
            .as_deref()
            .is_some_and(|key| api_key_header(key).is_none())
        {
            return Err(invalid("Invalid Groq API key format."));
        }
        if self
            .local_ai_api_key
            .as_deref()
            .is_some_and(|key| api_key_header(key).is_none())
        {
            return Err(invalid("Invalid local AI API key format."));
        }
        if self.local_ai_model.as_deref().is_some_and(|model| {
            model.trim().is_empty()
                || model.chars().count() > 128
                || model.chars().any(char::is_control)
        }) || (self.ai_overview == AiOverview::Local && self.local_ai_model.is_none())
        {
            return Err(invalid(
                "Local AI Overview needs a model name of 1–128 characters.",
            ));
        }
        if self.sources.is_empty()
            || self
                .sources
                .iter()
                .enumerate()
                .any(|(index, source)| self.sources[..index].contains(source))
        {
            return Err(invalid(
                "sources must contain at least one provider and no duplicates",
            ));
        }
        if self
            .provider_limits
            .values()
            .any(|count| !(1..=40).contains(count))
        {
            return Err(invalid("provider_limits must be 1–40"));
        }
        if self.cache_seconds > 60 {
            return Err(invalid("cache_seconds must be 0–60"));
        }
        if !(1..=40).contains(&self.result_limit)
            || !(1..=60).contains(&self.timeout_seconds)
            || !(1..=16).contains(&self.concurrent_searches)
        {
            return Err(invalid(
                "result_limit must be 1–40, timeout_seconds 1–60, and concurrent_searches 1–16",
            ));
        }
        if let Some(proxy) = &self.i2p_proxy {
            let proxy = Url::parse(proxy).map_err(|_| invalid("invalid i2p_proxy URL"))?;
            if !matches!(proxy.scheme(), "http" | "https")
                || !proxy.has_host()
                || proxy.path() != "/"
                || proxy.query().is_some()
                || proxy.fragment().is_some()
                || !proxy.username().is_empty()
                || proxy.password().is_some()
            {
                return Err(invalid(
                    "i2p_proxy must be an HTTP proxy URL with no credentials, path, query, or fragment",
                ));
            }
        } else if self.require_i2p {
            return Err(invalid("require_i2p needs i2p_proxy"));
        }
        Ok(())
    }
}

pub fn api_key_header(key: &str) -> Option<HeaderValue> {
    if key.is_empty() || key.len() > 512 || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return None;
    }
    let mut header = HeaderValue::from_str(key).ok()?;
    header.set_sensitive(true);
    Some(header)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../tests/rust/config.rs");
}
