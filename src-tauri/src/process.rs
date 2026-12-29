use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const DEFAULT_POWERSHELL_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_HIDDEN_TIMEOUT: Duration = Duration::from_secs(60);

const PS_UTF8_PREFIX: &str = "try { [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [System.Text.UTF8Encoding]::new($false) } catch {}\n";

/// Structured result of a timed hidden subprocess invocation.
#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub success: bool,
    pub status_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Escape a string for safe embedding inside a PowerShell single-quoted literal `'...'`.
/// Doubles ASCII single quotes as well as Unicode curly single quotes that PowerShell's
/// parser treats as string delimiters.
pub fn ps_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\0' => {}
            '\'' => out.push_str("''"),
            '\u{2018}' => out.push_str("\u{2018}\u{2018}"),
            '\u{2019}' => out.push_str("\u{2019}\u{2019}"),
            '\u{201A}' => out.push_str("\u{201A}\u{201A}"),
            '\u{201B}' => out.push_str("\u{201B}\u{201B}"),
            _ => out.push(c),
        }
    }
    out
}

fn decode_output_bytes(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .trim()
        .to_string()
}

fn kill_process_tree(child: &mut Child) {
    #[cfg(target_os = "windows")]
    {
        let pid = child.id();
        let mut tk = Command::new("taskkill.exe");
        tk.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if let Ok(mut tk_child) = tk.spawn() {
            let tk_start = Instant::now();
            let tk_limit = Duration::from_secs(3);
            loop {
                match tk_child.try_wait() {
                    Ok(Some(_)) | Err(_) => break,
                    Ok(None) if tk_start.elapsed() >= tk_limit => {
                        let _ = tk_child.kill();
                        let _ = tk_child.wait();
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(25)),
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn run_command_with_timeout(
    mut cmd: Command,
    label: &str,
    timeout: Duration,
) -> Result<CommandOutput, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn {label}: {e}"))?;

    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();

    if let Some(mut stdout) = child.stdout.take() {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout.read_to_end(&mut buf);
            let _ = out_tx.send(buf);
        });
    } else {
        let _ = out_tx.send(Vec::new());
    }

    if let Some(mut stderr) = child.stderr.take() {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf);
            let _ = err_tx.send(buf);
        });
    } else {
        let _ = err_tx.send(Vec::new());
    }

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    kill_process_tree(&mut child);
                    return Err(format!(
                        "{label} timed out after {:.1}s and was terminated.",
                        timeout.as_secs_f64()
                    ));
                }
                let remaining = timeout.saturating_sub(start.elapsed());
                thread::sleep(remaining.min(Duration::from_millis(25)));
            }
            Err(e) => {
                kill_process_tree(&mut child);
                return Err(format!("Failed while waiting for {label}: {e}"));
            }
        }
    };

    // Guard against orphaned grandchildren keeping stdout/stderr handles open.
    let stdout_bytes = out_rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let stderr_bytes = err_rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();

    Ok(CommandOutput {
        success: status.success(),
        status_code: status.code(),
        stdout: decode_output_bytes(&stdout_bytes),
        stderr: decode_output_bytes(&stderr_bytes),
    })
}

/// Execute a PowerShell script silently (no console flash) with UTF-8 output and a timeout.
pub fn run_powershell_timeout(script: &str, timeout: Duration) -> Result<String, String> {
    let wrapped = format!("{PS_UTF8_PREFIX}{script}");
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &wrapped,
    ]);

    let output = run_command_with_timeout(cmd, "powershell.exe", timeout)?;

    if !output.success {
        return Err(if !output.stderr.is_empty() {
            output.stderr
        } else if let Some(code) = output.status_code {
            format!("PowerShell exited with status {code}")
        } else {
            "PowerShell terminated abnormally".to_string()
        });
    }

    Ok(output.stdout)
}

/// Execute a PowerShell script silently (no console flash) and return stdout.
pub fn run_powershell(script: &str) -> Result<String, String> {
    run_powershell_timeout(script, DEFAULT_POWERSHELL_TIMEOUT)
}

/// Run an arbitrary hidden command with a timeout and return structured stdout/stderr/status.
pub fn run_hidden_output_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    run_command_with_timeout(cmd, program, timeout)
}

/// Run an arbitrary hidden command with a timeout and return stdout on success.
pub fn run_hidden_timeout(program: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let output = run_hidden_output_timeout(program, args, timeout)?;

    if !output.success {
        return Err(if !output.stderr.is_empty() {
            output.stderr
        } else if !output.stdout.is_empty() {
            output.stdout
        } else if let Some(code) = output.status_code {
            format!("{program} exited with status {code}")
        } else {
            format!("{program} terminated abnormally")
        });
    }

    Ok(output.stdout)
}

/// Run an arbitrary hidden command and return stdout on success.
pub fn run_hidden(program: &str, args: &[&str]) -> Result<String, String> {
    run_hidden_timeout(program, args, DEFAULT_HIDDEN_TIMEOUT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_escape_doubles_ascii_and_smart_single_quotes() {
        assert_eq!(ps_escape("O'Brien"), "O''Brien");
        assert_eq!(ps_escape("don\u{2019}t"), "don\u{2019}\u{2019}t");
        assert_eq!(
            ps_escape(r"C:\Users\J'Doe $100 `test`\AppData"),
            r"C:\Users\J''Doe $100 `test`\AppData"
        );
        assert_eq!(ps_escape("Café 日本語"), "Café 日本語");
        assert_eq!(ps_escape("a\0b"), "ab");
    }

    #[test]
    fn decode_output_strips_utf8_bom_and_handles_invalid_bytes() {
        let with_bom = b"\xEF\xBB\xBF{\"ok\":true}\r\n";
        assert_eq!(decode_output_bytes(with_bom), "{\"ok\":true}");

        let invalid = b"ok-\xFF-end";
        let decoded = decode_output_bytes(invalid);
        assert!(decoded.starts_with("ok-"));
        assert!(decoded.ends_with("-end"));
    }

    #[test]
    fn timeout_terminates_stalled_dummy_command_promptly() {
        let start = Instant::now();
        let err = run_powershell_timeout("Start-Sleep -Seconds 15", Duration::from_millis(350))
            .expect_err("sleeping dummy command must time out");
        let elapsed = start.elapsed();

        assert!(
            err.to_lowercase().contains("timed out"),
            "unexpected error: {err}"
        );
        assert!(
            elapsed < Duration::from_secs(6),
            "timeout took too long to terminate child: {elapsed:?}"
        );
    }

    #[test]
    fn powershell_preserves_unicode_and_handles_empty_output() {
        let empty = run_powershell(" ").expect("empty script should succeed");
        assert_eq!(empty, "");

        let out = run_powershell("Write-Output 'HWiNFO® — Café'")
            .expect("read-only unicode output should succeed");
        assert_eq!(out, "HWiNFO® — Café");
    }
}
