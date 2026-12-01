//! Local-engine reachability: whether the configured Ollama server answers
//! and which Bergamot model packages are installed. Diagnostics and the
//! settings window surface these states.

use std::{
    net::{TcpStream, ToSocketAddrs},
    sync::mpsc::{self, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use overglot_bergamot::BergamotModels;
use overglot_core::{EngineKind, Wake, WakingSender};

/// How often the runtime refreshes the local-engine states.
pub const PROBE_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalEngineState {
    /// Reachability of the configured Ollama server, when the chain has one.
    pub ollama: Option<EngineHealth>,
    /// Bergamot reachability per requested pair (`ja-ru`), with every package
    /// the catalog plan needs.
    pub bergamot_plans: Vec<BergamotPlanHealth>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BergamotPlanHealth {
    /// The requested pair (`ja-ru`).
    pub pair: String,
    /// The plan's packages in translation order: the leg pair and its state.
    pub packages: Vec<(String, BergamotPackageHealth)>,
    /// Every planned package is installed and verified.
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineHealth {
    /// The server accepted a connection.
    Reachable,
    /// The server refused, did not answer, or the address is unusable.
    Unreachable(String),
    /// Not probed yet.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BergamotPackageHealth {
    /// Installed and verified for the pair.
    Installed,
    /// The pair has no installed package.
    Missing,
    /// The pair is not in the registry at all.
    Unavailable,
}

/// Checks that something accepts TCP connections at the Ollama host. A
/// successful connect is the reachability signal; the HTTP API adds
/// availability details (`OllamaClient::list_models`).
pub fn probe_ollama_host(host: &str, timeout: Duration) -> EngineHealth {
    let address = match socket_address(host) {
        Ok(address) => address,
        Err(error) => return EngineHealth::Unreachable(error),
    };
    match TcpStream::connect_timeout(&address, timeout) {
        Ok(_) => EngineHealth::Reachable,
        Err(error) => EngineHealth::Unreachable(error.to_string()),
    }
}

/// Runs one reachability check off the caller's thread. Used by UI actions
/// that must not freeze while the connect timeout elapses.
pub fn probe_ollama_async(host: String, timeout: Duration) -> mpsc::Receiver<EngineHealth> {
    let (sender, receiver) = mpsc::channel();
    let worker = sender.clone();
    let spawned = thread::Builder::new()
        .name("overglot-ollama-check".into())
        .spawn(move || {
            let _ = worker.send(probe_ollama_host(&host, timeout));
        });
    if let Err(error) = spawned {
        let _ = sender.send(EngineHealth::Unreachable(format!(
            "could not start health check: {error}"
        )));
    }
    receiver
}

/// Resolves an `http(s)://host[:port]` address to the first socket address,
/// defaulting the port to 11434 like the Ollama server does.
fn socket_address(host: &str) -> Result<std::net::SocketAddr, String> {
    let rest = host
        .strip_prefix("http://")
        .or_else(|| host.strip_prefix("https://"))
        .unwrap_or(host);
    let rest = rest.trim_end_matches('/');
    let with_port = if rest
        .rsplit(':')
        .next()
        .is_some_and(|last| last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty())
    {
        rest.to_owned()
    } else {
        format!("{rest}:11434")
    };
    with_port
        .to_socket_addrs()
        .map_err(|error| format!("could not resolve {rest}: {error}"))?
        .next()
        .ok_or_else(|| format!("no address for {rest}"))
}

/// The package ids the catalog requires for each pair the pipeline can
/// recognize (`ja`/`en` into `target_language`), in translation order.
/// Unavailable pairs are omitted.
pub(crate) fn bergamot_package_ids(
    models: &BergamotModels,
    target_language: &str,
) -> Vec<(String, Vec<String>)> {
    let target = target_language.trim();
    let mut packages = Vec::new();
    for source in ["ja", "en"] {
        let pair = format!("{source}-{target}");
        let ids: Vec<String> = models
            .package_plan(&pair)
            .package_ids()
            .into_iter()
            .map(str::to_owned)
            .collect();
        if !ids.is_empty() {
            packages.push((pair, ids));
        }
    }
    packages
}

/// Caches Ollama reachability and probes it on a background thread so the
/// runtime loop never waits for a TCP connect or name resolution.
pub struct OllamaProbe {
    interval: Duration,
    last_host: Option<String>,
    cached: Option<(String, EngineHealth)>,
    receiver: Option<mpsc::Receiver<(String, EngineHealth)>>,
    in_flight: Option<String>,
    last_started: Option<Instant>,
    wake: Wake,
}

impl Default for OllamaProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl OllamaProbe {
    pub fn new() -> Self {
        Self::with_wake(Wake::default())
    }

    pub fn with_wake(wake: Wake) -> Self {
        Self {
            interval: PROBE_INTERVAL,
            last_host: None,
            cached: None,
            receiver: None,
            in_flight: None,
            last_started: None,
            wake,
        }
    }

    #[cfg(test)]
    pub fn with_interval(interval: Duration) -> Self {
        Self {
            interval,
            ..Self::new()
        }
    }

    /// Returns the cached state immediately and starts one background probe
    /// when the cadence allows it. A changed host discards prior state.
    pub fn state(&mut self, host: &str) -> EngineHealth {
        if self.last_host.as_deref() != Some(host) {
            self.last_host = Some(host.to_owned());
            self.cached = None;
            self.receiver = None;
            self.in_flight = None;
            self.last_started = None;
        }
        self.receive();
        let due = self
            .last_started
            .is_none_or(|started| started.elapsed() >= self.interval);
        if self.in_flight.is_none() && due {
            self.start(host);
        }
        self.cached
            .as_ref()
            .filter(|(cached_host, _)| cached_host == host)
            .map(|(_, health)| health.clone())
            .unwrap_or(EngineHealth::Unknown)
    }

    fn receive(&mut self) {
        let result = self.receiver.as_ref().map(mpsc::Receiver::try_recv);
        match result {
            Some(Ok((host, health))) => {
                if self.in_flight.as_deref() == Some(host.as_str()) {
                    self.cached = Some((host, health));
                    self.in_flight = None;
                    self.receiver = None;
                }
            }
            Some(Err(TryRecvError::Empty)) | None => {}
            Some(Err(TryRecvError::Disconnected)) => {
                if let Some(host) = self.in_flight.take() {
                    self.cached = Some((
                        host,
                        EngineHealth::Unreachable("health check stopped".into()),
                    ));
                }
                self.receiver = None;
            }
        }
    }

    fn start(&mut self, host: &str) {
        let (sender, receiver) = mpsc::channel();
        let sender = WakingSender::new(sender, self.wake.clone());
        self.receiver = Some(receiver);
        self.in_flight = Some(host.to_owned());
        self.last_started = Some(Instant::now());
        let target = host.to_owned();
        let spawned = thread::Builder::new()
            .name("overglot-ollama-probe".into())
            .spawn(move || {
                let health = probe_ollama_host(&target, Duration::from_secs(1));
                let _ = sender.send((target, health));
            });
        if let Err(error) = spawned {
            self.receiver = None;
            self.in_flight = None;
            self.cached = Some((
                host.to_owned(),
                EngineHealth::Unreachable(format!("could not start health check: {error}")),
            ));
        }
    }
}

/// Builds the local-engine state for the configured chain.
pub fn local_engine_state(
    engines: &[EngineKind],
    ollama: Option<EngineHealth>,
    bergamot_models: &BergamotModels,
    target_language: &str,
) -> LocalEngineState {
    let mut state = LocalEngineState::default();
    for kind in engines {
        match kind {
            EngineKind::Ollama => {
                state.ollama = Some(ollama.clone().unwrap_or(EngineHealth::Unknown));
            }
            EngineKind::Bergamot => {
                for source in ["ja", "en"] {
                    let pair = format!("{source}-{target_language}");
                    let plan = bergamot_models.package_plan(&pair);
                    let packages: Vec<(String, BergamotPackageHealth)> = plan
                        .packages()
                        .into_iter()
                        .map(|(leg_pair, _)| {
                            let health = match bergamot_models.status(leg_pair) {
                                overglot_bergamot::PackageStatus::Ready => {
                                    BergamotPackageHealth::Installed
                                }
                                _ if bergamot_models.registry().package(leg_pair).is_some() => {
                                    BergamotPackageHealth::Missing
                                }
                                _ => BergamotPackageHealth::Unavailable,
                            };
                            (leg_pair.to_owned(), health)
                        })
                        .collect();
                    if packages.is_empty() {
                        continue;
                    }
                    let ready = packages
                        .iter()
                        .all(|(_, health)| *health == BergamotPackageHealth::Installed);
                    state.bergamot_plans.push(BergamotPlanHealth {
                        pair,
                        packages,
                        ready,
                    });
                }
            }
            _ => {}
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn the_probe_returns_immediately_and_reports_the_result_later() {
        let mut probe = OllamaProbe::with_interval(Duration::from_millis(0));
        let started = Instant::now();
        assert_eq!(
            probe.state("http://127.0.0.1:1"),
            EngineHealth::Unknown,
            "the first call only schedules the probe"
        );
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "the runtime must not wait for the TCP connect"
        );

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if matches!(
                probe.state("http://127.0.0.1:1"),
                EngineHealth::Unreachable(_)
            ) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the background probe did not report a result"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_completed_probe_wakes_the_runtime() {
        let (wake, wake_rx) = Wake::channel();
        let mut probe = OllamaProbe::with_interval(Duration::ZERO);
        probe.wake = wake;

        assert_eq!(
            probe.state("http://127.0.0.1:1"),
            EngineHealth::Unknown,
            "the first call only schedules the probe"
        );
        wake_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the probe did not wake the runtime");
        assert!(matches!(
            probe.state("http://127.0.0.1:1"),
            EngineHealth::Unreachable(_)
        ));
    }

    #[test]
    fn changing_the_host_discards_the_previous_health() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let reachable = format!("http://127.0.0.1:{port}");
        let unreachable = "http://127.0.0.1:1";
        let mut probe = OllamaProbe::with_interval(Duration::from_millis(0));

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if probe.state(&reachable) == EngineHealth::Reachable {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the probe never became reachable"
            );
            std::thread::sleep(Duration::from_millis(10));
        }

        assert_eq!(
            probe.state(unreachable),
            EngineHealth::Unknown,
            "a host change must not expose the old host's reachable state"
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if matches!(probe.state(unreachable), EngineHealth::Unreachable(_)) {
                break;
            }
            assert!(Instant::now() < deadline, "the new host was never probed");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_listening_socket_is_reachable() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let health = probe_ollama_host(
            &format!("http://127.0.0.1:{port}"),
            Duration::from_millis(500),
        );
        assert_eq!(health, EngineHealth::Reachable);
    }

    #[test]
    fn a_closed_port_is_unreachable() {
        // Port 1 on loopback is reserved and unbound in practice.
        let health = probe_ollama_host("http://127.0.0.1:1", Duration::from_millis(500));
        assert!(matches!(health, EngineHealth::Unreachable(_)));
    }

    #[test]
    fn a_malformed_host_is_unreachable_with_a_reason() {
        let health = probe_ollama_host("this is not a host", Duration::from_millis(500));
        assert!(matches!(health, EngineHealth::Unreachable(_)));
    }

    #[test]
    fn socket_address_defaults_the_ollama_port() {
        assert_eq!(
            socket_address("http://127.0.0.1").unwrap().to_string(),
            "127.0.0.1:11434"
        );
        assert_eq!(
            socket_address("http://127.0.0.1:12345/")
                .unwrap()
                .to_string(),
            "127.0.0.1:12345"
        );
        assert!(socket_address("no host here").is_err());
    }

    const TEST_MODEL: &[u8] = b"model-bytes";
    const TEST_MODEL_SHA: &str = "357e5d6fafa34d27360fec24b4326d3534905e33c6acdee60198fb078b7b79e5";

    fn test_models(root: &std::path::Path, pairs: &[&str]) -> BergamotModels {
        let mut text = String::from("version = 1\n");
        for pair in pairs {
            text.push_str(&format!(
                "[packages.{pair}]\nid = \"id-{pair}\"\n[[packages.{pair}.files]]\ndest = \"model.bin\"\nurl = \"https://example.test/{pair}.bin\"\nsha256 = \"{TEST_MODEL_SHA}\"\nsize = {}\n",
                TEST_MODEL.len()
            ));
        }
        BergamotModels::new(
            root,
            overglot_bergamot::BergamotRegistry::from_toml_str(&text).unwrap(),
        )
    }

    fn install_test_package(models: &BergamotModels, pair: &str) {
        let dir = models.root().join("translateLocally").join(pair);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.bin"), TEST_MODEL).unwrap();
        std::fs::write(
            dir.join("manifest.toml"),
            format!(
                "version = 3\nid = \"id-{pair}\"\npair = \"{pair}\"\n\n[[files]]\nname = \"model.bin\"\nsize = {}\nsha256 = \"{TEST_MODEL_SHA}\"\n",
                TEST_MODEL.len()
            ),
        )
        .unwrap();
    }

    #[test]
    fn bergamot_plans_report_ready_and_partially_ready_pairs() {
        let dir = tempfile::tempdir().unwrap();
        let models = test_models(dir.path(), &["ja-en", "en-ru"]);
        install_test_package(&models, "ja-en");
        let state = local_engine_state(&[EngineKind::Bergamot], None, &models, "ru");
        assert_eq!(
            state.bergamot_plans,
            vec![
                BergamotPlanHealth {
                    pair: "ja-ru".into(),
                    packages: vec![
                        ("ja-en".into(), BergamotPackageHealth::Installed),
                        ("en-ru".into(), BergamotPackageHealth::Missing),
                    ],
                    ready: false,
                },
                BergamotPlanHealth {
                    pair: "en-ru".into(),
                    packages: vec![("en-ru".into(), BergamotPackageHealth::Missing)],
                    ready: false,
                },
            ]
        );

        install_test_package(&models, "en-ru");
        let state = local_engine_state(&[EngineKind::Bergamot], None, &models, "ru");
        assert_eq!(state.bergamot_plans.len(), 2);
        assert!(state.bergamot_plans.iter().all(|plan| plan.ready));
    }

    #[test]
    fn a_target_without_a_plan_reports_no_bergamot_state() {
        let dir = tempfile::tempdir().unwrap();
        let models = test_models(dir.path(), &["ja-en", "en-ru"]);
        let state = local_engine_state(&[EngineKind::Bergamot], None, &models, "de");
        assert!(state.bergamot_plans.is_empty());
    }

    #[test]
    fn the_plan_exposes_direct_pivot_and_unknown_packages() {
        let dir = tempfile::tempdir().unwrap();
        let models = BergamotModels::with_default_registry(dir.path());
        assert_eq!(
            bergamot_package_ids(&models, "ru"),
            vec![
                (
                    "ja-ru".to_owned(),
                    vec![
                        "mozilla-translations-models-jaen-v2.0".to_owned(),
                        "mozilla-translations-models-enru-v2.0".to_owned(),
                    ],
                ),
                (
                    "en-ru".to_owned(),
                    vec!["mozilla-translations-models-enru-v2.0".to_owned()],
                ),
            ]
        );
        assert!(bergamot_package_ids(&models, "xx").is_empty());
    }
}
