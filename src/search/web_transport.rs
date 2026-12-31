use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use reqwest::{
    Client, Url,
    header::{self, HeaderMap},
};
use scraper::{Html, Selector};
use sha2::{Digest, Sha256};

use super::{Provider, browser_headers, cooldown::via_i2p, read_response};

struct SessionCookie {
    value: String,
    expires: Option<Instant>,
}

type CookieJar = HashMap<String, SessionCookie>;

// In-memory only, and provider-scoped: only the cookies each site needs to pass its own
// challenge are kept, so tracking identifiers and persistent profiles never accumulate.
// Direct and I2P sessions stay apart, so a provider cannot link the two routes.
static SESSION_COOKIES: LazyLock<Mutex<HashMap<(Provider, bool), CookieJar>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

const TOKEN_LIFETIME: Duration = Duration::from_mins(10);
// Startpage redirects away once a token has served about ten searches.
const TOKEN_USES: u8 = 8;

struct Token {
    value: String,
    expires: Instant,
    uses: u8,
}

// Startpage's form token per route. Reusing it saves loading the homepage for every search.
static STARTPAGE_TOKENS: Mutex<[Option<Token>; 2]> = Mutex::new([None, None]);

fn take_token() -> Option<String> {
    STARTPAGE_TOKENS.lock().expect("token lock")[usize::from(via_i2p())]
        .as_mut()
        .filter(|token| token.uses < TOKEN_USES && Instant::now() < token.expires)
        .map(|token| {
            token.uses += 1;
            token.value.clone()
        })
}

fn save_token(token: Option<&str>) {
    STARTPAGE_TOKENS.lock().expect("token lock")[usize::from(via_i2p())] =
        token.map(|value| Token {
            value: value.to_owned(),
            expires: Instant::now() + TOKEN_LIFETIME,
            uses: 1,
        });
}

fn cookie_allowed(provider: Provider, name: &str) -> bool {
    match provider {
        Provider::Startpage => matches!(
            name,
            "spchal-cookie-verification" | "spchal-auth" | "sp_pow"
        ),
        Provider::Yahoo => name == "YBV",
        _ => false,
    }
}

fn store_cookies(provider: Provider, headers: &HeaderMap) {
    let mut sessions = SESSION_COOKIES.lock().expect("cookie store lock");
    for value in headers.get_all(header::SET_COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        let Some((name, cookie_value)) =
            raw.split(';').next().and_then(|pair| pair.split_once('='))
        else {
            continue;
        };
        let name = name.trim();
        if !cookie_allowed(provider, name) {
            continue;
        }
        let mut max_age = None;
        let mut removed = false;
        for part in raw.split(';').skip(1) {
            let part = part.trim();
            if let Some(seconds) = part.strip_prefix("Max-Age=") {
                match seconds.trim().parse::<i64>() {
                    Ok(seconds) if seconds <= 0 => removed = true,
                    Ok(seconds) => max_age = Some(Duration::from_secs(seconds.unsigned_abs())),
                    Err(_) => {}
                }
            }
        }
        let jar = sessions.entry((provider, via_i2p())).or_default();
        if removed {
            jar.remove(name);
        } else {
            jar.insert(
                name.to_owned(),
                SessionCookie {
                    value: cookie_value.trim().to_owned(),
                    expires: max_age.map(|age| Instant::now() + age),
                },
            );
        }
    }
    drop(sessions);
}

fn cookie_header(provider: Provider) -> Option<header::HeaderValue> {
    let list = {
        let mut sessions = SESSION_COOKIES.lock().expect("cookie store lock");
        let jar = sessions.get_mut(&(provider, via_i2p()))?;
        let now = Instant::now();
        jar.retain(|_, cookie| cookie.expires.is_none_or(|expires| now < expires));
        let mut list = jar
            .iter()
            .map(|(name, cookie)| format!("{name}={}", cookie.value))
            .collect::<Vec<_>>();
        list.sort();
        drop(sessions);
        list
    };
    if list.is_empty() {
        return None;
    }
    header::HeaderValue::from_str(&list.join("; ")).ok()
}

fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

