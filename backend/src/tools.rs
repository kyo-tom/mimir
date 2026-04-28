use anyhow::Result;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

// ── Paths ─────────────────────────────────────────────────────────────────────

pub fn code_cache_dir() -> PathBuf {
    if let Ok(d) = std::env::var("CODE_CACHE_DIR") {
        return PathBuf::from(d);
    }
    PathBuf::from("./data/code-cache")
}

fn repo_path(project_name: &str) -> PathBuf {
    code_cache_dir().join(project_name)
}

fn ssh_private_key() -> PathBuf {
    if let Ok(p) = std::env::var("SSH_PRIVATE_KEY") {
        return PathBuf::from(p);
    }
    // Use absolute path so git subprocesses can resolve it regardless of their CWD
    let relative = PathBuf::from("data/.ssh/id_ed25519");
    std::env::current_dir()
        .map(|cwd| cwd.join(&relative))
        .unwrap_or(relative)
}

fn git_ssh_command() -> String {
    let key = ssh_private_key();
    format!(
        "ssh -i {} -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null",
        key.display()
    )
}

pub fn ssh_setup() {
    let ssh_dir = ssh_private_key().parent().unwrap_or(std::path::Path::new("./data/.ssh")).to_path_buf();
    let private_key = ssh_dir.join("id_ed25519");
    let public_key = ssh_dir.join("id_ed25519.pub");

    if private_key.exists() {
        return;
    }

    let _ = std::fs::create_dir_all(&ssh_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&ssh_dir, std::fs::Permissions::from_mode(0o700));
    }

    let result = std::process::Command::new("ssh-keygen")
        .args(["-t", "ed25519", "-f", private_key.to_str().unwrap(), "-N", "", "-C", "mimir"])
        .output();

    match result {
        Ok(out) if out.status.success() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&private_key, std::fs::Permissions::from_mode(0o600));
            }
            if let Ok(pub_key) = std::fs::read_to_string(&public_key) {
                let line = "=".repeat(60);
                println!("\n{line}");
                println!("SSH 公钥已生成，请将以下内容添加到 GitLab:");
                println!("  GitLab → 右上角头像 → Preferences → SSH Keys");
                println!("{line}");
                println!("{}", pub_key.trim());
                println!("{line}\n");
            }
        }
        Ok(out) => tracing::warn!("ssh-keygen failed: {}", String::from_utf8_lossy(&out.stderr)),
        Err(e) => tracing::warn!("ssh-keygen error: {e}"),
    }
}

// ── Danger check ──────────────────────────────────────────────────────────────

// Patterns that don't need look-around (supported by the regex crate)
static DANGER_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r">>|\brm\b|git\s+commit|git\s+push|\bchmod\b|\bsudo\b|\bcurl\b|\bwget\b").unwrap()
});

/// Check for bare `>` redirection, excluding `>=`, `->`, `=>`, `!>`, `<>`, `>>`.
fn has_output_redirection(cmd: &str) -> bool {
    let bytes = cmd.as_bytes();
    let len = bytes.len();
    for i in 0..len {
        if bytes[i] != b'>' {
            continue;
        }
        // Skip >> (append)
        if i + 1 < len && bytes[i + 1] == b'>' {
            continue;
        }
        // Skip >=
        if i + 1 < len && bytes[i + 1] == b'=' {
            continue;
        }
        // Skip ->, =>, !>, <>, and N> (file descriptor redirections like 2>/dev/null)
        if i > 0 && matches!(bytes[i - 1], b'-' | b'=' | b'!' | b'<' | b'0'..=b'9') {
            continue;
        }
        return true;
    }
    false
}

fn check_dangerous(command: &str) -> Option<String> {
    if let Some(m) = DANGER_RE.find(command) {
        return Some(m.as_str().to_string());
    }
    if has_output_redirection(command) {
        return Some(">".to_string());
    }
    None
}

// ── Command classification ────────────────────────────────────────────────────

static SEARCH_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(grep|find|rg|ag|ack)\b").unwrap());
static READ_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(cat|sed|head|tail|awk)\b").unwrap());
static LIST_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(ls|tree)\b").unwrap());

