pub mod cooldown;
mod official;
pub mod providers;
mod ranking;
mod web_transport;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use reqwest::{Client, StatusCode, Url, header::HeaderValue};
use tokio::{
    sync::Mutex,
    task::JoinSet,
    time::{Instant, timeout_at},
};

use self::{
    cooldown::Cooldown,
    providers::{Category, Hit, Provider},
};

pub const MAX_PAGE: usize = 20;

pub const fn pageable(category: Category) -> bool {
    matches!(
        category,
        Category::Web | Category::Images | Category::Videos | Category::News
    )
}

const MAX_BODY: usize = 1_500_000;
const MAX_SHOPPING_BODY: usize = 6 * 1024 * 1024;
// Keep the UA, client hints and Sec-Fetch headers consistent with one desktop Chrome build.
const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36";
const SEC_CH_UA: &str =
    "\"Chromium\";v=\"138\", \"Not(A:Brand\";v=\"24\", \"Google Chrome\";v=\"138\"";

pub fn browser_headers(
    request: reqwest::RequestBuilder,
    site: &'static str,
) -> reqwest::RequestBuilder {
    use reqwest::header;
    request
        .header(header::USER_AGENT, BROWSER_UA)
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
        )
        .header(header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .header("sec-ch-ua", SEC_CH_UA)
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-platform", "\"Linux\"")
        .header("sec-fetch-dest", "document")
        .header("sec-fetch-mode", "navigate")
        .header("sec-fetch-site", site)
        .header("sec-fetch-user", "?1")
        .header("upgrade-insecure-requests", "1")
}

pub struct ResultItem {
    pub hit: Hit,
    pub sources: Vec<Provider>,
    pub thumbnail: Option<String>,
    pub key: Url,
    pub favicon: Option<String>,
    relevance: f64,
    score: f64,
}

pub struct Results {
    pub items: Vec<ResultItem>,
    pub failed: Vec<(Provider, &'static str)>,
    pub has_more: bool,
}

#[derive(Clone, Copy)]
pub struct Query<'a> {
    pub text: &'a str,
    pub limit: usize,
    pub category: Category,
    pub page: usize,
    pub timeout: Duration,
}

async fn fetch(
    client: &Client,
    provider: Provider,
    search: Query<'_>,
    key: Option<&HeaderValue>,
) -> Result<Vec<Hit>, &'static str> {
    if matches!(provider, Provider::Brave | Provider::Wikipedia) {
        return official::fetch(client, provider, search, key).await;
    }
    let Query {
        text: query,
        limit,
        category,
        page,
        ..
    } = search;
    let body = if category == Category::Web {
        web_transport::fetch(client, provider, query, page).await?
    } else {
        let url = vertical_url(provider, category, query, page, limit)
            .ok_or("Unsupported search category")?;
        let max_bytes = if provider == Provider::Bing && category == Category::Shopping {
            MAX_SHOPPING_BODY
        } else {
            MAX_BODY
        };
        web_transport::fetch_url(client, provider, url, max_bytes).await?
    };
    let limit = match category {
        Category::News => limit.min(10),
        Category::Images => limit.min(35),
        Category::Videos => 70,
        _ => limit,
    };
    if category == Category::Web {
        // Google's HTML now requires JavaScript, so its provider is filled from Startpage.
        let parser = if provider == Provider::Google {
            Provider::Startpage
        } else {
            provider
        };
        parser.parse(&String::from_utf8_lossy(&body), limit)
    } else {
        provider.parse_category(category, &String::from_utf8_lossy(&body), limit)
    }
}