async fn send(
    provider: Provider,
    request: reqwest::RequestBuilder,
    site: &'static str,
) -> Result<reqwest::Response, &'static str> {
    let mut request = browser_headers(request, site);
    if let Some(cookie) = cookie_header(provider) {
        request = request.header(header::COOKIE, cookie);
    }
    let response = request
        .send()
        .await
        .map_err(|error| request_error(&error))?;
    store_cookies(provider, response.headers());
    Ok(response)
}

fn request_error(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "Timed out"
    } else {
        "Connection failed"
    }
}

#[derive(Debug)]
struct Anubis {
    id: String,
    random_data: String,
    difficulty: u32,
}

fn anubis_challenge(body: &[u8]) -> Result<Option<Anubis>, &'static str> {
    let html = String::from_utf8_lossy(body);
    let Some(marker) = html.find(r#"id="anubis_challenge""#) else {
        return Ok(None);
    };
    let open = html[marker..]
        .find('>')
        .ok_or("Search provider challenge")?;
    let rest = &html[marker + open + 1..];
    let end = rest.find("</script>").ok_or("Search provider challenge")?;
    let json: serde_json::Value =
        serde_json::from_str(rest[..end].trim()).map_err(|_| "Search provider challenge")?;
    let rules = json.get("rules").ok_or("Search provider challenge")?;
    if rules.get("algorithm").and_then(serde_json::Value::as_str) != Some("fast") {
        return Err("Search provider challenge");
    }
    let difficulty = rules
        .get("difficulty")
        .and_then(serde_json::Value::as_u64)
        .and_then(|difficulty| u32::try_from(difficulty).ok())
        // Each step is 16x more work; past 6 a solve would outlast the search.
        .filter(|difficulty| *difficulty <= 6)
        .ok_or("Search provider challenge")?;
    let challenge = json.get("challenge").ok_or("Search provider challenge")?;
    let id = challenge
        .get("id")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or("Search provider challenge")?
        .to_owned();
    let random_data = challenge
        .get("randomData")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or("Search provider challenge")?
        .to_owned();
    Ok(Some(Anubis {
        id,
        random_data,
        difficulty,
    }))
}

fn solve_anubis(difficulty: u32, random_data: &str) -> Option<(u64, String)> {
    let prefix = random_data.as_bytes();
    let full_bytes = (difficulty / 2) as usize;
    let odd_nibble = difficulty % 2 == 1;
    let mut nonce = 0_u64;
    loop {
        let mut hasher = Sha256::new();
        hasher.update(prefix);
        hasher.update(nonce.to_string().as_bytes());
        let hash = hasher.finalize();
        if hash[..full_bytes].iter().all(|&byte| byte == 0)
            && (!odd_nibble || hash[full_bytes] >> 4 == 0)
        {
            return Some((nonce, hex_digest(&hash)));
        }
        nonce = nonce.checked_add(1)?;
    }
}

async fn startpage_request(
    client: &Client,
    request: reqwest::RequestBuilder,
    redir: &str,
    site: &'static str,
) -> Result<Vec<u8>, &'static str> {
    let response = send(Provider::Startpage, request, site).await?;
    let body = read_response(response).await?;
    let Some(challenge) = anubis_challenge(&body)? else {
        return Ok(body);
    };
    let started = Instant::now();
    // The server runs on one thread, so hashing inline would stall every other request.
    let (nonce, hash) = tokio::task::spawn_blocking(move || {
        solve_anubis(challenge.difficulty, &challenge.random_data)
    })
    .await
    .ok()
    .flatten()
    .ok_or("Search provider challenge")?;
    let elapsed = started.elapsed().as_millis().to_string();
    let mut pass =
        Url::parse("https://www.startpage.com/.within.website/x/cmd/anubis/api/pass-challenge")
            .expect("valid Anubis endpoint");
    pass.query_pairs_mut()
        .append_pair("id", &challenge.id)
        .append_pair("response", &hash)
        .append_pair("nonce", &nonce.to_string())
        .append_pair("redir", redir)
        .append_pair("elapsedTime", &elapsed);
    let response = send(
        Provider::Startpage,
        client.get(pass).header(header::REFERER, redir),
        "same-origin",
    )
    .await?;
    let response = if response.status().is_redirection() {
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or("Search provider challenge")?;
        let target = response
            .url()
            .join(location)
            .map_err(|_| "Search provider challenge")?;
        let allowed = target.scheme() == "https"
            && target.host_str() == Some("www.startpage.com")
            && target.port().is_none()
            && target.username().is_empty()
            && target.password().is_none()
            && (target.path() == "/" || target.path() == "/sp/search")
            && target.fragment().is_none();
        if !allowed {
            return Err("Search provider challenge");
        }
        send(Provider::Startpage, client.get(target), "same-origin").await?
    } else {
        response
    };
    let body = read_response(response).await?;
    if anubis_challenge(&body)?.is_some() {
        return Err("Search provider challenge");
    }
    Ok(body)
}

