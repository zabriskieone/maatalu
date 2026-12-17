//! Whether a newer Maatalu is out. The app asks GitHub for the latest release; this decides what the answer
//! means: whether its version is newer than the one running, and which download suits this computer.

/// "0.4.0", "v0.4.0" or "0.4.0-beta.1" as (major, minor, patch, is a pre-release).
pub fn parse_version(s: &str) -> Option<(u64, u64, u64, bool)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match s.split_once(['-', '+']) {
        Some((c, rest)) => (c, s.as_bytes()[c.len()] == b'-' && !rest.is_empty()),
        None => (s, false),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>());
    let major = parts.next()?.ok()?;
    let minor = parts.next().unwrap_or(Ok(0)).ok()?;
    let patch = parts.next().unwrap_or(Ok(0)).ok()?;
    if parts.next().is_some() { return None; }
    Some((major, minor, patch, pre))
}

/// True when `latest` is a newer, finished release than `current`. Pre-releases are never offered.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some((a, b, c, false)), Some((x, y, z, _))) => (a, b, c) > (x, y, z),
        _ => false,
    }
}

/// The release file for this computer, by name: the disk image on a Mac (Apple silicon or Intel), the
/// installer on Windows. None when the release has nothing for it.
pub fn pick_download(names: &[&str], os: &str, arch: &str) -> Option<usize> {
    let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    let find = |want: &dyn Fn(&str) -> bool| lower.iter().position(|n| want(n));
    match os {
        "macos" => {
            let arm = arch == "aarch64";
            find(&|n: &str| n.ends_with(".dmg") && if arm { n.contains("aarch64") || n.contains("arm64") || n.contains("apple") } else { n.contains("x64") || n.contains("x86_64") || n.contains("intel") })
                .or_else(|| find(&|n: &str| n.ends_with(".dmg") && !n.contains("aarch64") && !n.contains("arm64") && !n.contains("x64") && !n.contains("x86_64") && !n.contains("intel")))
                .or_else(|| if arm { find(&|n: &str| n.ends_with(".dmg")) } else { None })
        }
        "windows" => find(&|n: &str| n.ends_with("-setup.exe")).or_else(|| find(&|n: &str| n.ends_with(".msi"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.4.0"), Some((0, 4, 0, false)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0, false)));
        assert_eq!(parse_version("0.5.0-beta.1"), Some((0, 5, 0, true)));
        assert_eq!(parse_version("0.5.0+build7"), Some((0, 5, 0, false)));
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn newer() {
        assert!(is_newer("v0.4.0", "0.3.2"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.3.2", "0.3.2"));
        assert!(!is_newer("0.3.1", "0.3.2"));
        assert!(!is_newer("0.5.0-beta.1", "0.4.0"));
        assert!(!is_newer("nonsense", "0.4.0"));
    }

    #[test]
    fn downloads() {
        let names = ["Maatalu-0.4.0.dmg", "Maatalu-0.4.0.dmg.sha256", "Maatalu_0.4.0_x64-setup.exe", "Maatalu_0.4.0_x64_en-US.msi"];
        assert_eq!(pick_download(&names, "macos", "aarch64"), Some(0));
        assert_eq!(pick_download(&names, "macos", "x86_64"), Some(0));
        assert_eq!(pick_download(&names, "windows", "x86_64"), Some(2));
        assert_eq!(pick_download(&names[3..], "windows", "x86_64"), Some(0));
        let split = ["Maatalu-0.5.0-x64.dmg", "Maatalu-0.5.0-aarch64.dmg"];
        assert_eq!(pick_download(&split, "macos", "aarch64"), Some(1));
        assert_eq!(pick_download(&split, "macos", "x86_64"), Some(0));
        assert_eq!(pick_download(&["Maatalu-0.5.0-aarch64.dmg"], "macos", "x86_64"), None);
        assert_eq!(pick_download(&names, "linux", "x86_64"), None);
    }
}