fn vertical_url(
    provider: Provider,
    category: Category,
    query: &str,
    page: usize,
    limit: usize,
) -> Option<Url> {
    let (endpoint, first) = match category {
        Category::News => (
            "https://www.bing.com/news/infinitescrollajax",
            (page - 1) * limit.min(10) + 1,
        ),
        Category::Images if page > 1 => (
            "https://www.bing.com/images/async",
            (page - 1) * limit.min(35) + 1,
        ),
        _ => return provider.category_url(category, query),
    };
    let mut url = Url::parse(endpoint).ok()?;
    let mut pairs = url.query_pairs_mut();
    pairs.append_pair("q", query);
    match category {
        Category::News => {
            pairs
                .append_pair("InfiniteScroll", "1")
                .append_pair("first", &first.to_string())
                .append_pair("SFX", &(page - 1).to_string())
                .append_pair("form", "PTFTNR");
        }
        Category::Images => {
            pairs
                .append_pair("async", "1")
                .append_pair("first", &first.to_string())
                .append_pair("count", &limit.min(35).to_string());
        }
        _ => {}
    }
    drop(pairs);
    Some(url)
}

pub async fn read_response(response: reqwest::Response) -> Result<Vec<u8>, &'static str> {
    read_bounded_response(response, MAX_BODY).await
}