async fn startpage_search(
    client: &Client,
    query: &str,
    page: usize,
) -> Result<Vec<u8>, &'static str> {
    if let Some(token) = take_token() {
        let body = startpage_results(client, query, page, &token).await;
        // A rejected token redirects, challenges, or returns no results; load a fresh one once.
        let rejected = match &body {
            Ok(body) => !has_startpage_results(body),
            Err(error) => matches!(
                *error,
                "Unexpected provider redirect" | "Search provider challenge"
            ),
        };
        if !rejected {
            return body;
        }
        save_token(None);
    }
    let home = startpage_request(
        client,
        client.get("https://www.startpage.com/"),
        "https://www.startpage.com/",
        "none",
    )
    .await?;
    let token = startpage_sc(&home)?;
    let body = startpage_results(client, query, page, &token).await?;
    if has_startpage_results(&body) {
        save_token(Some(&token));
    }
    Ok(body)
}

fn has_startpage_results(body: &[u8]) -> bool {
    let marker = b"UIStartpage.AppSerpWeb";
    body.windows(marker.len()).any(|window| window == marker)
}

async fn startpage_results(
    client: &Client,
    query: &str,
    page: usize,
    token: &str,
) -> Result<Vec<u8>, &'static str> {
    let mut search = Provider::Startpage.search_url(query);
    search
        .query_pairs_mut()
        .append_pair("cat", "web")
        .append_pair("t", "device")
        .append_pair("sc", token);
    if page > 1 {
        search
            .query_pairs_mut()
            .append_pair("page", &page.to_string())
            .append_pair("segment", "startpage.udog");
    }
    let redir = search.as_str().to_owned();
    startpage_request(
        client,
        client
            .post("https://www.startpage.com/sp/search")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ORIGIN, "https://www.startpage.com")
            .header(header::REFERER, "https://www.startpage.com/")
            .body(search.query().unwrap_or_default().to_owned()),
        &redir,
        "same-origin",
    )
    .await
}

fn startpage_sc(body: &[u8]) -> Result<String, &'static str> {
    let html = String::from_utf8_lossy(body);
    let lower = html.to_ascii_lowercase();
    if lower.contains("anubis_challenge")
        || lower.contains("/sp/captcha")
        || lower.contains("challenge-form")
        || lower.contains("verify you are human")
        || lower.contains("unusual traffic")
    {
        return Err("Search provider challenge");
    }
    let document = Html::parse_document(&html);
    let forms = Selector::parse("form").expect("valid form selector");
    let inputs = Selector::parse("input[name=sc]").expect("valid input selector");
    for form in document.select(&forms) {
        let action = form.value().attr("action").unwrap_or("");
        let base = Url::parse("https://www.startpage.com/").expect("valid endpoint");
        let valid_action = base.join(action).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host_str() == Some("www.startpage.com")
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/sp/search"
                && url.query().is_none()
                && url.fragment().is_none()
        });
        if valid_action
            && let Some(sc) = form
                .select(&inputs)
                .filter_map(|input| input.value().attr("value"))
                .find(|value| !value.is_empty())
        {
            return Ok(sc.to_owned());
        }
    }
    Err("Unrecognized Startpage homepage")
}

fn yahoo_redirect(base: &Url, location: &str) -> Option<Url> {
    let url = base.join(location).ok()?;
    if url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("search.yahoo.com" | "us.search.yahoo.com" | "uk.search.yahoo.com")
        )
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/search"
        && url.fragment().is_none()
    {
        Some(url)
    } else {
        None
    }
}

fn yahoo_verification(base: &Url, location: &str) -> Option<Url> {
    let url = base.join(location).ok()?;
    if url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("search.yahoo.com" | "us.search.yahoo.com" | "uk.search.yahoo.com")
        )
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/_bv/y"
        && url.fragment().is_none()
    {
        Some(url)
    } else {
        None
    }
}

