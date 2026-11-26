use std::path::PathBuf;

/// Default XDG config file: `$XDG_CONFIG_HOME/overglot/config.toml` or
/// `~/.config/overglot/config.toml`.
pub fn default_config_path() -> PathBuf {
    config_path_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

pub fn config_path_from(
    xdg_config_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> PathBuf {
    let base = xdg_config_home
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| {
            home.map(PathBuf::from)
                .filter(|path| !path.as_os_str().is_empty())
                .map(|home| home.join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("overglot").join("config.toml")
}

/// Default translation cache file: `$XDG_CACHE_HOME/overglot/translations.jsonl`
/// or `~/.cache/overglot/translations.jsonl`. Returns `None` when neither
/// variable is usable, so callers can run without persistence instead of
/// writing into an arbitrary directory.
pub fn default_translation_cache_path() -> Option<PathBuf> {
    translation_cache_path_from(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"))
}

pub fn translation_cache_path_from(
    xdg_cache_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let base = xdg_cache_home
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| {
            home.map(PathBuf::from)
                .filter(|path| !path.as_os_str().is_empty())
                .map(|home| home.join(".cache"))
        })?;
    Some(base.join("overglot").join("translations.jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_xdg_home_wins() {
        assert_eq!(
            translation_cache_path_from(Some("/tmp/xdg".into()), Some("/home/user".into())),
            Some(PathBuf::from("/tmp/xdg/overglot/translations.jsonl"))
        );
    }

    #[test]
    fn cache_home_is_the_fallback() {
        assert_eq!(
            translation_cache_path_from(None, Some("/home/user".into())),
            Some(PathBuf::from(
                "/home/user/.cache/overglot/translations.jsonl"
            ))
        );
    }

    #[test]
    fn cache_empty_values_are_ignored() {
        assert_eq!(
            translation_cache_path_from(Some("".into()), Some("/home/user".into())),
            Some(PathBuf::from(
                "/home/user/.cache/overglot/translations.jsonl"
            ))
        );
        assert_eq!(
            translation_cache_path_from(Some("".into()), Some("".into())),
            None
        );
    }

    #[test]
    fn cache_without_a_home_is_none() {
        assert_eq!(translation_cache_path_from(None, None), None);
    }

    #[test]
    fn xdg_config_home_wins() {
        assert_eq!(
            config_path_from(Some("/tmp/xdg".into()), Some("/home/user".into())),
            PathBuf::from("/tmp/xdg/overglot/config.toml")
        );
    }

    #[test]
    fn home_is_the_fallback() {
        assert_eq!(
            config_path_from(None, Some("/home/user".into())),
            PathBuf::from("/home/user/.config/overglot/config.toml")
        );
    }

    #[test]
    fn empty_values_are_ignored() {
        assert_eq!(
            config_path_from(Some("".into()), Some("/home/user".into())),
            PathBuf::from("/home/user/.config/overglot/config.toml")
        );
    }
}
