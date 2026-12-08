use std::env;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

struct SourceFile(PathBuf);

impl SourceFile {
    fn new(extension: &str, source: &str) -> Self {
        let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "potoo-potoo-ap-csp-{}-{id}.{extension}",
            std::process::id()
        ));
        fs::write(&path, source).expect("temporary source should be writable");
        Self(path)
    }
}

impl Drop for SourceFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run_source(source: &str, prefix_args: &[&str], input: Option<&[u8]>) -> Output {
    let source = SourceFile::new("apcsp", source);
    let mut child = Command::new(env!("CARGO_BIN_EXE_potoo-ap-csp"))
        .args(prefix_args)
        .arg(&source.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("CLI should start");
    if let Some(input) = input {
        child
            .stdin
            .as_mut()
            .expect("stdin should be piped")
            .write_all(input)
            .expect("test input should be writable");
    }
    drop(child.stdin.take());
    child.wait_with_output().expect("CLI should finish")
}

fn assert_output(output: &Output, expected: &[u8]) {
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, expected);
}

#[test]
fn cli_runs_documented_example_and_matches_exact_stdout() {
    let output = run_source("DISPLAY(\"Hello, AP CSP!\")\n", &[], None);
    assert_output(&output, b"Hello, AP CSP! ");
}

#[test]
fn cli_reads_standard_input_and_matches_exact_stdout() {
    let output = run_source("DISPLAY(INPUT())\n", &[], Some(b"42\n"));
    assert_output(&output, b"42 ");
}

#[test]
fn cli_executes_reference_feature_and_matches_exact_stdout() {
    let output = run_source(
        "sum ← 0\nFOR EACH item IN [1, 2, 3] {\n  sum ← sum + item\n}\nDISPLAY(sum)\n",
        &[],
        None,
    );
    assert_output(&output, b"6 ");
}

#[test]
fn cli_rejects_malformed_source_with_useful_diagnostic() {
    let output = run_source("DISPLAY(\n", &[], None);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("1:"),
        "missing source line and column: {stderr}"
    );
    assert!(
        stderr.to_lowercase().contains("expected"),
        "missing useful diagnostic: {stderr}"
    );
}

#[test]
fn cli_flushes_display_before_waiting_for_input() {
    let source = SourceFile::new("apcsp", "DISPLAY(\"prompt\")\nDISPLAY(INPUT())\n");
    let mut child = Command::new(env!("CARGO_BIN_EXE_potoo-ap-csp"))
        .arg(&source.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("CLI should start");
    let mut stdout = child.stdout.take().expect("stdout should be piped");
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut prompt = vec![0; b"prompt ".len()];
        let result = stdout.read_exact(&mut prompt);
        let _ = sender.send((result, prompt, stdout));
    });

    let received = receiver.recv_timeout(Duration::from_secs(2));
    if received.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        let _ = reader.join();
        panic!("CLI did not flush displayed text before reading input");
    }
    let (read_result, prompt, mut stdout) = received.expect("prompt should arrive");
    read_result.expect("prompt should be readable");
    assert_eq!(prompt, b"prompt ");

    child
        .stdin
        .as_mut()
        .expect("stdin should be piped")
        .write_all(b"42\n")
        .expect("input should be writable");
    drop(child.stdin.take());

    let mut remainder = Vec::new();
    stdout
        .read_to_end(&mut remainder)
        .expect("remaining output should be readable");
    assert!(child.wait().expect("CLI should finish").success());
    assert_eq!(remainder, b"42 ");
    reader.join().expect("stdout reader should finish");
}
