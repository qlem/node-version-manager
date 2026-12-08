/// Parse `v20.1.0` or `20.1.0` into a comparable tuple.
pub fn parse(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let r = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(r)
}

/// Whether `version` matches a partial spec such as `20`, `v20.1` or `20.1.0`.
pub fn matches(version: &str, spec: &str) -> bool {
    let version: Vec<&str> = version.trim_start_matches('v').split('.').collect();
    let spec: Vec<&str> = spec.trim_start_matches('v').split('.').collect();
    !spec.is_empty() && spec.len() <= version.len() && spec.iter().zip(&version).all(|(a, b)| a == b)
}

/// Sort versions newest first.
pub fn sort_desc(versions: &mut [String]) {
    versions.sort_by_key(|v| std::cmp::Reverse(parse(v)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        assert_eq!(parse("v20.1.0"), Some((20, 1, 0)));
        assert_eq!(parse("18.0.12"), Some((18, 0, 12)));
        assert_eq!(parse("20.1"), None);
        assert_eq!(parse("v1.2.3.4"), None);
        assert_eq!(parse("foo"), None);
    }

    #[test]
    fn matching() {
        assert!(matches("v20.1.0", "20"));
        assert!(matches("v20.1.0", "v20.1"));
        assert!(matches("v20.1.0", "20.1.0"));
        assert!(!matches("v20.1.0", "2"));
        assert!(!matches("v20.1.0", "20.10"));
        assert!(!matches("v20.1.0", "20.1.0.1"));
    }

    #[test]
    fn sorting() {
        let mut v = vec!["v9.0.0".to_string(), "v20.1.0".into(), "v20.10.0".into()];
        sort_desc(&mut v);
        assert_eq!(v, ["v20.10.0", "v20.1.0", "v9.0.0"]);
    }
}