pub async fn read_bounded_response(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, &'static str> {
    if response.status().is_redirection()
        && response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|location| {
                location.contains("/sp/captcha")
                    || location.starts_with("https://consent.google.com/")
                    || location.starts_with("https://www.google.com/sorry/")
                    || location.starts_with("/sorry/")
            })
    {
        return Err("Search provider challenge");
    }
    if matches!(
        response.status(),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
    ) && let Some(delay) = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
    {
        cooldown::retry_after(delay);
    }
    match response.status() {
        StatusCode::TOO_MANY_REQUESTS => return Err("Rate limited"),
        StatusCode::FORBIDDEN | StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS => {
            return Err("Access denied");
        }
        StatusCode::NOT_FOUND => return Err("Provider endpoint not found"),
        status if status.is_redirection() => return Err("Unexpected provider redirect"),
        status if status.is_server_error() => return Err("Provider unavailable"),
        status if !status.is_success() => return Err("Provider rejected the request"),
        _ => {}
    }
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes as u64)
    {
        return Err("Response too large");
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "Response interrupted")? {
        if chunk.len() > max_bytes - body.len() {
            return Err("Response too large");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub struct Backends<'a> {
    pub client: &'a Client,
    pub brave_key: Option<&'a HeaderValue>,
    pub provider_limits: &'a BTreeMap<Provider, usize>,
    pub cooldown: &'a Arc<Mutex<Cooldown>>,
    pub i2p: bool,
    pub cache_ttl: Duration,
}

type ProviderHits = Result<Vec<Hit>, &'static str>;

async fn collect_hits(
    mut tasks: JoinSet<(Provider, ProviderHits)>,
    fast_limit: Option<usize>,
) -> HashMap<Provider, ProviderHits> {
    let start = Instant::now();
    let mut contributors = 0;
    let mut deadline = None;
    let mut unique = HashSet::new();
    let mut hits = HashMap::new();
    loop {
        let result = match deadline {
            Some(deadline) => match timeout_at(deadline, tasks.join_next()).await {
                Ok(result) => result,
                Err(_) => break,
            },
            None => tasks.join_next().await,
        };
        let Some(result) = result else { break };
        if let Ok((provider, result)) = result {
            if let Some(limit) = fast_limit
                && let Ok(batch) = &result
                && !batch.is_empty()
            {
                contributors += 1;
                unique.extend(batch.iter().filter_map(|hit| {
                    let mut url = hit.url.clone();
                    canonical_key(&mut url)
                }));
                if unique.len() >= limit.min(8) {
                    // Give a second source time to contribute before finalizing the merged page.
                    let (grace, extra) = match contributors {
                        1 => (2500, 350),
                        2 => (1250, 350),
                        _ => (0, 250),
                    };
                    let next = (start + Duration::from_millis(grace))
                        .max(Instant::now() + Duration::from_millis(extra));
                    deadline = Some(deadline.map_or(next, |current| current.min(next)));
                }
            }
            hits.insert(provider, result);
        }
    }
    hits
}

fn provider_limit(search: Query<'_>, provider: Provider, configured: Option<usize>) -> usize {
    if search.category != Category::Web {
        return search.limit;
    }
    let (default, maximum) = match provider {
        Provider::Brave => (search.limit, 20),
        Provider::Wikipedia => (search.limit, 40),
        Provider::Yahoo => (7, 7),
        Provider::DuckDuckGo if search.page > 1 => (15, 15),
        _ => (10, 10),
    };
    configured.unwrap_or(default).min(maximum)
}

pub fn active_sources(
    sources: &[Provider],
    category: Category,
) -> impl Iterator<Item = Provider> + Clone {
    // Google is served from Startpage, so using both would fetch and count one source twice.
    let startpage = category == Category::Web && sources.contains(&Provider::Startpage);
    sources
        .iter()
        .copied()
        .filter(move |source| source.supports(category))
        .filter(move |&source| !(startpage && source == Provider::Google))
}

pub async fn run(
    backends: &Backends<'_>,
    sources: &[Provider],
    search: Query<'_>,
    fast: bool,
) -> Results {
    let Query {
        text: query,
        limit,
        category,
        page,
        timeout,
    } = search;
    let mut tasks = JoinSet::new();
    let active = active_sources(sources, category);
    for provider in active.clone() {
        let client = backends.client.clone();
        let key = backends
            .brave_key
            .filter(|_| provider == Provider::Brave)
            .cloned();
        let query = query.to_owned();
        let cooldown = Arc::clone(backends.cooldown);
        let route = (provider, backends.i2p);
        let ttl = backends.cache_ttl;
        let provider_limit = provider_limit(
            search,
            provider,
            backends.provider_limits.get(&provider).copied(),
        );
        tasks.spawn(async move {
            let search = Query {
                text: &query,
                limit: provider_limit,
                category,
                page,
                timeout,
            };
            let text = query.clone();
            let hits = Cooldown::request(cooldown, route, search, ttl, async move {
                let search = Query {
                    text: &text,
                    limit: provider_limit,
                    category,
                    page,
                    timeout,
                };
                fetch(&client, provider, search, key.as_ref()).await
            })
            .await;
            (provider, hits)
        });
    }
    let mut hits = collect_hits(tasks, fast.then_some(limit)).await;
    let mut results = merge(
        active.map(|provider| {
            (
                provider,
                hits.remove(&provider).unwrap_or(Err("Slow response")),
            )
        }),
        if category == Category::Videos {
            70
        } else {
            limit
        },
        query,
        category,
    );
    results.has_more = pageable(category) && !results.items.is_empty();
    if category == Category::Videos {
        video_page(&mut results, limit, page);
    }
    if category != Category::Web {
        crate::ui::preview::attach(backends.client, &mut results.items).await;
    }
    results
}

fn video_page(results: &mut Results, limit: usize, page: usize) {
    let start = (page - 1) * limit;
    results.has_more = results.items.len() > start + limit;
    results.items = std::mem::take(&mut results.items)
        .into_iter()
        .skip(start)
        .take(limit)
        .collect();
}

fn merge(
    sources: impl IntoIterator<Item = (Provider, Result<Vec<Hit>, &'static str>)>,
    limit: usize,
    query: &str,
    category: Category,
) -> Results {
    let terms = query_terms(query);
    let phrase: Vec<_> = positive_words(query).flat_map(words).take(32).collect();
    let mut items: Vec<ResultItem> = Vec::new();
    let mut indexes = HashMap::new();
    let mut failed = Vec::new();
    let mut contributors = 0;
    for (provider, hits) in sources {
        let hits = match hits {
            Ok(hits) => hits,
            Err(error) => {
                failed.push((provider, error));
                continue;
            }
        };
        contributors += usize::from(!hits.is_empty());
        for (rank, mut hit) in (0_u32..).zip(hits) {
            let Some(canonical) = canonical_key(&mut hit.url) else {
                continue;
            };
            let match_score = relevance(&terms, &phrase, &hit);
            // Web ranking trusts each provider's first few results far more than the rest.
            let offset = if category == Category::Web { 1.0 } else { 20.0 };
            let score = 1.0 / (offset + f64::from(rank));
            let index = indexes.entry(canonical.clone()).or_insert(items.len());
            if let Some(item) = items.get_mut(*index) {
                if !item.sources.contains(&provider) {
                    item.sources.push(provider);
                    item.score += score;
                    if item.hit.url.scheme() == "http" && hit.url.scheme() == "https" {
                        item.hit.url = hit.url;
                    }
                    // Rank the best available description, not just the first provider's copy.
                    let better = category == Category::Web && match_score > item.relevance;
                    if better {
                        item.hit.title = hit.title;
                    }
                    item.relevance = item.relevance.max(match_score);
                    if item.hit.snippet.is_empty() || (better && !hit.snippet.is_empty()) {
                        item.hit.snippet = hit.snippet;
                    }
                    if item.hit.preview.is_none() {
                        item.hit.preview = hit.preview;
                    }
                }
            } else {
                items.push(ResultItem {
                    hit,
                    sources: vec![provider],
                    thumbnail: None,
                    key: canonical,
                    favicon: None,
                    relevance: match_score,
                    score,
                });
            }
        }
    }
    if category == Category::Web {
        ranking::rank(&mut items, query, contributors);
    } else {
        let weight = if category == Category::Videos {
            2.0
        } else {
            1.0
        };
        items.sort_by(|left, right| {
            right
                .relevance
                .mul_add(weight, right.score)
                .total_cmp(&left.relevance.mul_add(weight, left.score))
        });
    }
    items.truncate(limit);
    Results {
        items,
        failed,
        has_more: false,
    }
}

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn positive_words(query: &str) -> impl Iterator<Item = &str> + Clone {
    query
        .split_whitespace()
        .filter(|word| !word.starts_with('-') && !word.contains(':'))
}

fn query_terms(query: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for term in positive_words(query).flat_map(words) {
        if !matches!(
            term.as_str(),
            "a" | "an" | "and" | "for" | "in" | "is" | "of" | "on" | "or" | "the" | "to" | "with"
        ) && !terms.contains(&term)
        {
            terms.push(term);
        }
        if terms.len() == 24 {
            break;
        }
    }
    terms
}

fn relevance(terms: &[String], phrase: &[String], hit: &Hit) -> f64 {
    if terms.is_empty() {
        return 0.0;
    }
    let title: Vec<_> = words(&hit.title).collect();
    let snippet: Vec<_> = words(&hit.snippet).collect();
    let mut weight = 0.0;
    let mut count = 0.0;
    for term in terms {
        count += 1.0;
        if title.contains(term) {
            weight += 0.024;
        } else if snippet.contains(term) {
            weight += 0.008;
        }
    }
    let bonus = if title == phrase
        || (terms.len() > 1 && title.windows(terms.len()).any(|words| words == terms))
    {
        0.018
    } else {
        0.0
    };
    weight / count + bonus
}

fn canonical_key(url: &mut Url) -> Option<Url> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    strip_tracking(url);
    let mut canonical = url.clone();
    canonical.set_fragment(None);
    if canonical.scheme() == "http" && canonical.port().is_none() {
        let _ = canonical.set_scheme("https");
    }
    Some(canonical)
}

fn strip_tracking(url: &mut Url) {
    let tracking = |key: &str| {
        let key = key.to_ascii_lowercase();
        key.starts_with("utm_") || matches!(key.as_str(), "gclid" | "fbclid" | "msclkid")
    };
    if url.query_pairs().any(|(key, _)| tracking(&key)) {
        let keep: Vec<_> = url
            .query_pairs()
            .filter(|(key, _)| !tracking(key))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.set_query(None);
        if !keep.is_empty() {
            url.query_pairs_mut().extend_pairs(keep);
        }
    }
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/search.rs");
}
