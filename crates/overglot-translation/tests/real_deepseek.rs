//! Real-provider smoke test. Ignored by default; run with a key:
//!
//! DEEPSEEK_API_KEY="sk-..." cargo test -p overglot-translation \
//!   --test real_deepseek -- --ignored --nocapture

use std::time::Duration;

use overglot_core::{
    SecretString, TranslationContext, TranslationRequest, TranslationStyle, Translator,
};
use overglot_translation::client::{OpenAiClient, OpenAiClientConfig};
use overglot_translation::credentials::resolve_api_key;
use overglot_translation::prompt::PromptBuilder;
use overglot_translation::translator::OpenAiTranslator;

#[tokio::test]
#[ignore = "requires DEEPSEEK_API_KEY"]
async fn real_deepseek_translation_smoke() {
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

    let translator =
        OpenAiTranslator::new(client, PromptBuilder::new(3, 20, TranslationStyle::Neutral));
    let context = TranslationContext::new(vec![], "Game: Persona 5 Royal", "ru").unwrap();
    let request = TranslationRequest::new("こんにちは、世界。", context, 1).unwrap();
    let translation = translator.translate(&request).await.expect("translation");
    println!("real DeepSeek translation: {translation:?}");
    assert!(!translation.trim().is_empty());
    assert_ne!(translation, "こんにちは、世界。");
    assert_eq!(translator.client().model(), "deepseek-flash");
}
