//! Job queues on BullMQ (official Rust port). Redis or Valkey 6.2+.
//! Queue names are in `names`; job payloads always travel inside a `JobEnvelope`.

pub use bullmq::{Error, Job, Queue, Worker};

use bullmq::options::{QueueOptions, RedisConnectionOptions, WorkerOptions};
use bullmq::types::BackoffStrategy;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

pub mod names {
    pub const WA_CONTROL: &str = "wa-control";
    pub const WA_INBOUND: &str = "wa-inbound";
    pub const WA_MEDIA: &str = "wa-media";
    pub const CAMPAIGNS: &str = "campaigns";
    pub const CALLS_DIAL: &str = "calls-dial";
    pub const CALL_POST: &str = "call-post";
    pub const AUTOMATIONS: &str = "automations";
    pub const IMPORTS: &str = "imports";
    pub const DND_CHECK: &str = "dnd-check";
    pub const TTS_RENDER: &str = "tts-render";
    pub const AUDIO_PROCESS: &str = "audio-process";
    pub const BILLING: &str = "billing";
    pub const WEBHOOKS_OUT: &str = "webhooks-out";

    /// WhatsApp sends use one queue per account so each number is paced on its own.
    pub fn wa_send(account_id: &uuid::Uuid) -> String {
        format!("wa-send-{account_id}")
    }
}

/// Every job carries its org and an idempotency key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobEnvelope<T> {
    pub org_id: Uuid,
    pub idempotency_key: String,
    pub payload: T,
}

/// Defaults from the spec: 5 attempts, exponential backoff from 10 s.
pub const DEFAULT_ATTEMPTS: u32 = 5;
pub const DEFAULT_BACKOFF_MS: u64 = 10_000;

fn connection(url: &str) -> RedisConnectionOptions {
    RedisConnectionOptions::new().url(url)
}

pub async fn open_queue(name: &str, redis_url: &str) -> Result<Queue, Error> {
    Queue::with_options(
        name,
        QueueOptions {
            connection: connection(redis_url),
            ..Default::default()
        },
    )
    .await
}

pub fn worker_options(redis_url: &str, concurrency: usize) -> WorkerOptions {
    WorkerOptions {
        connection: connection(redis_url),
        concurrency,
        ..Default::default()
    }
}

/// Add a job with the default retry policy. With `job_id` set, adding the same id twice
/// does nothing the second time, which is how we make enqueues idempotent.
pub async fn enqueue<T: Serialize>(
    queue: &Queue,
    job_name: &str,
    envelope: &JobEnvelope<T>,
    delay: Option<Duration>,
) -> Result<Job, Error> {
    let mut add = queue
        .add(job_name, envelope)
        .attempts(DEFAULT_ATTEMPTS)
        .backoff(BackoffStrategy::Exponential(DEFAULT_BACKOFF_MS))
        .job_id(envelope.idempotency_key.clone());
    if let Some(d) = delay {
        add = add.delay(d);
    }
    add.await
}
