use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, SystemTime},
};

use tokio::{
    sync::{Mutex, broadcast},
    time::Instant,
};

use super::{Category, Hit, Provider, Query};

type Batch = Result<Vec<Hit>, &'static str>;
type Route = (Provider, bool);

#[derive(Clone, Hash, Eq, PartialEq)]
struct Key {
    route: Route,
    text: String,
    category: Category,
    page: usize,
    limit: usize,
}

#[derive(Default)]
struct Budget {
    starts: VecDeque<Instant>,
    block: Option<(Instant, u32)>,
}

#[derive(Default)]
pub struct Cooldown {
    budgets: HashMap<Route, Budget>,
    pending: HashMap<Key, broadcast::WeakSender<Batch>>,
    cache: HashMap<Key, (Instant, Vec<Hit>)>,
}

tokio::task_local! {
    static RETRY_AFTER: Cell<Duration>;
    pub(super) static VIA_I2P: bool;
}

/// Whether the current provider request uses the I2P route.
pub fn via_i2p() -> bool {
    VIA_I2P.try_with(|&i2p| i2p).unwrap_or(false)
}

// The shared response reader also runs outside provider searches, e.g. for widgets.
pub fn retry_after(value: &str) {
    let delay = value
        .parse::<u64>()
        .map(Duration::from_secs)
        .ok()
        .or_else(|| {
            httpdate::parse_http_date(value)
                .ok()?
                .duration_since(SystemTime::now())
                .ok()
        });
    if let Some(delay) = delay {
        let _ = RETRY_AFTER.try_with(|cell| cell.set(delay));
    }
}

impl Cooldown {
    fn reserve(&mut self, route: Route, now: Instant) -> Result<(), &'static str> {
        let budget = self.budgets.entry(route).or_default();
        if budget.block.is_some_and(|(until, _)| now < until) {
            return Err("Temporarily paused after a provider block");
        }
        let burst = match route.0 {
            Provider::Brave => 1,
            Provider::Google | Provider::Startpage | Provider::Yahoo => 2,
            _ => 4,
        };
        budget
            .starts
            .retain(|start| now.duration_since(*start) < Duration::from_secs(1));
        if budget.starts.len() >= burst {
            return Err("Provider request budget reached");
        }
        budget.starts.push_back(now);
        Ok(())
    }

    fn observe(&mut self, route: Route, outcome: &Batch, now: Instant, retry: Duration) {
        let budget = self.budgets.entry(route).or_default();
        let seconds = match outcome {
            Ok(_) => {
                if budget.block.is_some_and(|(until, _)| now >= until) {
                    budget.block = None;
                }
                return;
            }
            Err("Rate limited" | "Access denied") => 60,
            Err(
                "Search provider challenge"
                | "Yahoo requires browser verification"
                | "Yahoo requires browser consent",
            ) => 120,
            Err("Provider unavailable") if !retry.is_zero() => 1,
            _ => return,
        };
        let (until, strikes) = budget.block.unwrap_or((now, 0));
        let delay = Duration::from_secs((seconds << strikes).min(900)).max(retry);
        let next = now
            .checked_add(delay)
            .unwrap_or_else(|| now + Duration::from_hours(24));
        budget.block = Some((until.max(next), (strikes + 1).min(4)));
    }

    fn store(&mut self, key: Key, result: &Batch, until: Instant) -> bool {
        let Ok(hits) = result else { return false };
        if hits.is_empty() || self.cache.len() >= 64 {
            return false;
        }
        // Bound retained text even when a provider returns very long URLs.
        let bytes: usize = hits
            .iter()
            .map(|hit| {
                hit.title.len()
                    + hit.snippet.len()
                    + hit.url.as_str().len()
                    + hit.preview.as_ref().map_or(0, |url| url.as_str().len())
            })
            .sum();
        if bytes > 256 * 1024 {
            return false;
        }
        self.cache.insert(key, (until, hits.clone()));
        true
    }

    pub async fn request(
        state: Arc<Mutex<Self>>,
        route: Route,
        query: Query<'_>,
        ttl: Duration,
        fetch: impl Future<Output = Batch> + Send + 'static,
    ) -> Batch {
        let key = Key {
            route,
            text: query.text.to_owned(),
            category: query.category,
            page: query.page,
            limit: query.limit,
        };
        let mut guard = state.lock().await;
        let now = Instant::now();
        if let Some((until, hits)) = guard.cache.get(&key)
            && now < *until
        {
            return Ok(hits.clone());
        }
        let mut receiver = if let Some(sender) = guard
            .pending
            .get(&key)
            .and_then(broadcast::WeakSender::upgrade)
        {
            sender.subscribe()
        } else {
            guard.reserve(route, now)?;
            let (sender, receiver) = broadcast::channel(1);
            guard.pending.retain(|_, tx| tx.strong_count() != 0);
            guard.pending.insert(key.clone(), sender.downgrade());
            let shared = Arc::clone(&state);
            tokio::spawn(async move {
                let work = async {
                    let result = tokio::time::timeout(query.timeout, fetch)
                        .await
                        .unwrap_or(Err("Timed out"));
                    (result, RETRY_AFTER.with(Cell::get))
                };
                let (result, retry) = tokio::select! {
                    output = VIA_I2P.scope(route.1, RETRY_AFTER.scope(Cell::new(Duration::ZERO), work)) => output,
                    () = sender.closed() => (Err("Slow response"), Duration::ZERO),
                };
                let mut guard = shared.lock().await;
                guard.pending.remove(&key);
                let now = Instant::now();
                guard.observe(route, &result, now, retry);
                let stored = !ttl.is_zero() && guard.store(key, &result, now + ttl);
                drop(guard);
                if stored {
                    let weak = Arc::downgrade(&shared);
                    tokio::spawn(async move {
                        tokio::time::sleep_until(now + ttl).await;
                        if let Some(state) = weak.upgrade() {
                            state
                                .lock()
                                .await
                                .cache
                                .retain(|_, (until, _)| Instant::now() < *until);
                        }
                    });
                }
                let _ = sender.send(result);
            });
            receiver
        };
        drop(guard);
        receiver.recv().await.unwrap_or(Err("Provider unavailable"))
    }
}

#[cfg(all(test, prism_local_tests))]
mod tests {
    include!("../../tests/rust/cooldown.rs");
}
