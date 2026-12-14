use crate::http_client::{
    RequestExecutionContext, execute_http_request_with_client, get_or_build_client,
};
use crate::models::ApiRequest;
use crate::variables::interpolate;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

#[derive(Debug, Clone)]
pub struct LoadTestConfig {
    pub total_requests: usize,
    pub concurrency: usize,
}

impl Default for LoadTestConfig {
    fn default() -> Self {
        Self {
            total_requests: 1_000,
            concurrency: 100,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadTestProgress {
    pub completed: usize,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub elapsed_ms: u64,
    pub current_rps: f64,
}

#[derive(Debug, Clone)]
pub struct LoadTestReport {
    pub total_requested: usize,
    pub completed: usize,
    pub succeeded_2xx_3xx: usize,
    pub status_4xx_5xx: usize,
    pub network_errors: usize,
    pub cancelled: bool,
    pub total_duration_ms: u64,
    pub requests_per_sec: f64,
    pub total_bytes: usize,
    pub mb_per_sec: f64,
    pub min_ms: f64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub status_counts: BTreeMap<u16, usize>,
    pub error_counts: BTreeMap<String, usize>,
    pub histogram: Vec<(String, usize)>,
}

#[derive(Debug, Clone)]
pub enum LoadTestEvent {
    Progress(LoadTestProgress),
    Finished(LoadTestReport),
    Failed(String),
}

struct SingleSample {
    latency_us: u64,
    status: Option<u16>,
    bytes: usize,
    error: Option<String>,
}

/// Safety upper bound to prevent accidental OOM from extreme load-test configurations.
pub const MAX_LOAD_TEST_REQUESTS: usize = 100_000;

/// Runs a full async load test and returns the statistical `LoadTestReport`.
/// Optionally pushes live `LoadTestEvent::Progress` updates via `event_tx`.
pub async fn run_load_test(
    req: ApiRequest,
    ctx: RequestExecutionContext,
    config: LoadTestConfig,
    cancel_flag: Arc<AtomicBool>,
    event_tx: Option<std_mpsc::Sender<LoadTestEvent>>,
    repaint_ctx: Option<egui::Context>,
) -> Result<LoadTestReport, String> {
    if req.method.is_websocket() {
        return Err(
            "Load testing supports HTTP/HTTPS/GraphQL requests (not WebSocket).".to_string(),
        );
    }
    let total = config.total_requests.clamp(1, MAX_LOAD_TEST_REQUESTS);
    let concurrency = config.concurrency.clamp(1, total).min(2000);

    let proxy_url = interpolate(req.settings.proxy_url.trim(), &ctx.variables);
    let client = get_or_build_client(&req.settings, &proxy_url, concurrency.min(512))?;

    let sem = Arc::new(Semaphore::new(concurrency));
    let completed = Arc::new(AtomicUsize::new(0));
    let succeeded = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();

    // Background progress ticker for smooth UI updates
    let ticker_cancel = Arc::new(AtomicBool::new(false));
    let ticker_handle = if let Some(tx) = event_tx.clone() {
        let completed_c = completed.clone();
        let succeeded_c = succeeded.clone();
        let failed_c = failed.clone();
        let stop_c = ticker_cancel.clone();
        let repaint_c = repaint_ctx.clone();
        Some(tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(60));
            while !stop_c.load(Ordering::Relaxed) {
                interval.tick().await;
                let done = completed_c.load(Ordering::Relaxed);
                let elapsed_ms = start.elapsed().as_millis() as u64;
                let secs = start.elapsed().as_secs_f64().max(0.001);
                let _ = tx.send(LoadTestEvent::Progress(LoadTestProgress {
                    completed: done,
                    total,
                    succeeded: succeeded_c.load(Ordering::Relaxed),
                    failed: failed_c.load(Ordering::Relaxed),
                    elapsed_ms,
                    current_rps: done as f64 / secs,
                }));
                if let Some(ctx) = &repaint_c {
                    ctx.request_repaint();
                }
            }
        }))
    } else {
        None
    };

    let req_arc = Arc::new(req);
    let ctx_arc = Arc::new(ctx);
    let mut handles = Vec::with_capacity(total);

