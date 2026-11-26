//! Minimal helper for KWin's org_kde_kwin_fake_input protocol.
//!
//! Usage:
//!   fake-input move <x> <y>      absolute pointer motion
//!   fake-input click [button]    press+release (default BTN_LEFT = 0x110)
//!   fake-input down [button]     press and hold
//!   fake-input up [button]       release
//!   fake-input key <keycode>     press+release a Linux keycode (e.g. 28 = Enter)

use std::{env, process::ExitCode, thread, time::Duration};

use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, QueueHandle,
};

mod fake_input {
    #![allow(dead_code, non_camel_case_types, unused_unsafe, unused_variables)]
    #![allow(non_upper_case_globals, non_snake_case, unused_imports)]
    #![allow(missing_docs, clippy::all)]

    pub mod client {
        use wayland_client;
        use wayland_client::protocol::*;

        pub mod __interfaces {
            use wayland_client::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocol/fake-input.xml");
        }
        use self::__interfaces::*;

        wayland_scanner::generate_client_code!("protocol/fake-input.xml");
    }
}

use fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

struct App;

wayland_client::delegate_noop!(App: ignore OrgKdeKwinFakeInput);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: <wl_registry::WlRegistry as wayland_client::Proxy>::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: fake-input move <x> <y> | click [button] | key <keycode>");
        return ExitCode::FAILURE;
    }

    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("wayland connect failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (globals, mut queue) = registry_queue_init(&conn).expect("registry");
    let qh: QueueHandle<App> = queue.handle();
    let global = globals
        .contents()
        .clone_list()
        .into_iter()
        .find(|g| g.interface == "org_kde_kwin_fake_input");
    let Some(global) = global else {
        eprintln!("org_kde_kwin_fake_input is not available");
        return ExitCode::FAILURE;
    };
    let fake = globals
        .registry()
        .bind::<OrgKdeKwinFakeInput, _, _>(
            global.name,
            global.version.min(6),
            &qh,
            (),
        );
    fake.authenticate(
        "overglot-spike".to_owned(),
        "automated UI verification for the overglot project".to_owned(),
    );

    match args[0].as_str() {
        "move" if args.len() == 3 => {
            let x: f64 = args[1].parse().expect("x");
            let y: f64 = args[2].parse().expect("y");
            fake.pointer_motion_absolute(x, y);
        }
        "click" => {
            let button: u32 = args
                .get(1)
                .map(|s| s.parse().expect("button"))
                .unwrap_or(0x110);
            fake.button(button, 1);
            fake.button(button, 0);
        }
        "down" => {
            let button: u32 = args
                .get(1)
                .map(|s| s.parse().expect("button"))
                .unwrap_or(0x110);
            fake.button(button, 1);
        }
        "up" => {
            let button: u32 = args
                .get(1)
                .map(|s| s.parse().expect("button"))
                .unwrap_or(0x110);
            fake.button(button, 0);
        }
        "key" if args.len() == 2 => {
            let code: u32 = args[1].parse().expect("keycode");
            fake.keyboard_key(code, 1);
            fake.keyboard_key(code, 0);
        }
        _ => {
            eprintln!("usage: fake-input move <x> <y> | click|down|up [button] | key <keycode>");
            return ExitCode::FAILURE;
        }
    }

    conn.flush().expect("flush");
    let _ = queue.roundtrip(&mut App);
    thread::sleep(Duration::from_millis(80));
    ExitCode::SUCCESS
}
