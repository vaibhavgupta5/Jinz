//! Needs Redis/Valkey: TEST_REDIS_URL or redis://127.0.0.1:63791 (the jinz-valkey container).
//! Skips with a message when none is reachable.

use bullmq::options::WorkerOptions;
use bullmq::types::BackoffStrategy;
use bullmq::{Error, Job, Worker};
use jinz_queue::{enqueue, open_queue, worker_options, JobEnvelope};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

fn url() -> String {
    std::env::var("TEST_REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:63791".into())
}

async fn reachable() -> bool {
    match tokio::time::timeout(
        Duration::from_secs(2),
        tokio::net::TcpStream::connect(url().trim_start_matches("redis://")),
    )
    .await
    {
        Ok(Ok(_)) => true,
        _ => {
            eprintln!("SKIPPING: no Redis at {}. Start one with `docker run -p 63791:6379 valkey/valkey:8`.", url());
            false
        }
    }
}

fn unique(name: &str) -> String {
    format!("{name}-{}", Uuid::now_v7().simple())
}

fn env(key: &str) -> JobEnvelope<serde_json::Value> {
    JobEnvelope {
        org_id: Uuid::now_v7(),
        idempotency_key: key.into(),
        payload: serde_json::json!({"n": 1}),
    }
}

async fn wait_for(cond: impl Fn() -> bool, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if cond() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    cond()
}

#[tokio::test]
async fn delayed_job_runs_on_time() {
    if !reachable().await {
        return;
    }
    let name = unique("delay");
    let queue = open_queue(&name, &url()).await.unwrap();
    let fired: Arc<std::sync::Mutex<Option<Instant>>> = Arc::default();
    let f = fired.clone();
    let worker = Worker::with_options(
        &name,
        move |_job: Job, _t| {
            let f = f.clone();
            async move {
                *f.lock().unwrap() = Some(Instant::now());
                Ok(serde_json::json!({}))
            }
        },
        worker_options(&url(), 2),
    )
    .await
    .unwrap();

    let start = Instant::now();
    enqueue(
        &queue,
        "t",
        &env("delay-1"),
        Some(Duration::from_millis(1500)),
    )
    .await
    .unwrap();
    assert!(
        wait_for(|| fired.lock().unwrap().is_some(), 6).await,
        "job never ran"
    );
    let took = fired.lock().unwrap().unwrap().duration_since(start);
    assert!(
        took >= Duration::from_millis(1400),
        "ran too early: {took:?}"
    );
    assert!(
        took <= Duration::from_millis(2500),
        "ran too late: {took:?}"
    );
    worker.close(2000).await.unwrap();
    queue.close().await;
}

#[tokio::test]
async fn failed_job_retries_with_backoff_then_succeeds() {
    if !reachable().await {
        return;
    }
    let name = unique("retry");
    let queue = open_queue(&name, &url()).await.unwrap();
    let calls = Arc::new(AtomicU32::new(0));
    let done = Arc::new(AtomicU32::new(0));
    let (c, d) = (calls.clone(), done.clone());
    let worker = Worker::with_options(
        &name,
        move |_job: Job, _t| {
            let (c, d) = (c.clone(), d.clone());
            async move {
                let n = c.fetch_add(1, Ordering::SeqCst) + 1;
                if n < 3 {
                    Err(Error::ProcessingError(format!("attempt {n} fails")))
                } else {
                    d.fetch_add(1, Ordering::SeqCst);
                    Ok(serde_json::json!({}))
                }
            }
        },
        WorkerOptions {
            ..worker_options(&url(), 1)
        },
    )
    .await
    .unwrap();

    let start = Instant::now();
    queue
        .add("t", env("retry-1"))
        .attempts(3)
        .backoff(BackoffStrategy::Fixed(400))
        .await
        .unwrap();
    assert!(
        wait_for(|| done.load(Ordering::SeqCst) == 1, 8).await,
        "never succeeded"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    // Two retries at 400 ms each.
    assert!(
        start.elapsed() >= Duration::from_millis(800),
        "backoff was skipped: {:?}",
        start.elapsed()
    );
    worker.close(2000).await.unwrap();
    queue.close().await;
}

#[tokio::test]
async fn same_job_id_runs_once() {
    if !reachable().await {
        return;
    }
    let name = unique("dedupe");
    let queue = open_queue(&name, &url()).await.unwrap();
    let calls = Arc::new(AtomicU32::new(0));
    let c = calls.clone();
    let worker = Worker::with_options(
        &name,
        move |_job: Job, _t| {
            let c = c.clone();
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok(serde_json::json!({}))
            }
        },
        worker_options(&url(), 2),
    )
    .await
    .unwrap();

    let e = env("same-id");
    enqueue(&queue, "t", &e, None).await.unwrap();
    enqueue(&queue, "t", &e, None).await.unwrap();
    assert!(wait_for(|| calls.load(Ordering::SeqCst) >= 1, 5).await);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "duplicate enqueue ran twice"
    );
    worker.close(2000).await.unwrap();
    queue.close().await;
}
