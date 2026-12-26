//! Opt-in performance tracing for release measurements.
//!
//! Set `ACLIV_PERF_LOG=<path>` to append monotonic millisecond marks, and
//! optionally `ACLIV_PERF_FRAMES=1` to append UI render timestamps.

use std::collections::HashSet;
use std::env;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static LOG: LazyLock<Mutex<Option<File>>> = LazyLock::new(|| Mutex::new(None));
static ENABLED: AtomicBool = AtomicBool::new(false);
static FRAMES: AtomicBool = AtomicBool::new(false);
static ONCE: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub(crate) fn init() {
    let _ = START.get_or_init(Instant::now);
    let Some(path) = env::var_os("ACLIV_PERF_LOG").filter(|value| !value.is_empty()) else {
        return;
    };
    let Ok(file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    *LOG.lock().unwrap() = Some(file);
    ENABLED.store(true, Ordering::Relaxed);
    FRAMES.store(
        env::var_os("ACLIV_PERF_FRAMES").is_some(),
        Ordering::Relaxed,
    );
    let _ = START.get_or_init(Instant::now);
    write_line("mark_main_start");
}

fn elapsed_ms() -> f64 {
    START
        .get()
        .map(|start| start.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

#[cfg(target_os = "macos")]
fn boot_ms() -> Option<f64> {
    extern "C" {
        fn clock_gettime_nsec_np(clock_id: u32) -> u64;
    }
    const CLOCK_UPTIME_RAW: u32 = 8;
    let ns = unsafe { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) };
    (ns > 0).then_some(ns as f64 / 1_000_000.0)
}

#[cfg(not(target_os = "macos"))]
fn boot_ms() -> Option<f64> {
    None
}

fn write_line(line: &str) {
    let mut guard = LOG.lock().unwrap();
    let Some(file) = guard.as_mut() else {
        return;
    };
    if let Some(boot_ms) = boot_ms() {
        let _ = writeln!(file, "{line} boot_ms={boot_ms:.3}");
    } else {
        let _ = writeln!(file, "{line}");
    }
    let _ = file.flush();
}

pub(crate) fn mark(event: &'static str) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    write_line(&format!("event={event} ms={:.3}", elapsed_ms()));
}

pub(crate) fn mark_once(event: &'static str) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if !ONCE.lock().unwrap().insert(event) {
        return;
    }
    write_line(&format!("event={event} ms={:.3}", elapsed_ms()));
}

pub(crate) fn mark_label(event: &'static str, key: &'static str, value: &str) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    write_line(&format!(
        "event={event} ms={:.3} {}={}",
        elapsed_ms(),
        key,
        value
    ));
}

pub(crate) fn session_sample_hash(provider_id: &str, session_id: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in provider_id
        .as_bytes()
        .iter()
        .chain(std::iter::once(&0_u8))
        .chain(session_id.as_bytes())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub(crate) fn mark_values(event: &'static str, values: &[(&str, f64)]) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let mut line = format!("event={event} ms={:.3}", elapsed_ms());
    for (key, value) in values {
        line.push(' ');
        line.push_str(key);
        line.push('=');
        line.push_str(&format!("{value:.1}"));
    }
    write_line(&line);
}

pub(crate) fn on_render(
    list_loading: bool,
    sessions_len: usize,
    detail: bool,
    detail_loading: bool,
    message_count: usize,
) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if FRAMES.load(Ordering::Relaxed) {
        write_line(&format!("frame ms={:.3}", elapsed_ms()));
    }
    if !list_loading && sessions_len > 0 {
        mark_once("first_list_render_ready");
    }
    if detail && !detail_loading && message_count > 0 {
        mark_once("first_detail_render_ready");
    }
}
