//! Manual verification helper. Seeds a throw-away config directory with a key
//! and completed setup flags, without touching the real user config.
//!
//! ```sh
//! OVERGLOT_LIVE_CONFIG_DIR=/tmp/overglot-live \
//! DEEPSEEK_API_KEY="$(cat key-file)" \
//!   cargo test -p overglot-settings --test live -- --ignored --nocapture
//! ```

use std::{env, path::PathBuf};

use overglot_core::SecretString;
use overglot_settings::Config;

#[test]
#[ignore = "manual live verification helper; requires OVERGLOT_LIVE_CONFIG_DIR and DEEPSEEK_API_KEY"]
fn seed_live_config() {
    let root = env::var_os("OVERGLOT_LIVE_CONFIG_DIR").expect("set OVERGLOT_LIVE_CONFIG_DIR");
    let key = env::var("DEEPSEEK_API_KEY").expect("set DEEPSEEK_API_KEY");
    let mut config = Config::default();
    config.setup.region_confirmed = true;
    config.setup.languages_confirmed = true;
    config.translation.deepseek.api_key = Some(SecretString::new(key));
    config.general.game_notes =
        "Persona 5 Royal / GTA San Andreas. Keep character names consistent.".into();
    let path = PathBuf::from(root).join("overglot/config.toml");
    config.save(&path).expect("save live config");
    println!("wrote {}", path.display());
}
