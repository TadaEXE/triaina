use std::{
    io::Write,
    process::{Command, Stdio},
};

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_triaina"));
    cmd.current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    cmd
}

#[test]
fn command_line_counter_trace() {
    let result = cli()
        .args([
            "run",
            "examples/counter.tri",
            "--bench",
            "count",
            "--ticks",
            "101",
            "--at",
            "20:t+",
            "--at",
            "45:t0",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"-1 Q 0\n25 Q +\n");
}

#[test]
fn interactive_input_errors_leave_state_unchanged() {
    let mut process = cli()
        .args(["run", "examples/counter.tri", "--interactive"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(b"t+\nt--\n:advance 26\n:reset\n:step\n:show\n:quit\n")
        .unwrap();
    let result = process.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        b"-1 Q 0\n25 Q +\n-1 Q 0\n0 input t_key [t] 0\n0 Q 0\n"
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("Expected 1 trits"));
}

#[test]
fn check_test_and_failure_status() {
    for arg in ["check", "test"] {
        assert!(
            cli()
                .args([arg, "examples/adder.tri"])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let failed = cli()
        .args(["test", "examples/counter.tri", "--limit", "25"])
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("FAILED counter steps"));
}

#[test]
fn invalid_options_fail_before_producing_a_trace() {
    for pair in [["--at", "2:t+"], ["--at", "0:x+"], ["--hz", "0"]] {
        let result = cli()
            .args(["run", "examples/counter.tri"])
            .args(pair)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn interactive_help_lists_inputs_without_stepping_or_polluting_the_trace() {
    let mut child = cli()
        .args(["run", "examples/counter.tri", "--interactive"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b":help\n:?\nstep\n:typo\nt+\n:step\n:show\n:advance 25\n:quit\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        b"-1 Q 0\n0 input t_key [t] +\n0 Q 0\n25 Q +\n"
    );
    let help = String::from_utf8_lossy(&result.stderr);
    assert_eq!(help.matches("Interactive commands").count(), 2);
    assert!(help.contains("Unknown command :typo"));
    assert!(help.contains(":advance N") && help.contains("t+") && help.contains("t_key"));
}

#[test]
fn interactive_short_commands() {
    let mut child = cli()
        .args(["run", "examples/counter.tri", "--interactive"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"t+\n:ls\n:s\n:ls\n:10\n:ls\n:r\n:q\n:ls\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(result.stdout, b"-1 Q 0\n-1 input t_key [t] 0\n-1 Q 0\n0 input t_key [t] +\n0 Q 0\n10 input t_key [t] +\n10 Q 0\n-1 Q 0\n");
}

fn examples(folder: &str) -> Vec<std::path::PathBuf> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(folder);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "tri"))
        .collect();
    assert!(!files.is_empty(), "No examples in {}", dir.display());
    files.sort();
    files
}

#[test]
fn runnable_examples_have_a_bench_and_passing_tests() {
    for file in examples("") {
        for command in ["test", "run"] {
            let result = cli().arg(command).arg(&file).output().unwrap();
            assert!(
                result.status.success(),
                "{command} {}: {}",
                file.display(),
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }
}

#[test]
fn faulty_examples_fail_with_the_expected_diagnostic() {
    for file in examples("faulty") {
        let source = std::fs::read_to_string(&file).unwrap();
        let expected = source
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("// expect: "))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| panic!("Missing expected diagnostic in {}", file.display()));
        let result = cli().arg("check").arg(&file).output().unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(
            result.status.code(),
            Some(1),
            "{}: {stderr}",
            file.display()
        );
        assert!(
            stderr
                .lines()
                .next()
                .is_some_and(|line| line.contains(&format!(": {expected}"))),
            "{} expected {expected}, got {stderr}",
            file.display()
        );
    }
}