    for _ in 0..total {
        if cancel_flag.load(Ordering::Relaxed) {
            break;
        }
        let permit = match sem.clone().acquire_owned().await {
            Ok(p) => p,
            Err(_) => break,
        };
        if cancel_flag.load(Ordering::Relaxed) {
            drop(permit);
            break;
        }

        let client_c = client.clone();
        let req_c = req_arc.clone();
        let ctx_c = ctx_arc.clone();
        let completed_c = completed.clone();
        let succeeded_c = succeeded.clone();
        let failed_c = failed.clone();

        handles.push(tokio::spawn(async move {
            let _permit = permit;
            let t0 = Instant::now();
            let res =
                execute_http_request_with_client(&client_c, (*req_c).clone(), (*ctx_c).clone())
                    .await;
            let latency_us = t0.elapsed().as_micros() as u64;

            let sample = match res {
                Ok(resp) => {
                    if resp.status < 400 {
                        succeeded_c.fetch_add(1, Ordering::Relaxed);
                    } else {
                        failed_c.fetch_add(1, Ordering::Relaxed);
                    }
                    SingleSample {
                        latency_us,
                        status: Some(resp.status),
                        bytes: resp.size_bytes,
                        error: None,
                    }
                }
                Err(err) => {
                    failed_c.fetch_add(1, Ordering::Relaxed);
                    SingleSample {
                        latency_us,
                        status: None,
                        bytes: 0,
                        error: Some(err),
                    }
                }
            };
            completed_c.fetch_add(1, Ordering::Relaxed);
            sample
        }));
    }

    let mut samples = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(sample) = h.await {
            samples.push(sample);
        }
    }

    ticker_cancel.store(true, Ordering::Relaxed);
    if let Some(th) = ticker_handle {
        th.abort();
    }

    let total_elapsed = start.elapsed();
    let report = build_report(
        total,
        samples,
        total_elapsed,
        cancel_flag.load(Ordering::Relaxed),
    );

    if let Some(tx) = event_tx {
        let _ = tx.send(LoadTestEvent::Finished(report.clone()));
        if let Some(ctx) = repaint_ctx {
            ctx.request_repaint();
        }
    }

    Ok(report)
}

fn build_report(
    total_requested: usize,
    samples: Vec<SingleSample>,
    elapsed: Duration,
    cancelled: bool,
) -> LoadTestReport {
    let completed = samples.len();
    let total_duration_ms = elapsed.as_millis() as u64;
    let secs = elapsed.as_secs_f64().max(0.000_001);

    let mut latencies_ms: Vec<f64> = Vec::with_capacity(completed);
    let mut status_counts: BTreeMap<u16, usize> = BTreeMap::new();
    let mut error_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut succeeded_2xx_3xx = 0usize;
    let mut status_4xx_5xx = 0usize;
    let mut network_errors = 0usize;
    let mut total_bytes = 0usize;

    for s in samples {
        latencies_ms.push(s.latency_us as f64 / 1000.0);
        total_bytes += s.bytes;
        match s.status {
            Some(code) => {
                *status_counts.entry(code).or_insert(0) += 1;
                if code < 400 {
                    succeeded_2xx_3xx += 1;
                } else {
                    status_4xx_5xx += 1;
                }
            }
            None => {
                network_errors += 1;
                let msg = s.error.unwrap_or_else(|| "Erro desconhecido".to_string());
                // Trim noisy dynamic ports/URLs to keep error grouping readable
                let short: String = msg.chars().take(90).collect();
                *error_counts.entry(short).or_insert(0) += 1;
            }
        }
    }

    latencies_ms.sort_by(|a, b| a.total_cmp(b));

    let min_ms = latencies_ms.first().copied().unwrap_or(0.0);
    let max_ms = latencies_ms.last().copied().unwrap_or(0.0);
    let avg_ms = if latencies_ms.is_empty() {
        0.0
    } else {
        latencies_ms.iter().sum::<f64>() / latencies_ms.len() as f64
    };

    let p50_ms = percentile(&latencies_ms, 50.0);
    let p90_ms = percentile(&latencies_ms, 90.0);
    let p95_ms = percentile(&latencies_ms, 95.0);
    let p99_ms = percentile(&latencies_ms, 99.0);

    let histogram = build_histogram(&latencies_ms, 8);

    LoadTestReport {
        total_requested,
        completed,
        succeeded_2xx_3xx,
        status_4xx_5xx,
        network_errors,
        cancelled,
        total_duration_ms,
        requests_per_sec: completed as f64 / secs,
        total_bytes,
        mb_per_sec: (total_bytes as f64 / (1024.0 * 1024.0)) / secs,
        min_ms,
        avg_ms,
        p50_ms,
        p90_ms,
        p95_ms,
        p99_ms,
        max_ms,
        status_counts,
        error_counts,
        histogram,
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((p / 100.0) * (sorted.len().saturating_sub(1) as f64)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn build_histogram(sorted: &[f64], num_buckets: usize) -> Vec<(String, usize)> {
    if sorted.is_empty() || num_buckets == 0 {
        return Vec::new();
    }
    let min = sorted[0];
    let max = sorted[sorted.len() - 1];
    let span = (max - min).max(0.1);
    let step = span / num_buckets as f64;

    let mut counts = vec![0usize; num_buckets];
    for &v in sorted {
        let b = (((v - min) / step).floor() as usize).min(num_buckets - 1);
        counts[b] += 1;
    }

    counts
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let lo = min + i as f64 * step;
            let hi = min + (i + 1) as f64 * step;
            (format!("{lo:.1}–{hi:.1} ms"), c)
        })
        .collect()
}
