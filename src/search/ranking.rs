use std::collections::{HashMap, HashSet};

use super::{ResultItem, positive_words, words};

const MAX_TERMS: usize = 24;

fn add_field(
    tokens: impl IntoIterator<Item = impl AsRef<str>>,
    terms: &HashMap<&str, usize>,
    weight: f64,
    typical_length: f64,
    scores: &mut [f64; MAX_TERMS],
) {
    let mut occurrences = [0_u32; MAX_TERMS];
    let mut length = 0.0;
    for token in tokens {
        length += 1.0;
        if let Some(&index) = terms.get(token.as_ref()) {
            occurrences[index] = occurrences[index].saturating_add(1);
        }
    }
    let normalization = 1.2 * 0.75_f64.mul_add(length / typical_length, 0.25);
    for (score, frequency) in scores.iter_mut().zip(occurrences).take(terms.len()) {
        let frequency = f64::from(if terms.len() == 1 {
            frequency.min(1)
        } else {
            frequency
        });
        *score += weight * frequency / (normalization + frequency);
    }
}

fn ratio(part: usize, whole: usize) -> f64 {
    let count = |value: usize| f64::from(u32::try_from(value).unwrap_or(u32::MAX));
    count(part) / count(whole.max(1))
}

fn homepage_matches(url: &reqwest::Url, term: &str) -> bool {
    let Some(host) = url.domain() else {
        return false;
    };
    let host = host.strip_prefix("www.").unwrap_or(host);
    // shortcut: use common single-label suffixes until public-suffix data is available.
    url.path() == "/"
        && url.query().is_none()
        && url.port().is_none()
        && host
            .split_once('.')
            .is_some_and(|(label, suffix)| label == term && matches!(suffix, "com" | "org" | "net"))
}

fn identifier_tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| !ch.is_alphanumeric() && !matches!(ch, '.' | '-' | '_' | '+'))
        .map(|word| word.trim_matches(['.', '-', '_']))
        .filter(|word| !word.is_empty())
}

fn query_identifiers<'a>(words: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut identifiers: Vec<&str> = Vec::new();
    for token in words.flat_map(identifier_tokens) {
        if (token.contains('_')
            || (token.bytes().any(|byte| byte.is_ascii_digit())
                && (token.contains(['.', '-', '+'])
                    || token.bytes().any(|byte| byte.is_ascii_alphabetic()))))
            && !identifiers
                .iter()
                .any(|word| word.eq_ignore_ascii_case(token))
        {
            identifiers.push(token);
            if identifiers.len() == MAX_TERMS {
                break;
            }
        }
    }
    identifiers
}

fn dotted_version(token: &str) -> Option<&str> {
    let digits = token.strip_prefix(['v', 'V']).unwrap_or(token);
    (digits.contains('.')
        && digits
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())))
    .then_some(digits)
}

fn exact_identifier_bonus(item: &ResultItem, identifiers: &[&str]) -> f64 {
    if identifiers.is_empty() {
        return 0.0;
    }
    let fields = [item.hit.title.as_str(), &item.hit.snippet, item.key.path()];
    let score: f64 = identifiers
        .iter()
        .map(|identifier| {
            let version = dotted_version(identifier);
            fields
                .into_iter()
                .flat_map(identifier_tokens)
                .fold(0.0_f64, |best, token| {
                    best.max(if token.eq_ignore_ascii_case(identifier) {
                        1.0
                    } else if version.is_some() && version == dotted_version(token) {
                        0.95
                    } else {
                        0.0
                    })
                })
        })
        .sum();
    score / ratio(identifiers.len(), 1)
}

fn nearby_cues(tokens: &[String], terms: &HashMap<&str, usize>, idf: &[f64], cluster: bool) -> f64 {
    let mut pair: f64 = 0.0;
    let mut triple: f64 = 0.0;
    for (position, token) in tokens.iter().enumerate() {
        let Some(&left) = terms.get(token.as_str()) else {
            continue;
        };
        let nearby = &tokens[position + 1..(position + 6).min(tokens.len())];
        for (offset, (token, proximity)) in nearby.iter().zip([1.0, 1.0, 0.8, 0.6, 0.4]).enumerate()
        {
            if let Some(&right) = terms.get(token.as_str()).filter(|&&right| right != left) {
                let rarity = idf[left].min(idf[right]);
                pair = pair.max(proximity * rarity);
                if cluster {
                    for &third in nearby[offset + 1..]
                        .iter()
                        .filter_map(|token| terms.get(token.as_str()))
                    {
                        if third != left && third != right {
                            triple = triple.max(rarity.min(idf[third]));
                        }
                    }
                }
            }
        }
    }
    0.45_f64.mul_add(pair, 0.15 * triple)
}

