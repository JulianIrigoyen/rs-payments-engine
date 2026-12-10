# payments-engine

A small program. It reads a CSV of transactions, updates client accounts and prints the accounts as CSV.
It handles deposits, withdrawals, disputes, resolves and chargebacks.

## 1. Build and run

```
cargo build
cargo run -- transactions.csv > accounts.csv
```

The input file is the only argument. The accounts go to stdout. Messages about bad rows go to stderr.

## 2. Assumptions

1. After a chargeback the account is locked. Every later row for that client is ignored.
2. A dispute, resolve or chargeback for the transaction of another client is ignored.
3. Only deposits can be disputed. Withdrawals are not stored.
4. `available` may go negative after a dispute. The client owes the difference.
5. A deposit or withdrawal with the ID of a stored deposit is ignored. A dispute of a transaction already under dispute is ignored. The input promises unique IDs and withdrawals are not stored, so a repeated withdrawal ID is not detected.
6. A bad row is skipped with one line on stderr. Bad means: a bad number, an unknown type, more than 4 decimal places, a zero amount or a negative amount.
7. The output always prints 4 decimal places (`1.5000`).
8. A deposit or withdrawal row creates the client's account once it parses into a transaction. A new account that the engine then rejects (a zero amount, a duplicate ID, insufficient funds or overflow) stays at zero. A row that does not parse creates no account — a bad or missing amount, more than 4 decimal places, a sign, or an unknown type is skipped before the engine. A dispute, resolve or chargeback never creates an account.

More assumptions:

- A file whose header is missing a required column is rejected with exit code 1, because it is likely the wrong file.
- An amount with trailing zeros past four places is accepted (`1.00000` means `1.0000`). Real extra precision is rejected.
- Amounts must look like `1`, `1.5` or `0.0001`. No sign, no `.5`, no `5.`.
- A resolved deposit can be disputed again.
- Row type names are lowercase.
- The output has one row for each client, sorted by client ID.

## 3. Correctness

Run the tests with `cargo test`.

- Unit tests in `amount`: parsing, bad text, overflow and printing.
- Unit tests in `engine`: each transaction type, each ignore case, the locked account and overflow. Every engine test checks `available + held == total`.
- Unit tests in `input`: the five types, an unknown type, a missing amount and a bad amount.
- Integration tests in `tests/cli.rs`: they run the real binary on `tests/fixtures/transactions.csv`. They compare stdout with `tests/fixtures/expected_accounts.csv`, check the stderr lines and check the usage line, a bad header, a negative amount and that a missing file gives exit code 1.

I computed the expected file by hand from the rules. Then I compared it with the binary output.

Check the coverage with `cargo llvm-cov --summary-only`. Measured line coverage: 99.77%.

## 4. Safety and errors

- No `unsafe`. The crate sets `unsafe_code = "forbid"`.
- No `unwrap`, `expect` or `panic!` outside tests. Clippy denies them.
- No floats for money. An amount is an `i64` of ten-thousandths. The math is checked. An overflow rejects the row.
- A bad row is skipped. One line `skipped line <N>: <reason>` goes to stderr and the run goes on.
- A file that cannot open, or an I/O error, prints `error: <message>` and gives exit code 1. A wrong number of arguments prints a usage line and gives exit code 1.

## 5. Efficiency and memory

The program streams the CSV. It reads one row at a time into one reused record. It never holds the whole file.

Memory holds:

- one account for each client, at most 65,536;
- one entry for each stored deposit, because only deposits can be disputed.

Withdrawals are not stored.

The dev profile builds at `opt-level = 3`, so `cargo run` reaches release-like throughput (about 490k rows/s rises toward the release 4.9M rows/s). Overflow checks stay on.

Measured memory:

- Peak memory is about 84 bytes for each stored deposit. 20 million deposits need about 1.68 GB.
- A stream of 50 million rows with no deposits holds flat at about 2.3 MB.
- Deposits sit in a map keyed by the `u32` transaction ID. At the limit of about 4.29 billion deposits, the map needs hundreds of GB and does not fit. The ID space also runs out.

A production system would not keep every deposit in memory. It would store deposits in a database and drop deposits that can no longer be disputed. It would also shard the clients across machines.

## 6. Concurrency

The engine is single-threaded and has no locks.

For many concurrent TCP streams, a server would shard the clients by ID. Each shard has its own thread and its own `Engine`. Each stream sends its rows to the shard of the client in the row. The rows for one client stay in order and no lock is needed. This is not built.

## 7. Layout

- `src/main.rs`: reads the file, feeds the engine, writes the accounts.
- `src/lib.rs`: lists the modules.
- `src/amount.rs`: the money type, its parser and its printing.
- `src/engine.rs`: accounts, stored deposits and the rules for each transaction.
- `src/input.rs`: the CSV row and its conversion to a transaction.
- `tests/cli.rs`: integration tests that run the binary.
- `tests/fixtures/transactions.csv`: the sample input.
- `tests/fixtures/expected_accounts.csv`: the expected output for the sample.