pub fn classify_command(command: &str) -> &'static str {
    if SEARCH_RE.is_match(command) {
        "search"
    } else if READ_RE.is_match(command) {
        "read"
    } else if LIST_RE.is_match(command) {
        "list"
    } else {
        "other"
    }
}

// ── ShellCache ────────────────────────────────────────────────────────────────

static UNCACHEABLE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\$\(|`|\bdate\b|\$\{|\$[A-Z_]").unwrap());

pub struct ShellCache {
    data: Mutex<HashMap<(String, String), String>>,
}

impl ShellCache {
    pub fn new() -> Self {
        Self { data: Mutex::new(HashMap::new()) }
    }

    pub fn get(&self, project: &str, cmd: &str) -> Option<String> {
        self.data.lock().unwrap().get(&(project.to_string(), cmd.to_string())).cloned()
    }

    pub fn set(&self, project: &str, cmd: &str, result: String) {
        if UNCACHEABLE_RE.is_match(cmd) {
            return;
        }
        self.data.lock().unwrap().insert((project.to_string(), cmd.to_string()), result);
    }

    pub fn invalidate_project(&self, project: &str) {
        let mut data = self.data.lock().unwrap();
        data.retain(|(p, _), _| p != project);
    }
}

// ── Disk / access helpers ─────────────────────────────────────────────────────

fn check_disk_space() -> Option<String> {
    let cache_dir = code_cache_dir();
    let _ = std::fs::create_dir_all(&cache_dir);
    #[cfg(unix)]
    {
        use std::ffi::CString;
        if let Ok(path) = CString::new(cache_dir.to_str().unwrap_or(".")) {
            let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0 {
                let free = stat.f_bavail as u64 * stat.f_frsize as u64;
                if free < 2 * 1024 * 1024 * 1024 {
                    return Some(format!(
                        "Rejected: disk space too low ({} MB free, need 2 GB).",
                        free / (1024 * 1024)
                    ));
                }
            }
        }
    }
    None
}

fn update_last_accessed(project_name: &str) {
    let marker = repo_path(project_name).join(".mimir_last_accessed");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        .to_string();
    let _ = std::fs::write(marker, ts);
}

pub async fn cleanup_old_repos(days: u64) -> Result<Vec<String>> {
    let cache_dir = code_cache_dir();
    if !cache_dir.exists() {
        return Ok(vec![]);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let cutoff = days as f64 * 86400.0;
    let mut removed = Vec::new();

    if let Ok(entries) = std::fs::read_dir(&cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let marker = path.join(".mimir_last_accessed");
            if !marker.exists() {
                continue;
            }
            if let Ok(content) = std::fs::read_to_string(&marker) {
                if let Ok(last) = content.trim().parse::<f64>() {
                    if now - last > cutoff {
                        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                        tracing::info!("Removing old repo: {name}");
                        let _ = std::fs::remove_dir_all(&path);
                        removed.push(name);
                    }
                }
            }
        }
    }
    Ok(removed)
}

// ── Tool implementations ──────────────────────────────────────────────────────

pub async fn git_clone_or_update(
    repo_url: &str,
    project_name: &str,
    progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> String {
    let cache_dir = code_cache_dir();
    let _ = std::fs::create_dir_all(&cache_dir);

    if let Some(err) = check_disk_space() {
        return err;
    }

    let repo = repo_path(project_name);
    let ssh_cmd = git_ssh_command();

    if repo.exists() {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(120),
            Command::new("git")
                .args(["-C", repo.to_str().unwrap(), "fetch", "--all", "--tags", "--prune"])
                .env("GIT_SSH_COMMAND", &ssh_cmd)
                .output(),
        )
        .await;
        match result {
            Ok(Ok(out)) if out.status.success() => {
                update_last_accessed(project_name);
                format!("Updated '{project_name}' (fetched latest tags & branches).\nPath: {}", repo.display())
            }
            Ok(Ok(out)) => format!("fetch failed: {}", String::from_utf8_lossy(&out.stderr)),
            Ok(Err(e)) => format!("fetch error: {e}"),
            Err(_) => "fetch timed out".to_string(),
        }
    } else {
        // Clone with live progress
        let mut child = match Command::new("git")
            .args(["clone", "--progress", repo_url, repo.to_str().unwrap()])
            .env("GIT_SSH_COMMAND", &ssh_cmd)
            .stderr(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => return format!("Clone failed to start: {e}"),
        };

        if let Some(stderr) = child.stderr.take() {
            let tx = progress_tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let line = line.trim().to_string();
                    if !line.is_empty()
                        && (line.contains("Receiving objects")
                            || line.contains("Resolving deltas")
                            || line.contains("Counting objects"))
                    {
                        if let Some(ref t) = tx {
                            let _ = t.send(line);
                        }
                    }
                }
            });
        }

        match tokio::time::timeout(std::time::Duration::from_secs(300), child.wait()).await {
            Ok(Ok(status)) if status.success() => {
                update_last_accessed(project_name);
                format!("Cloned '{project_name}' from {repo_url}.\nPath: {}", repo.display())
            }
            Ok(Ok(status)) => format!("Clone failed (exit {status})."),
            Ok(Err(e)) => format!("Clone error: {e}"),
            Err(_) => "Clone timed out (300s).".to_string(),
        }
    }
}

pub async fn git_checkout(project_name: &str, git_ref: &str) -> String {
    let repo = repo_path(project_name);
    if !repo.exists() {
        return format!("Repo '{project_name}' not found locally. Run git_clone_or_update first.");
    }
    let ssh_cmd = git_ssh_command();
    let out = Command::new("git")
        .args(["-C", repo.to_str().unwrap(), "checkout", git_ref])
        .env("GIT_SSH_COMMAND", &ssh_cmd)
        .output()
        .await;
    match out {
        Ok(o) if o.status.success() => format!("Checked out '{git_ref}' in '{project_name}'."),
        Ok(o) => format!("checkout failed: {}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => format!("checkout error: {e}"),
    }
}

/// Prepare a repository for use: clone-or-fetch, checkout, then pull if it's a branch.
/// Called by the WS handler before the agent loop starts.
pub async fn prepare_repo(
    repo_url: &str,
    project_name: &str,
    git_ref: &str,
    progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> Result<(), String> {
    // 1. Clone or fetch latest
    let result = git_clone_or_update(repo_url, project_name, progress_tx).await;
    let lower = result.to_lowercase();
    if lower.contains("failed") || lower.contains("error") || lower.contains("timed out") {
        return Err(result);
    }

    // 2. Checkout the requested ref
    let result = git_checkout(project_name, git_ref).await;
    if result.starts_with("checkout failed") || result.starts_with("checkout error") || result.starts_with("Repo '") {
        return Err(result);
    }

    // 3. Pull only if it's a branch (tags are immutable, no pull needed)
    let repo = repo_path(project_name);
    let ssh_cmd = git_ssh_command();
    let is_tag = Command::new("git")
        .args([
            "-C", repo.to_str().unwrap(),
            "show-ref", "--verify", "--quiet",
            &format!("refs/tags/{git_ref}"),
        ])
        .output()
        .await
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !is_tag {
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(60),
            Command::new("git")
                .args(["-C", repo.to_str().unwrap(), "pull", "--ff-only", "origin", git_ref])
                .env("GIT_SSH_COMMAND", &ssh_cmd)
                .output(),
        )
        .await;
    }

    Ok(())
}

pub async fn git_list_tags(project_name: &str) -> String {
    let repo = repo_path(project_name);
    if !repo.exists() {
        return format!("Repo '{project_name}' not found.");
    }
    let out = Command::new("git")
        .args(["-C", repo.to_str().unwrap(), "tag", "--sort=-version:refname"])
        .output()
        .await;
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            let tags: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(100).collect();
            if tags.is_empty() { "No tags found.".to_string() } else { tags.join("\n") }
        }
        Ok(o) => format!("Failed to list tags: {}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => format!("error: {e}"),
    }
}

pub async fn run_shell(project_name: &str, command: &str) -> String {
    if let Some(pat) = check_dangerous(command) {
        return format!("Blocked: command contains dangerous pattern '{pat}'. Use read-only commands only.");
    }
    let repo = repo_path(project_name);
    if !repo.exists() {
        return format!("Repo '{project_name}' not found locally. Run git_clone_or_update first.");
    }
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&repo)
            .output(),
    )
    .await;
    match result {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = format!("{stdout}{stderr}").trim().to_string();
            if combined.is_empty() {
                return "(no output)".to_string();
            }
            if combined.len() > 8000 {
                format!("{}\n\n... [truncated at 8000 chars]", &combined[..8000])
            } else {
                combined
            }
        }
        Ok(Err(e)) => format!("Command failed: {e}"),
        Err(_) => "Command timed out (30s). Try a more targeted command.".to_string(),
    }
}

// ── Tool definitions ──────────────────────────────────────────────────────────

/// Returns (branches, tags) for the given project.
/// If the repo is not cloned yet and `repo_url` is provided, queries the remote via `git ls-remote`.
pub async fn get_refs(project_name: &str, repo_url: Option<&str>) -> (Vec<String>, Vec<String>) {
    let repo = repo_path(project_name);
    if repo.exists() {
        return get_refs_local(&repo).await;
    }
    if let Some(url) = repo_url {
        return get_refs_remote(url).await;
    }
    (vec![], vec![])
}

async fn get_refs_local(repo: &std::path::Path) -> (Vec<String>, Vec<String>) {
    let repo_str = repo.to_str().unwrap_or("");

    // Remote branches (strip "origin/HEAD" and "origin/" prefix)
    let branch_out = Command::new("git")
        .args(["-C", repo_str, "branch", "-r", "--format=%(refname:short)"])
        .output()
        .await;
    let branches: Vec<String> = branch_out
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && !l.contains("HEAD"))
                .map(|l| l.strip_prefix("origin/").unwrap_or(&l).to_string())
                .collect()
        })
        .unwrap_or_default();

    // Tags sorted by version descending
    let tag_out = Command::new("git")
        .args(["-C", repo_str, "tag", "--sort=-version:refname"])
        .output()
        .await;
    let tags: Vec<String> = tag_out
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .take(200)
                .collect()
        })
        .unwrap_or_default();

    (branches, tags)
}

async fn get_refs_remote(url: &str) -> (Vec<String>, Vec<String>) {
    // git ls-remote --heads --tags outputs: "<sha>\trefs/heads/<name>" or "<sha>\trefs/tags/<name>"
    let out = Command::new("git")
        .args(["ls-remote", "--heads", "--tags", url])
        .env("GIT_SSH_COMMAND", git_ssh_command())
        .output()
        .await;

    let stdout = match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => return (vec![], vec![]),
    };

    let mut branches: Vec<String> = Vec::new();
    let mut tags: Vec<String> = Vec::new();

    for line in stdout.lines() {
        let Some(refname) = line.split('\t').nth(1) else { continue };
        if let Some(name) = refname.strip_prefix("refs/heads/") {
            branches.push(name.to_string());
        } else if let Some(name) = refname.strip_prefix("refs/tags/") {
            // Skip peeled tag refs (e.g. "v1.0^{}")
            if !name.ends_with("^{}") {
                tags.push(name.to_string());
            }
        }
    }

    // Tags: reverse to approximate version-descending order
    tags.reverse();
    tags.truncate(200);

    (branches, tags)
}

pub fn tool_definitions() -> Vec<Value> {
    serde_json::from_str(r#"[
      {
        "name": "git_list_tags",
        "description": "List all available tags in the local repository.",
        "input_schema": {
          "type": "object",
          "properties": {
            "project_name": {"type": "string"}
          },
          "required": ["project_name"]
        }
      },
      {
        "name": "run_shell",
        "description": "Run a shell command inside the project repository directory. Use this for all code exploration: grep, find, cat, head, awk, sed, ls, etc. Output is truncated at 8000 chars. Timeout 30s. Dangerous commands are blocked.",
        "input_schema": {
          "type": "object",
          "properties": {
            "project_name": {"type": "string", "description": "Local directory name of the project"},
            "command": {"type": "string", "description": "Shell command to execute inside the project root"}
          },
          "required": ["project_name", "command"]
        }
      }
    ]"#).unwrap()
}
