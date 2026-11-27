//! Real streaming latency measurement. Requires a provider key.
//!
//! ```sh
//! OVERGLOT_TRANSLATION_API_KEY="$(cat key-file)" \
//!   cargo test -p overglot-translation --test real_openai_stream -- --ignored --nocapture
//! ```

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use overglot_core::{Language, TranslationContext, TranslationRequest, TranslationStyle};
use overglot_translation::{
    client::{OpenAiClient, OpenAiClientConfig, OpenAiPreset},
    credentials::resolve_api_key,
    prompt::PromptBuilder,
};

struct Line {
    id: &'static str,
    language: Language,
    text: &'static str,
}

fn lines() -> Vec<Line> {
    vec![
        Line {
            id: "ja_morgana",
            language: Language::Ja,
            text: "このワガハイを描こうってのか？ちゃんと素材の良さを引き出せよ？",
        },
        Line {
            id: "ja_jose",
            language: Language::Ja,
            text: "ボクは人間を勉強しなきゃいけなくて、あの花をいっぱい集めたいんだ。",
        },
        Line {
            id: "ja_wait",
            language: Language::Ja,
            text: "待って！まだ話は終わってないよ。",
        },
        Line {
            id: "en_yongen",
            language: Language::En,
            text: "Yongen-Jaya Backstreets",
        },
        Line {
            id: "en_shibuya",
            language: Language::En,
            text: "Shibuya Central Street",
        },
    ]
}

#[tokio::test]
#[ignore = "requires OVERGLOT_TRANSLATION_API_KEY or DEEPSEEK_API_KEY"]
async fn measure_streaming_ttft_and_total_latency() {
    let api_key = resolve_api_key(None).expect("set a provider key");
    let client = OpenAiClient::new(
        OpenAiClientConfig {
            timeout: Duration::from_secs(20),
            max_retries: 1,
            stream: true,
            preset: OpenAiPreset::DeepSeek,
            ..OpenAiClientConfig::default()
        },
        Some(api_key),
    )
    .expect("client");
    client.warmup().await.expect("warmup");

    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut ttft_samples = Vec::new();
    let mut total_samples = Vec::new();

    println!("| line | ttft ms | total ms | deltas | chars | text |");
    println!("|---|---:|---:|---:|---:|---|");
    for line in lines() {
        let context = TranslationContext::new(Vec::new(), "", "ru").unwrap();
        let request = TranslationRequest::new(line.text, context, 1).unwrap();
        let messages = prompt.build_messages(&request, line.language);

        let started = Instant::now();
        let first = Arc::new(Mutex::new(None));
        let first_for_sink = first.clone();
        let deltas = Arc::new(AtomicUsize::new(0));
        let deltas_for_sink = deltas.clone();
        let sink = move |_delta: &str| {
            let elapsed = started.elapsed().as_millis() as u64;
            let mut first = first_for_sink.lock().unwrap();
            if first.is_none() {
                *first = Some(elapsed);
            }
            deltas_for_sink.fetch_add(1, Ordering::Relaxed);
        };

        let completion = client
            .chat_stream(messages, &sink)
            .await
            .expect("streamed translation");
        let total_ms = started.elapsed().as_millis() as u64;
        let ttft_ms = first.lock().unwrap().unwrap_or(total_ms);
        ttft_samples.push(ttft_ms);
        total_samples.push(total_ms);
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            line.id,
            ttft_ms,
            total_ms,
            deltas.load(Ordering::Relaxed),
            completion.text.chars().count(),
            completion.text.replace('|', "\\|")
        );
    }

    ttft_samples.sort_unstable();
    total_samples.sort_unstable();
    let percentile =
        |samples: &[u64], p: usize| samples[(samples.len() * p).div_ceil(100).saturating_sub(1)];
    println!(
        "\nrequests={} ttft p50={}ms p95={}ms total p50={}ms p95={}ms",
        ttft_samples.len(),
        percentile(&ttft_samples, 50),
        percentile(&ttft_samples, 95),
        percentile(&total_samples, 50),
        percentile(&total_samples, 95),
    );
}