fn paging_url(provider: Provider, query: &str, page: usize) -> Url {
    let mut url = provider.search_url(query);
    match provider {
        Provider::Google if page > 1 => {
            url.query_pairs_mut()
                .append_pair("start", &((page - 1) * 10).to_string());
        }
        Provider::Yahoo if page == 1 => {
            url.query_pairs_mut().append_pair("iscqry", "");
        }
        Provider::Yahoo => {
            url.query_pairs_mut()
                .append_pair("b", &(page * 7 + 1).to_string())
                .append_pair("pz", "7")
                .append_pair("bct", "0")
                .append_pair("xargs", "0");
        }
        _ => {}
    }
    url
}

fn bing_next_page(body: &[u8], query: &str, page: usize) -> Option<Url> {
    let document = Html::parse_document(&String::from_utf8_lossy(body));
    let links = Selector::parse("a.sb_pagN[href]").ok()?;
    let base = Provider::Bing.search_url("");
    for anchor in document.select(&links) {
        let Some(url) = anchor
            .value()
            .attr("href")
            .and_then(|href| base.join(href).ok())
        else {
            continue;
        };
        if url.scheme() != "https"
            || url.host_str() != Some("www.bing.com")
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.path() != "/search"
            || !url
                .query_pairs()
                .any(|(key, value)| key == "q" && value == query)
            || !url
                .query_pairs()
                .any(|(key, value)| key == "first" && value == "11")
        {
            continue;
        }
        if url.fragment().is_some()
            || url
                .query_pairs()
                .any(|(key, _)| !matches!(key.as_ref(), "q" | "first" | "FPIG" | "FORM"))
            || !url.query_pairs().any(|(key, value)| {
                key == "FPIG"
                    && (16..=64).contains(&value.len())
                    && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        {
            continue;
        }
        if page == 2 {
            return Some(url);
        }
        let offset = url
            .query_pairs()
            .into_owned()
            .map(|(key, value)| {
                let value = if key == "first" {
                    (1 + (page - 1) * 10).to_string()
                } else {
                    value
                };
                (key, value)
            })
            .collect::<Vec<_>>();
        let mut next = url;
        next.set_query(None);
        next.query_pairs_mut().extend_pairs(offset);
        return Some(next);
    }
    None
}

fn duck_continuation(
    body: &[u8],
    query: &str,
    page: usize,
) -> Result<Option<String>, &'static str> {
    let html = String::from_utf8_lossy(body);
    let hits = Provider::DuckDuckGo.parse(&html, 1)?;
    let document = Html::parse_document(&html);
    let forms = Selector::parse("form").expect("valid selector");
    let inputs = Selector::parse("input").expect("valid selector");
    let base = Url::parse("https://html.duckduckgo.com/html/").expect("valid endpoint");
    for form in document.select(&forms) {
        let action = form.value().attr("action").unwrap_or("");
        if !form
            .value()
            .attr("method")
            .is_some_and(|method| method.eq_ignore_ascii_case("post"))
            || !base.join(action).is_ok_and(|url| url == base)
        {
            continue;
        }
        let mut fields = Vec::new();
        let mut duplicate = false;
        for input in form.select(&inputs) {
            let Some(name) = input.value().attr("name") else {
                continue;
            };
            if !matches!(
                name,
                "q" | "nextParams" | "api" | "o" | "v" | "dc" | "s" | "vqd"
            ) {
                continue;
            }
            if fields.iter().any(|(key, _)| *key == name) {
                duplicate = true;
                break;
            }
            fields.push((name, input.value().attr("value").unwrap_or("")));
        }
        let value = |name| {
            fields
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
        };
        if duplicate
            || value("q") != Some(query)
            || value("vqd").is_none_or(str::is_empty)
            || value("nextParams").is_none()
            || value("s").and_then(|v| v.parse::<usize>().ok()) != Some(10)
        {
            continue;
        }
        let offset = 10 + (page - 2) * 15;
        let mut encoded = base;
        {
            let mut pairs = encoded.query_pairs_mut();
            for (name, value) in fields {
                if !matches!(name, "s" | "dc") {
                    pairs.append_pair(name, value);
                }
            }
            pairs
                .append_pair("s", &offset.to_string())
                .append_pair("dc", &(offset + 1).to_string());
        }
        return Ok(Some(encoded.query().unwrap_or_default().to_owned()));
    }
    let lower = html.to_ascii_lowercase();
    if hits.is_empty()
        && (lower.contains("no results found")
            || lower.contains("no results.")
            || lower.contains("did not match any documents"))
    {
        Ok(None)
    } else {
        Err("DuckDuckGo continuation unavailable")
    }
}

pub async fn fetch_url(
    client: &Client,
    provider: Provider,
    url: Url,
    max_bytes: usize,
) -> Result<Vec<u8>, &'static str> {
    if provider == Provider::Startpage {
        return startpage_request(client, client.get(url.clone()), url.as_str(), "none").await;
    }
    let response = send(provider, client.get(url), "none").await?;
    super::read_bounded_response(response, max_bytes).await
}

