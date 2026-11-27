//! HTTP download with an on-disk cache, so reruns are reproducible and offline.

use std::path::PathBuf;

fn cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".cache")
}

fn cache_key(url: &str) -> String {
    // FNV-1a: stable, dependency-free file name for the URL.
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn fetch(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = cache_dir().join(cache_key(url));
    if let Ok(text) = std::fs::read_to_string(&path) {
        return Ok(text);
    }
    if std::env::var_os("GCODE_DB_OFFLINE").is_some() {
        return Err(format!("{url} is not cached and GCODE_DB_OFFLINE is set").into());
    }
    let text = ureq::get(url)
        .header("User-Agent", "gcode-db-import")
        .call()?
        .body_mut()
        .read_to_string()?;
    std::fs::create_dir_all(cache_dir())?;
    std::fs::write(&path, &text)?;
    Ok(text)
}

pub fn github_raw(repo: &str, git_ref: &str, path: &str) -> String {
    format!("https://raw.githubusercontent.com/{repo}/{git_ref}/{path}")
}

/// Paths of all files in a GitHub repository at `git_ref`.
pub fn github_tree(repo: &str, git_ref: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let json = fetch(&format!(
        "https://api.github.com/repos/{repo}/git/trees/{git_ref}?recursive=1"
    ))?;
    // Minimal extraction of "path":"..." entries; avoids a JSON dependency.
    let re = regex::Regex::new(r#""path"\s*:\s*"([^"]+)""#)?;
    Ok(re.captures_iter(&json).map(|c| c[1].to_string()).collect())
}