fn title_match_bonus(
    item: &ResultItem,
    title: &[String],
    phrase: &[String],
    navigation: Option<&str>,
) -> f64 {
    if navigation.is_some_and(|term| {
        title.first().is_some_and(|word| word == term) && homepage_matches(&item.key, term)
    }) {
        2.0
    } else if title == phrase {
        // Longer exact titles are often pages written to catch that search.
        if phrase.iter().all(|word| *word == phrase[0]) {
            0.8
        } else {
            0.1
        }
    } else {
        0.0
    }
}

// Provider order and agreement lead; Prism's own signals settle close calls.
const fn fused_score(item: &ResultItem) -> f64 {
    0.4_f64.mul_add(item.relevance, item.score)
}

/// Favors a site named in the query, and dedicated documentation hosts.
fn authority_bonus(url: &reqwest::Url, terms: &HashMap<&str, usize>) -> f64 {
    let Some(host) = url.domain() else {
        return 0.0;
    };
    let labels: Vec<_> = host.trim_start_matches("www.").split('.').collect();
    // shortcut: treat short second-level labels as suffixes until public-suffix data is available.
    let site = match labels.as_slice() {
        [.., name, "co" | "com" | "org" | "ac" | "gov", _] | [.., name, _] => *name,
        _ => return 0.0,
    };
    let named = if terms.contains_key(site) { 0.2 } else { 0.0 };
    let docs = matches!(labels[0], "docs" | "doc" | "developer" | "pkg");
    named + if docs { 0.1 } else { 0.0 }
}

fn is_language(tag: &str) -> bool {
    let language = tag.split('-').next().unwrap_or_default();
    matches!(
        language.to_ascii_lowercase().as_str(),
        "ar" | "cs"
            | "de"
            | "es"
            | "fr"
            | "he"
            | "id"
            | "it"
            | "ja"
            | "ko"
            | "nl"
            | "pl"
            | "pt"
            | "ru"
            | "sv"
            | "tr"
            | "uk"
            | "vi"
            | "zh"
    ) && tag.len() <= 7
}

/// The page address without its language, and whether it is a translation.
fn untranslated(url: &reqwest::Url) -> (String, bool) {
    let strip = |text: &str, separator: char| {
        let (first, rest) = text.split_once(separator).unwrap_or((text, ""));
        if is_language(first) {
            (rest.to_owned(), true)
        } else if matches!(
            first.to_ascii_lowercase().as_str(),
            "en" | "en-us" | "en-gb"
        ) {
            (rest.to_owned(), false)
        } else {
            (text.to_owned(), false)
        }
    };
    let host = url.host_str().unwrap_or_default();
    let (host, host_translated) = strip(host.strip_prefix("www.").unwrap_or(host), '.');
    let (path, path_translated) = strip(url.path().trim_matches('/'), '/');
    (
        format!("{host}/{path}?{}", url.query().unwrap_or_default()),
        host_translated || path_translated,
    )
}

/// Gives the English page its translations' placement when providers returned both.
/// A translation that matches more query words keeps its place, as the query is likely in its language.
fn demote_translations(items: &mut [ResultItem], terms: &HashMap<&str, usize>) {
    let matches = |item: &ResultItem| {
        let found: HashSet<_> = words(&item.hit.title)
            .chain(words(&item.hit.snippet))
            .filter(|word| terms.contains_key(word.as_str()))
            .collect();
        found.len()
    };
    let pages: Vec<_> = items.iter().map(|item| untranslated(&item.key)).collect();
    let mut originals = HashMap::new();
    for (index, (page, translated)) in pages.iter().enumerate() {
        if !translated {
            originals.entry(page.as_str()).or_insert(index);
        }
    }
    for (index, (page, translated)) in pages.iter().enumerate() {
        if *translated
            && let Some(&original) = originals.get(page.as_str())
            && matches(&items[original]) >= matches(&items[index])
        {
            items[original].score = items[original].score.max(items[index].score);
            items[index].score *= 0.5;
        }
    }
}

fn diversity_host(item: &ResultItem) -> &str {
    let host = item
        .key
        .host_str()
        .unwrap_or_default()
        .trim_end_matches('.');
    // shortcut: fold www only until public-suffix-aware grouping is available.
    host.strip_prefix("www.").unwrap_or(host)
}