pub async fn fetch(
    client: &Client,
    provider: Provider,
    query: &str,
    page: usize,
) -> Result<Vec<u8>, &'static str> {
    if !(1..=20).contains(&page) {
        return Err("Invalid search page");
    }
    if matches!(provider, Provider::Startpage | Provider::Google) {
        return startpage_search(client, query, page).await;
    }
    let (request, site) = match provider {
        Provider::DuckDuckGo => {
            let mut form = provider.search_url(query);
            form.query_pairs_mut().append_pair("b", "");
            let body = form.query().unwrap_or_default().to_owned();
            let body = if page > 1 {
                let response = send(
                    provider,
                    client
                        .post("https://html.duckduckgo.com/html/")
                        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                        .header(header::REFERER, "https://html.duckduckgo.com/")
                        .body(body),
                    "same-origin",
                )
                .await?;
                let first = read_response(response).await?;
                match duck_continuation(&first, query, page)? {
                    Some(body) => body,
                    None => return Ok(first),
                }
            } else {
                body
            };
            (
                client
                    .post("https://html.duckduckgo.com/html/")
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .header(header::REFERER, "https://html.duckduckgo.com/")
                    .body(body),
                "same-origin",
            )
        }
        Provider::Bing if page > 1 => return bing_paged(client, query, page).await,
        _ => (client.get(paging_url(provider, query, page)), "none"),
    };
    let response = send(provider, request, site).await?;
    let response = if provider == Provider::Yahoo {
        yahoo_canonical_response(client, response).await?
    } else {
        response
    };

    read_response(response).await
}

async fn bing_paged(client: &Client, query: &str, page: usize) -> Result<Vec<u8>, &'static str> {
    let first = send(
        Provider::Bing,
        client.get(Provider::Bing.search_url(query)),
        "none",
    )
    .await?;
    let first = read_response(first).await?;
    let url = bing_next_page(&first, query, page).ok_or("Bing continuation unavailable")?;
    let response = send(Provider::Bing, client.get(url), "same-origin").await?;
    let body = read_response(response).await?;
    let first_hits = Provider::Bing.parse(&String::from_utf8_lossy(&first), 10)?;
    let next_hits = Provider::Bing.parse(&String::from_utf8_lossy(&body), 10)?;
    if !next_hits.is_empty()
        && next_hits
            .iter()
            .all(|next| first_hits.iter().any(|previous| previous.url == next.url))
    {
        return Err("Bing did not advance to a new page");
    }
    Ok(body)
}

async fn yahoo_canonical_response(
    client: &Client,
    mut response: reqwest::Response,
) -> Result<reqwest::Response, &'static str> {
    for _ in 0..4 {
        if !response.status().is_redirection() {
            break;
        }
        let Some(location) = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
        else {
            break;
        };
        if let Ok(target) = response.url().join(location)
            && matches!(
                target.host_str(),
                Some("consent.yahoo.com" | "guce.yahoo.com")
            )
        {
            return Err("Yahoo requires browser consent");
        }
        let url = if response
            .url()
            .join(location)
            .is_ok_and(|target| target.path() == "/_bv/y")
        {
            yahoo_verification(response.url(), location)
                .ok_or("Yahoo requires browser verification")?
        } else {
            let Some(url) = yahoo_redirect(response.url(), location) else {
                break;
            };
            url
        };
        response = send(Provider::Yahoo, client.get(url), "same-origin").await?;
    }
    Ok(response)
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/web_transport.rs");
}
