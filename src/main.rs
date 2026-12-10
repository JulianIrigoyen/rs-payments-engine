use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use payments_engine::engine::Engine;
use payments_engine::input::InputRow;

const REQUIRED_COLUMNS: [&str; 4] = ["type", "client", "tx", "amount"];

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [input_path] = arguments.as_slice() else {
        let _ = writeln!(
            io::stderr().lock(),
            "usage: payments-engine <transactions.csv>"
        );
        return ExitCode::FAILURE;
    };
    match run(input_path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(input_path: &str) -> Result<(), Box<dyn Error>> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        // Dispute rows may have no amount column.
        .flexible(true)
        .from_path(input_path)?;
    let headers = reader.byte_headers()?.clone();
    check_required_columns(&headers)?;

    // One buffered handle. A failed write, such as a closed pipe, must not panic.
    let mut error_output = BufWriter::new(io::stderr().lock());
    let mut engine = Engine::new();
    let mut record = csv::ByteRecord::new();
    while reader.read_byte_record(&mut record)? {
        let line_number = record.position().map_or(0, |position| position.line());
        let transaction = match record
            .deserialize::<InputRow>(Some(&headers))
            .map_err(|error| error.to_string())
            .and_then(|row| row.into_transaction().map_err(|error| error.to_string()))
        {
            Ok(transaction) => transaction,
            Err(reason) => {
                let _ = writeln!(error_output, "skipped line {line_number}: {reason}");
                continue;
            }
        };
        if let Err(error) = engine.apply(transaction) {
            let _ = writeln!(error_output, "skipped line {line_number}: {error}");
        }
    }
    let _ = error_output.flush();

    write_accounts(&engine)
}

/// Rejects a file whose header lacks a required column. It is probably the wrong file.
fn check_required_columns(headers: &csv::ByteRecord) -> Result<(), Box<dyn Error>> {
    let missing_columns: Vec<&str> = REQUIRED_COLUMNS
        .into_iter()
        .filter(|column| !headers.iter().any(|header| header == column.as_bytes()))
        .collect();
    if missing_columns.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "input is missing required column(s): {}",
            missing_columns.join(", ")
        )
        .into())
    }
}

fn write_accounts(engine: &Engine) -> Result<(), Box<dyn Error>> {
    let mut writer = csv::Writer::from_writer(io::stdout().lock());
    writer.write_record(["client", "available", "held", "total", "locked"])?;
    // Sorted by client ID for deterministic output in tests and diffs.
    let mut client_ids: Vec<u16> = engine.accounts().map(|(client, _)| client).collect();
    client_ids.sort_unstable();
    for client in client_ids {
        let Some(account) = engine.account(client) else {
            continue;
        };
        writer.write_record([
            client.to_string(),
            account.available().to_string(),
            account.held().to_string(),
            account.total().to_string(),
            account.locked().to_string(),
        ])?;
    }
    writer.flush()?;
    Ok(())
}
