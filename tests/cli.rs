use std::process::{Command, Stdio};

use payments_engine::amount::Amount;

fn run_binary(arguments: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new(env!("CARGO_BIN_EXE_payments-engine"))
        .args(arguments)
        .output()
}

#[test]
fn fixture_produces_expected_accounts() {
    let fixture_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/transactions.csv"
    );
    let expected_stdout = include_str!("fixtures/expected_accounts.csv");

    let output = run_binary(&[fixture_path]).unwrap();

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, expected_stdout);

    // Four rows are rejected: lines 6, 15, 16 and 17 of the fixture.
    let stderr = String::from_utf8(output.stderr).unwrap();
    let skipped_lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("skipped line"))
        .collect();
    assert_eq!(
        skipped_lines,
        vec![
            "skipped line 6: insufficient funds",
            "skipped line 15: account is locked",
            "skipped line 16: unknown transaction type `transfer`",
            "skipped line 17: amount has more than 4 decimal places",
        ]
    );

    for line in stdout.lines().skip(1) {
        let fields: Vec<&str> = line.split(',').collect();
        let available = Amount::parse(fields[1]).unwrap();
        let held = Amount::parse(fields[2]).unwrap();
        let total = Amount::parse(fields[3]).unwrap();
        assert_eq!(available.checked_add(held), Some(total));
    }
}

/// Writes `contents` to a file in the temp folder, runs the binary on it and removes the file.
fn run_on_contents(file_name: &str, contents: &str) -> std::io::Result<std::process::Output> {
    let input_path = std::env::temp_dir().join(format!(
        "payments-engine-{}-{file_name}",
        std::process::id()
    ));
    std::fs::write(&input_path, contents)?;
    let output = Command::new(env!("CARGO_BIN_EXE_payments-engine"))
        .arg(&input_path)
        .output();
    std::fs::remove_file(&input_path)?;
    output
}

#[test]
fn no_argument_prints_usage() {
    let output = run_binary(&[]).unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("usage:"), "stderr was: {stderr}");
}

#[test]
fn two_arguments_print_usage() {
    let output = run_binary(&["first.csv", "second.csv"]).unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("usage:"), "stderr was: {stderr}");
}

#[test]
fn negative_amount_row_is_skipped_and_creates_no_account() {
    let output = run_on_contents(
        "negative.csv",
        "type, client, tx, amount\ndeposit, 1, 1, -5\n",
    )
    .unwrap();

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, "client,available,held,total,locked\n");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("skipped line 2"), "stderr was: {stderr}");
}

#[test]
fn file_without_header_exits_with_error() {
    let output = run_on_contents("no-header.csv", "deposit, 1, 1, 10\ndeposit, 1, 2, 5\n").unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("error:"), "stderr was: {stderr}");
}

#[test]
fn file_with_misspelled_column_exits_with_error() {
    let output = run_on_contents(
        "misspelled.csv",
        "type, client, transaction, amount\ndeposit, 1, 1, 10\n",
    )
    .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("error:"), "stderr was: {stderr}");
}

#[test]
fn header_only_file_prints_header_line() {
    let output = run_on_contents("header-only.csv", "type, client, tx, amount\n").unwrap();

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, "client,available,held,total,locked\n");
}

#[test]
fn missing_file_exits_with_error() {
    let output = run_binary(&["tests/fixtures/does-not-exist.csv"]).unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("error:"), "stderr was: {stderr}");
}

#[test]
fn closed_stderr_pipe_does_not_panic() {
    let mut contents = String::from("type, client, tx, amount\n");
    for _ in 0..5000 {
        contents.push_str("transfer, 1, 1, 1\n");
    }
    let input_path = std::env::temp_dir().join(format!(
        "payments-engine-{}-closed-pipe.csv",
        std::process::id()
    ));
    std::fs::write(&input_path, contents).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_payments-engine"))
        .arg(&input_path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Dropping the read end closes the pipe before the child writes its messages.
    drop(child.stderr.take());
    let status = child.wait().unwrap();
    std::fs::remove_file(&input_path).unwrap();

    assert_ne!(status.code(), Some(101));
    assert_eq!(status.code(), Some(0));
}

#[test]
fn closed_stderr_pipe_on_usage_does_not_panic() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_payments-engine"))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stderr.take());
    let status = child.wait().unwrap();

    assert_ne!(status.code(), Some(101));
    assert_eq!(status.code(), Some(1));
}

#[test]
fn closed_stderr_pipe_on_error_does_not_panic() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_payments-engine"))
        .arg("tests/fixtures/does-not-exist.csv")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stderr.take());
    let status = child.wait().unwrap();

    assert_ne!(status.code(), Some(101));
    assert_eq!(status.code(), Some(1));
}
