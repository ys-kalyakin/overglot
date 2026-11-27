//! Real DeepSeek benchmark used to fill docs/spikes/deepseek.md.
//!
//! Run with:
//! DEEPSEEK_API_KEY="$(cat key-file)" cargo test -p overglot-translation \
//!   --test deepseek_bench -- --ignored --nocapture

use std::time::{Duration, Instant};

use overglot_core::{
    Language, SecretString, TranslationContext, TranslationRequest, TranslationStyle,
};
use overglot_translation::client::{OpenAiClient, OpenAiClientConfig};
use overglot_translation::credentials::resolve_api_key;
use overglot_translation::prompt::PromptBuilder;

struct Line {
    id: &'static str,
    language: Language,
    text: &'static str,
    context: &'static str,
}

fn lines() -> Vec<Line> {
    vec![
        Line {
            id: "ja_morgana",
            language: Language::Ja,
            text: "このワガハイを描こうってのか？ちゃんと素材の良さを引き出せよ？",
            context: "Persona 5 Royal. Speaker: Morgana. He is boastful and refers to himself as ワガハイ.",
        },
        Line {
            id: "ja_jose",
            language: Language::Ja,
            text: "ボクは人間を勉強しなきゃいけなくて、あの花をいっぱい集めたいんだ。",
            context: "Persona 5 Royal. Speaker: Jose. He is curious about humans and collects flowers.",
        },
        Line {
            id: "ja_wait",
            language: Language::Ja,
            text: "待って！まだ話は終わってないよ。",
            context: "Persona 5 Royal. A party member interrupts before the conversation ends.",
        },
        Line {
            id: "en_yongen",
            language: Language::En,
            text: "Yongen-Jaya Backstreets",
            context: "Persona 5 Royal. A location banner shown when entering the area.",
        },
        Line {
            id: "en_shibuya",
            language: Language::En,
            text: "Shibuya Central Street",
            context: "Persona 5 Royal. A location banner shown when entering the area.",
        },
    ]
}

fn previous(lines: &[Line], index: usize) -> Vec<overglot_core::ContextLine> {
    let start = index.saturating_sub(2);
    lines[start..index]
        .iter()
        .map(|line| overglot_core::ContextLine::new(line.text, format!("[{}]", line.id)).unwrap())
        .collect()
}

#[tokio::test]
#[ignore = "requires DEEPSEEK_API_KEY"]
async fn benchmark_deepseek_with_and_without_context() {
    let api_key = resolve_api_key(None).expect("set DEEPSEEK_API_KEY");
    let client = OpenAiClient::new(
        OpenAiClientConfig {
            timeout: Duration::from_secs(20),
            max_retries: 1,
            ..OpenAiClientConfig::default()
        },
        Some(SecretString::new(api_key.expose())),
    )
    .expect("client");
    client.warmup().await.expect("warmup");

    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let lines = lines();
    let modes = [("no-context", false), ("with-context", true)];
    let repeats = 3;

    println!("model={}", client.model());
    println!("| mode | line | run | latency ms | prompt | completion | total | translation |");
    println!("|---|---|---:|---:|---:|---:|---:|---|");

    let mut all_latencies = Vec::new();
    let mut prompt_tokens = 0u64;
    let mut completion_tokens = 0u64;

    for (mode_name, with_context) in modes {
        for (index, line) in lines.iter().enumerate() {
            let context = TranslationContext::new(
                if with_context {
                    previous(&lines, index)
                } else {
                    Vec::new()
                },
                if with_context { line.context } else { "" },
                "ru",
            )
            .unwrap();
            let request = TranslationRequest::new(line.text, context, 1).unwrap();
            let messages = prompt.build_messages(&request, line.language);
            for run in 1..=repeats {
                let started = Instant::now();
                let completion = client.chat(messages.clone()).await.expect("chat");
                let elapsed = started.elapsed().as_millis() as u64;
                let usage = completion.usage.clone().unwrap_or_default();
                prompt_tokens += usage.prompt_tokens;
                completion_tokens += usage.completion_tokens;
                all_latencies.push(elapsed);
                println!(
                    "| {mode_name} | {} | {run} | {elapsed} | {} | {} | {} | {} |",
                    line.id,
                    usage.prompt_tokens,
                    usage.completion_tokens,
                    usage.total_tokens,
                    completion.text.replace('|', "\\|")
                );
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
    }

    all_latencies.sort_unstable();
    let len = all_latencies.len();
    let p50 = all_latencies[len / 2];
    let p95 = all_latencies[(len * 95).div_ceil(100).saturating_sub(1)];
    let mean = all_latencies.iter().sum::<u64>() / len as u64;
    println!(
        "\nrequests={len} p50={p50}ms p95={p95}ms mean={mean}ms prompt_tokens={prompt_tokens} completion_tokens={completion_tokens}"
    );
}
