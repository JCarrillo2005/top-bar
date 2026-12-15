//! CPU time spent reading metrics, without any UI.
//! Usage: `cargo run --release -p topbar-windows --example metrics_cost [seconds]`

use std::time::Duration;

use topbar_core::metrics::MetricsProvider;
use topbar_windows::WindowsMetrics;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn main() -> windows::core::Result<()> {
    let seconds: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let mut metrics = WindowsMetrics::new()?;

    let start = cpu_ms()?;
    let mut last = None;
    for _ in 0..seconds {
        std::thread::sleep(Duration::from_secs(1));
        last = Some(metrics.sample()?);
    }
    let spent = cpu_ms()? - start;

    println!(
        "{seconds} samples: {spent:.0} ms CPU = {:.2}% of one core",
        spent / f64::from(seconds * 10)
    );
    println!("last: {last:?}");
    Ok(())
}

fn cpu_ms() -> windows::core::Result<f64> {
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: the pseudo handle is always valid and the out-parameters are locals.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)? };
    Ok((ticks(kernel) + ticks(user)) as f64 / 10_000.0)
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}