fn diversify(items: &mut [ResultItem], title_bonus: impl Fn(&ResultItem) -> f64) {
    const TOP_RESULTS: usize = 6;
    const LOOKAHEAD: usize = 2;
    const MAX_SCORE_GAP: f64 = 0.2;
    const MAX_RELEVANCE_GAP: f64 = 0.01;
    for position in 1..items.len().min(TOP_RESULTS) {
        let (prefix, rest) = items.split_at_mut(position);
        let seen = |item: &ResultItem| {
            prefix
                .iter()
                .any(|earlier| diversity_host(earlier) == diversity_host(item))
        };
        let window = rest.len().min(LOOKAHEAD + 1);
        let Some(offset) = rest[..window].iter().position(|item| !seen(item)) else {
            continue;
        };
        let candidate = &rest[offset];
        // Don't sacrifice a lexical lead or a clear provider preference for diversity.
        if offset == 0
            || candidate.relevance <= 0.0
            || fused_score(&rest[0]) - fused_score(candidate) > MAX_SCORE_GAP
        {
            continue;
        }
        let bonus = title_bonus(candidate);
        if rest[..offset].iter().all(|item| {
            item.relevance - candidate.relevance <= MAX_RELEVANCE_GAP && title_bonus(item) <= bonus
        }) {
            rest[..=offset].rotate_right(1);
        }
    }
}

pub(super) fn rank(items: &mut [ResultItem], query: &str, providers: usize) {
    let providers = ratio(providers.max(1), 1);
    for item in items.iter_mut() {
        item.score /= providers;
    }
    let query_words = positive_words(query);
    let phrase: Vec<_> = query_words.clone().flat_map(words).take(32).collect();
    let navigation = match phrase.as_slice() {
        [term]
            if query.trim().eq_ignore_ascii_case(term)
                && !matches!(term.as_str(), "dictionary" | "news" | "time" | "weather") =>
        {
            Some(term.as_str())
        }
        _ => None,
    };
    let mut terms = HashMap::new();
    for term in phrase.iter().map(String::as_str) {
        if !matches!(
            term,
            "a" | "an" | "and" | "for" | "in" | "is" | "of" | "on" | "or" | "the" | "to" | "with"
        ) {
            let index = terms.len();
            terms.entry(term).or_insert(index);
        }
        if terms.len() == MAX_TERMS {
            break;
        }
    }
    if terms.is_empty() {
        items.sort_by(|left, right| right.score.total_cmp(&left.score));
        return;
    }
    demote_translations(items, &terms);
    let identifiers = query_identifiers(query_words);
    let mut frequencies = [0.0; MAX_TERMS];
    let documents: Vec<_> = items
        .iter()
        .map(|item| {
            let mut scores = [0.0; MAX_TERMS];
            let title = words(&item.hit.title).collect::<Vec<_>>();
            let snippet = words(&item.hit.snippet).collect::<Vec<_>>();
            add_field(&title, &terms, 0.70, 8.0, &mut scores);
            add_field(&snippet, &terms, 0.20, 30.0, &mut scores);
            add_field(
                words(item.key.host_str().unwrap_or_default()),
                &terms,
                0.05,
                4.0,
                &mut scores,
            );
            add_field(words(item.key.path()), &terms, 0.05, 6.0, &mut scores);
            for (frequency, score) in frequencies.iter_mut().zip(scores).take(terms.len()) {
                if score > 0.0 {
                    *frequency += 1.0;
                }
            }
            let matched = scores[..terms.len()]
                .iter()
                .filter(|&&score| score > 0.0)
                .count();
            let bonus = 0.2_f64.mul_add(
                ratio(matched, terms.len()),
                title_match_bonus(item, &title, &phrase, navigation),
            );
            (scores, bonus, title, snippet)
        })
        .collect();
    let total = f64::from(u32::try_from(items.len()).unwrap_or(u32::MAX));
    let idf = frequencies.map(|frequency| {
        if frequency > 0.0 {
            ((total - frequency + 0.5) / (frequency + 0.5)).ln_1p()
        } else {
            0.0
        }
    });
    let idf = &idf[..terms.len()];
    let total_idf: f64 = idf.iter().sum();
    let normalization = if total_idf > 0.0 { total_idf } else { 1.0 };
    for (item, (scores, bonus, title, snippet)) in items.iter_mut().zip(documents) {
        let lexical: f64 = scores
            .into_iter()
            .zip(idf)
            .map(|(score, idf)| score * idf)
            .sum();
        let cluster = identifiers.is_empty() && terms.len() >= 3;
        let proximity = nearby_cues(&title, &terms, idf, cluster)
            .max(nearby_cues(&snippet, &terms, idf, cluster));
        item.relevance = normalization
            .recip()
            .mul_add(proximity, 0.4 / normalization * lexical);
        item.score +=
            bonus + authority_bonus(&item.key, &terms) + exact_identifier_bonus(item, &identifiers);
    }
    items.sort_by(|left, right| fused_score(right).total_cmp(&fused_score(left)));
    if identifiers.is_empty() && !query.contains([':', '"']) {
        diversify(items, |item| {
            let title = words(&item.hit.title).collect::<Vec<_>>();
            title_match_bonus(item, &title, &phrase, navigation)
        });
    }
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/ranking.rs");
}
