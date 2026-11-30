//! Platform-specific measurements that can be collected without changing
//! the process allocator or graphics backend.

/// Current resident set size. Linux and Android expose this through procfs;
/// other targets return None rather than substituting an estimate.
pub(crate) fn process_resident_bytes() -> Option<u64> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        parse_resident_bytes(&status)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        None
    }
}

fn parse_resident_bytes(status: &str) -> Option<u64> {
    let value = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kib = value.split_whitespace().next()?.parse::<u64>().ok()?;
    Some(kib.saturating_mul(1024))
}

#[cfg(test)]
#[path = "../tests/unit/benchmark_platform.rs"]
mod tests;
