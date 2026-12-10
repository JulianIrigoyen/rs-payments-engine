//! The account engine. It applies one transaction at a time, in memory.

use std::collections::HashMap;
use std::fmt;

use crate::amount::Amount;

/// One transaction that changes an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transaction {
    /// Adds money to the client's account.
    Deposit {
        client: u16,
        transaction_id: u32,
        amount: Amount,
    },
    /// Takes money from the client's account.
    Withdrawal {
        client: u16,
        transaction_id: u32,
        amount: Amount,
    },
    /// Holds the amount of a stored deposit.
    Dispute { client: u16, transaction_id: u32 },
    /// Releases the hold on a disputed deposit.
    Resolve { client: u16, transaction_id: u32 },
    /// Removes a disputed deposit from the account and locks the account.
    Chargeback { client: u16, transaction_id: u32 },
}

/// The reason the engine rejects a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionError {
    /// The amount is zero or below.
    InvalidAmount,
    /// The ID belongs to a stored deposit.
    DuplicateTransactionId,
    /// The available balance is below the amount.
    InsufficientFunds,
    /// A balance does not fit in the amount type.
    Overflow,
    /// A chargeback locked the account.
    AccountLocked,
    /// The ID is not a stored deposit.
    UnknownTransaction,
    /// The deposit belongs to another client.
    ClientMismatch,
    /// The deposit is already under dispute.
    AlreadyDisputed,
    /// The deposit is not under dispute.
    NotDisputed,
}

impl fmt::Display for TransactionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidAmount => "amount must be greater than zero",
            Self::DuplicateTransactionId => "transaction id is already used",
            Self::InsufficientFunds => "insufficient funds",
            Self::Overflow => "balance overflow",
            Self::AccountLocked => "account is locked",
            Self::UnknownTransaction => "transaction id is not a stored deposit",
            Self::ClientMismatch => "deposit belongs to another client",
            Self::AlreadyDisputed => "deposit is already under dispute",
            Self::NotDisputed => "deposit is not under dispute",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for TransactionError {}

/// The balances of one client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    available: Amount,
    held: Amount,
    total: Amount,
    locked: bool,
}

impl Account {
    fn new() -> Account {
        Account {
            available: Amount::ZERO,
            held: Amount::ZERO,
            total: Amount::ZERO,
            locked: false,
        }
    }

    /// The amount the client can withdraw.
    pub fn available(&self) -> Amount {
        self.available
    }

    /// The amount under dispute.
    pub fn held(&self) -> Amount {
        self.held
    }

    /// The sum of `available` and `held`.
    pub fn total(&self) -> Amount {
        self.total
    }

    /// True after a chargeback.
    pub fn locked(&self) -> bool {
        self.locked
    }
}

/// A deposit kept for later disputes.
#[derive(Debug, Clone, Copy)]
struct StoredDeposit {
    client: u16,
    amount: Amount,
    under_dispute: bool,
}

/// The state of all accounts and stored deposits.
#[derive(Debug, Default)]
pub struct Engine {
    accounts: HashMap<u16, Account>,
    deposits: HashMap<u32, StoredDeposit>,
}

impl Engine {
    /// Makes an engine with no accounts.
    pub fn new() -> Engine {
        Engine::default()
    }

    /// Applies one transaction. On an error the balances stay the same.
    pub fn apply(&mut self, transaction: Transaction) -> Result<(), TransactionError> {
        match transaction {
            Transaction::Deposit {
                client,
                transaction_id,
                amount,
            } => self.apply_deposit(client, transaction_id, amount),
            Transaction::Withdrawal {
                client,
                transaction_id,
                amount,
            } => self.apply_withdrawal(client, transaction_id, amount),
            Transaction::Dispute {
                client,
                transaction_id,
            } => self.apply_dispute(client, transaction_id),
            Transaction::Resolve {
                client,
                transaction_id,
            } => self.apply_resolve(client, transaction_id),
            Transaction::Chargeback {
                client,
                transaction_id,
            } => self.apply_chargeback(client, transaction_id),
        }
    }

    fn apply_deposit(
        &mut self,
        client: u16,
        transaction_id: u32,
        amount: Amount,
    ) -> Result<(), TransactionError> {
        // A deposit row creates the account even when the row is rejected.
        let account = self.accounts.entry(client).or_insert_with(Account::new);
        if account.locked {
            return Err(TransactionError::AccountLocked);
        }
        if amount <= Amount::ZERO {
            return Err(TransactionError::InvalidAmount);
        }
        if self.deposits.contains_key(&transaction_id) {
            return Err(TransactionError::DuplicateTransactionId);
        }
        let new_available = account
            .available
            .checked_add(amount)
            .ok_or(TransactionError::Overflow)?;
        let new_total = account
            .total
            .checked_add(amount)
            .ok_or(TransactionError::Overflow)?;
        account.available = new_available;
        account.total = new_total;
        self.deposits.insert(
            transaction_id,
            StoredDeposit {
                client,
                amount,
                under_dispute: false,
            },
        );
        Ok(())
    }

    fn apply_withdrawal(
        &mut self,
        client: u16,
        transaction_id: u32,
        amount: Amount,
    ) -> Result<(), TransactionError> {
        // A withdrawal row creates the account even when the row is rejected.
        let account = self.accounts.entry(client).or_insert_with(Account::new);
        if account.locked {
            return Err(TransactionError::AccountLocked);
        }
        if amount <= Amount::ZERO {
            return Err(TransactionError::InvalidAmount);
        }
        if self.deposits.contains_key(&transaction_id) {
            return Err(TransactionError::DuplicateTransactionId);
        }
        if account.available < amount {
            return Err(TransactionError::InsufficientFunds);
        }
        let new_available = account
            .available
            .checked_sub(amount)
            .ok_or(TransactionError::Overflow)?;
        let new_total = account
            .total
            .checked_sub(amount)
            .ok_or(TransactionError::Overflow)?;
        account.available = new_available;
        account.total = new_total;
        Ok(())
    }

    fn apply_dispute(&mut self, client: u16, transaction_id: u32) -> Result<(), TransactionError> {
        let deposit = self
            .deposits
            .get_mut(&transaction_id)
            .ok_or(TransactionError::UnknownTransaction)?;
        if deposit.client != client {
            return Err(TransactionError::ClientMismatch);
        }
        let account = self
            .accounts
            .get_mut(&client)
            .ok_or(TransactionError::UnknownTransaction)?;
        if account.locked {
            return Err(TransactionError::AccountLocked);
        }
        if deposit.under_dispute {
            return Err(TransactionError::AlreadyDisputed);
        }
        let new_available = account
            .available
            .checked_sub(deposit.amount)
            .ok_or(TransactionError::Overflow)?;
        let new_held = account
            .held
            .checked_add(deposit.amount)
            .ok_or(TransactionError::Overflow)?;
        account.available = new_available;
        account.held = new_held;
        deposit.under_dispute = true;
        Ok(())
    }

    fn apply_resolve(&mut self, client: u16, transaction_id: u32) -> Result<(), TransactionError> {
        let (account, deposit) = Self::disputed_deposit(
            &mut self.accounts,
            &mut self.deposits,
            client,
            transaction_id,
        )?;
        let new_held = account
            .held
            .checked_sub(deposit.amount)
            .ok_or(TransactionError::Overflow)?;
        let new_available = account
            .available
            .checked_add(deposit.amount)
            .ok_or(TransactionError::Overflow)?;
        account.held = new_held;
        account.available = new_available;
        deposit.under_dispute = false;
        Ok(())
    }

    fn apply_chargeback(
        &mut self,
        client: u16,
        transaction_id: u32,
    ) -> Result<(), TransactionError> {
        let (account, deposit) = Self::disputed_deposit(
            &mut self.accounts,
            &mut self.deposits,
            client,
            transaction_id,
        )?;
        let new_held = account
            .held
            .checked_sub(deposit.amount)
            .ok_or(TransactionError::Overflow)?;
        let new_total = account
            .total
            .checked_sub(deposit.amount)
            .ok_or(TransactionError::Overflow)?;
        account.held = new_held;
        account.total = new_total;
        account.locked = true;
        Ok(())
    }

    /// Finds an unlocked account and its deposit under dispute. Resolve and chargeback share it.
    fn disputed_deposit<'engine>(
        accounts: &'engine mut HashMap<u16, Account>,
        deposits: &'engine mut HashMap<u32, StoredDeposit>,
        client: u16,
        transaction_id: u32,
    ) -> Result<(&'engine mut Account, &'engine mut StoredDeposit), TransactionError> {
        let deposit = deposits
            .get_mut(&transaction_id)
            .ok_or(TransactionError::UnknownTransaction)?;
        if deposit.client != client {
            return Err(TransactionError::ClientMismatch);
        }
        let account = accounts
            .get_mut(&client)
            .ok_or(TransactionError::UnknownTransaction)?;
        if account.locked {
            return Err(TransactionError::AccountLocked);
        }
        if !deposit.under_dispute {
            return Err(TransactionError::NotDisputed);
        }
        Ok((account, deposit))
    }

    /// Returns the account of a client, if the engine has seen the client.
    pub fn account(&self, client: u16) -> Option<&Account> {
        self.accounts.get(&client)
    }

    /// Lists every account with its client ID, in no fixed order.
    pub fn accounts(&self) -> impl Iterator<Item = (u16, &Account)> {
        self.accounts
            .iter()
            .map(|(client, account)| (*client, account))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amount(text: &str) -> Amount {
        Amount::parse(text).unwrap()
    }

    /// The amount below zero with the size of `text`. The parser accepts no sign.
    fn negative_amount(text: &str) -> Amount {
        Amount::ZERO.checked_sub(amount(text)).unwrap()
    }

    fn deposit(client: u16, transaction_id: u32, text: &str) -> Transaction {
        Transaction::Deposit {
            client,
            transaction_id,
            amount: amount(text),
        }
    }

    fn withdrawal(client: u16, transaction_id: u32, text: &str) -> Transaction {
        Transaction::Withdrawal {
            client,
            transaction_id,
            amount: amount(text),
        }
    }

    /// Checks the balances of a client and that `available + held == total`.
    fn assert_balances(engine: &Engine, client: u16, available: &str, held: &str, total: &str) {
        let account = engine.account(client).unwrap();
        assert_eq!(account.available(), amount(available));
        assert_eq!(account.held(), amount(held));
        assert_eq!(account.total(), amount(total));
        assert_eq!(
            account.available().checked_add(account.held()),
            Some(account.total())
        );
    }

    #[test]
    fn deposit_creates_account() {
        let mut engine = Engine::new();
        assert_eq!(engine.apply(deposit(1, 1, "1.5")), Ok(()));
        assert_balances(&engine, 1, "1.5", "0", "1.5");
    }

    #[test]
    fn two_deposits_add_up() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "1.5")).unwrap();
        engine.apply(deposit(1, 2, "2.25")).unwrap();
        assert_balances(&engine, 1, "3.75", "0", "3.75");
    }

    #[test]
    fn withdrawal_lowers_balances() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        assert_eq!(engine.apply(withdrawal(1, 2, "1.5")), Ok(()));
        assert_balances(&engine, 1, "3.5", "0", "3.5");
    }

    #[test]
    fn withdrawal_of_full_available_leaves_zero() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        assert_eq!(engine.apply(withdrawal(1, 2, "5")), Ok(()));
        assert_balances(&engine, 1, "0", "0", "0");
    }

    #[test]
    fn withdrawal_above_available_is_rejected() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        assert_eq!(
            engine.apply(withdrawal(1, 2, "5.0001")),
            Err(TransactionError::InsufficientFunds)
        );
        assert_balances(&engine, 1, "5", "0", "5");
    }

    #[test]
    fn withdrawal_for_new_client_leaves_zero_account() {
        let mut engine = Engine::new();
        assert_eq!(
            engine.apply(withdrawal(7, 1, "1")),
            Err(TransactionError::InsufficientFunds)
        );
        assert_balances(&engine, 7, "0", "0", "0");
    }

    #[test]
    fn zero_amount_is_rejected() {
        let mut engine = Engine::new();
        assert_eq!(
            engine.apply(deposit(1, 1, "0")),
            Err(TransactionError::InvalidAmount)
        );
        assert_eq!(
            engine.apply(withdrawal(1, 2, "0.0000")),
            Err(TransactionError::InvalidAmount)
        );
        assert_balances(&engine, 1, "0", "0", "0");
    }

    #[test]
    fn dispute_of_unknown_id_for_new_client_creates_no_account() {
        let mut engine = Engine::new();
        assert_eq!(
            engine.apply(dispute(5, 99)),
            Err(TransactionError::UnknownTransaction)
        );
        assert!(engine.account(5).is_none());
    }

    #[test]
    fn rejected_resolve_and_chargeback_create_no_account() {
        let mut engine = Engine::new();
        assert_eq!(
            engine.apply(resolve(5, 99)),
            Err(TransactionError::UnknownTransaction)
        );
        assert_eq!(
            engine.apply(chargeback(5, 99)),
            Err(TransactionError::UnknownTransaction)
        );
        assert!(engine.account(5).is_none());
    }

    #[test]
    fn deposit_with_stored_deposit_id_is_rejected() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        assert_eq!(
            engine.apply(deposit(1, 1, "2")),
            Err(TransactionError::DuplicateTransactionId)
        );
        assert_balances(&engine, 1, "5", "0", "5");
    }

    #[test]
    fn withdrawal_with_stored_deposit_id_is_rejected() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        assert_eq!(
            engine.apply(withdrawal(1, 1, "2")),
            Err(TransactionError::DuplicateTransactionId)
        );
        assert_balances(&engine, 1, "5", "0", "5");
    }

    #[test]
    fn overflowing_deposit_is_rejected() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "922337203685477.5807")).unwrap();
        assert_eq!(
            engine.apply(deposit(1, 2, "0.0001")),
            Err(TransactionError::Overflow)
        );
        assert_balances(
            &engine,
            1,
            "922337203685477.5807",
            "0",
            "922337203685477.5807",
        );
        assert_eq!(
            engine.apply(deposit(1, 3, "1")),
            Err(TransactionError::Overflow)
        );
    }

    #[test]
    fn clients_stay_separate() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        engine.apply(deposit(2, 2, "3")).unwrap();
        engine.apply(withdrawal(2, 3, "1")).unwrap();
        assert_balances(&engine, 1, "5", "0", "5");
        assert_balances(&engine, 2, "2", "0", "2");
        assert!(engine.account(3).is_none());
    }

    fn dispute(client: u16, transaction_id: u32) -> Transaction {
        Transaction::Dispute {
            client,
            transaction_id,
        }
    }

    fn resolve(client: u16, transaction_id: u32) -> Transaction {
        Transaction::Resolve {
            client,
            transaction_id,
        }
    }

    fn chargeback(client: u16, transaction_id: u32) -> Transaction {
        Transaction::Chargeback {
            client,
            transaction_id,
        }
    }

    /// An engine where client 1 deposited 5 (ID 1) and client 2 deposited 3 (ID 2).
    fn engine_with_two_clients() -> Engine {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        engine.apply(deposit(2, 2, "3")).unwrap();
        engine
    }

    /// An engine where client 1 has a chargeback on deposit ID 1 and is locked.
    fn engine_with_locked_client() -> Engine {
        let mut engine = engine_with_two_clients();
        engine.apply(deposit(1, 3, "2")).unwrap();
        engine.apply(dispute(1, 1)).unwrap();
        engine.apply(chargeback(1, 1)).unwrap();
        engine
    }

    #[test]
    fn dispute_moves_amount_to_held() {
        let mut engine = engine_with_two_clients();
        assert_eq!(engine.apply(dispute(1, 1)), Ok(()));
        assert_balances(&engine, 1, "0", "5", "5");
        assert_balances(&engine, 2, "3", "0", "3");
    }

    #[test]
    fn dispute_after_withdrawal_makes_available_negative() {
        let mut engine = engine_with_two_clients();
        engine.apply(withdrawal(1, 3, "4")).unwrap();
        assert_eq!(engine.apply(dispute(1, 1)), Ok(()));
        let account = engine.account(1).unwrap();
        assert_eq!(account.available(), negative_amount("4"));
        assert_eq!(account.held(), amount("5"));
        assert_eq!(account.total(), amount("1"));
        assert_eq!(
            account.available().checked_add(account.held()),
            Some(account.total())
        );
    }

    #[test]
    fn dispute_of_unknown_id_is_rejected() {
        let mut engine = engine_with_two_clients();
        assert_eq!(
            engine.apply(dispute(1, 99)),
            Err(TransactionError::UnknownTransaction)
        );
        assert_balances(&engine, 1, "5", "0", "5");
    }

    #[test]
    fn dispute_of_withdrawal_id_is_rejected() {
        let mut engine = engine_with_two_clients();
        engine.apply(withdrawal(1, 3, "1")).unwrap();
        assert_eq!(
            engine.apply(dispute(1, 3)),
            Err(TransactionError::UnknownTransaction)
        );
        assert_balances(&engine, 1, "4", "0", "4");
    }

    #[test]
    fn dispute_from_other_client_is_rejected() {
        let mut engine = engine_with_two_clients();
        assert_eq!(
            engine.apply(dispute(2, 1)),
            Err(TransactionError::ClientMismatch)
        );
        assert_balances(&engine, 1, "5", "0", "5");
        assert_balances(&engine, 2, "3", "0", "3");
    }

    #[test]
    fn dispute_from_other_client_creates_no_account() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "5")).unwrap();
        assert_eq!(
            engine.apply(dispute(2, 1)),
            Err(TransactionError::ClientMismatch)
        );
        assert!(engine.account(2).is_none());
        assert_balances(&engine, 1, "5", "0", "5");
    }

    #[test]
    fn dispute_twice_is_rejected() {
        let mut engine = engine_with_two_clients();
        engine.apply(dispute(1, 1)).unwrap();
        assert_eq!(
            engine.apply(dispute(1, 1)),
            Err(TransactionError::AlreadyDisputed)
        );
        assert_balances(&engine, 1, "0", "5", "5");
    }

    #[test]
    fn resolve_moves_amount_back_to_available() {
        let mut engine = engine_with_two_clients();
        engine.apply(dispute(1, 1)).unwrap();
        assert_eq!(engine.apply(resolve(1, 1)), Ok(()));
        assert_balances(&engine, 1, "5", "0", "5");
    }

    #[test]
    fn resolve_errors_change_nothing() {
        let mut engine = engine_with_two_clients();
        assert_eq!(
            engine.apply(resolve(1, 99)),
            Err(TransactionError::UnknownTransaction)
        );
        assert_eq!(
            engine.apply(resolve(1, 1)),
            Err(TransactionError::NotDisputed)
        );
        engine.apply(dispute(1, 1)).unwrap();
        assert_eq!(
            engine.apply(resolve(2, 1)),
            Err(TransactionError::ClientMismatch)
        );
        assert_balances(&engine, 1, "0", "5", "5");
        assert_balances(&engine, 2, "3", "0", "3");
    }

    #[test]
    fn deposit_can_be_disputed_again_after_resolve() {
        let mut engine = engine_with_two_clients();
        engine.apply(dispute(1, 1)).unwrap();
        engine.apply(resolve(1, 1)).unwrap();
        assert_eq!(engine.apply(dispute(1, 1)), Ok(()));
        assert_balances(&engine, 1, "0", "5", "5");
    }

    #[test]
    fn chargeback_lowers_held_and_total_and_locks() {
        let mut engine = engine_with_two_clients();
        engine.apply(deposit(1, 3, "2")).unwrap();
        engine.apply(dispute(1, 1)).unwrap();
        assert_eq!(engine.apply(chargeback(1, 1)), Ok(()));
        assert_balances(&engine, 1, "2", "0", "2");
        assert!(engine.account(1).unwrap().locked());
        assert!(!engine.account(2).unwrap().locked());
    }

    #[test]
    fn chargeback_errors_change_nothing() {
        let mut engine = engine_with_two_clients();
        assert_eq!(
            engine.apply(chargeback(1, 99)),
            Err(TransactionError::UnknownTransaction)
        );
        assert_eq!(
            engine.apply(chargeback(1, 1)),
            Err(TransactionError::NotDisputed)
        );
        engine.apply(dispute(1, 1)).unwrap();
        assert_eq!(
            engine.apply(chargeback(2, 1)),
            Err(TransactionError::ClientMismatch)
        );
        assert_balances(&engine, 1, "0", "5", "5");
        assert_balances(&engine, 2, "3", "0", "3");
        assert!(!engine.account(1).unwrap().locked());
    }

    #[test]
    fn locked_account_rejects_every_row() {
        let mut engine = engine_with_locked_client();
        let rows = [
            deposit(1, 10, "1"),
            withdrawal(1, 11, "1"),
            dispute(1, 3),
            resolve(1, 3),
            chargeback(1, 3),
        ];
        for row in rows {
            assert_eq!(engine.apply(row), Err(TransactionError::AccountLocked));
        }
        assert_balances(&engine, 1, "2", "0", "2");
        assert!(engine.account(1).unwrap().locked());
    }

    #[test]
    fn locked_account_does_not_block_other_clients() {
        let mut engine = engine_with_locked_client();
        assert_eq!(engine.apply(deposit(2, 10, "1")), Ok(()));
        assert_eq!(engine.apply(dispute(2, 2)), Ok(()));
        assert_balances(&engine, 2, "1", "3", "4");
    }

    #[test]
    fn chargeback_keeps_deposit_id_as_duplicate() {
        let mut engine = engine_with_locked_client();
        assert_eq!(
            engine.apply(deposit(2, 1, "1")),
            Err(TransactionError::DuplicateTransactionId)
        );
    }

    #[test]
    fn negative_amount_is_rejected() {
        let mut engine = Engine::new();
        let negative = negative_amount("1");
        assert_eq!(
            engine.apply(Transaction::Deposit {
                client: 1,
                transaction_id: 1,
                amount: negative,
            }),
            Err(TransactionError::InvalidAmount)
        );
        assert_eq!(
            engine.apply(Transaction::Withdrawal {
                client: 1,
                transaction_id: 2,
                amount: negative,
            }),
            Err(TransactionError::InvalidAmount)
        );
        assert_balances(&engine, 1, "0", "0", "0");
    }

    #[test]
    fn accounts_lists_every_client() {
        let mut engine = engine_with_two_clients();
        engine.apply(deposit(3, 3, "1")).unwrap();
        let mut clients: Vec<u16> = engine.accounts().map(|(client, _)| client).collect();
        clients.sort_unstable();
        assert_eq!(clients, vec![1, 2, 3]);
        for (_, account) in engine.accounts() {
            assert_eq!(
                account.available().checked_add(account.held()),
                Some(account.total())
            );
        }
    }

    #[test]
    fn dispute_that_overflows_changes_nothing() {
        let mut engine = Engine::new();
        engine.apply(deposit(1, 1, "922337203685477.5807")).unwrap();
        engine
            .apply(withdrawal(1, 2, "922337203685477.5807"))
            .unwrap();
        engine.apply(deposit(1, 3, "1")).unwrap();
        assert_eq!(engine.apply(dispute(1, 1)), Ok(()));
        assert_eq!(engine.apply(dispute(1, 3)), Err(TransactionError::Overflow));
        let account = engine.account(1).unwrap();
        assert_eq!(account.available(), negative_amount("922337203685476.5807"));
        assert_eq!(account.held(), amount("922337203685477.5807"));
        assert_eq!(account.total(), amount("1"));
        assert_eq!(
            account.available().checked_add(account.held()),
            Some(account.total())
        );
    }

    #[test]
    fn errors_have_messages() {
        let errors = [
            TransactionError::InvalidAmount,
            TransactionError::DuplicateTransactionId,
            TransactionError::InsufficientFunds,
            TransactionError::Overflow,
            TransactionError::AccountLocked,
            TransactionError::UnknownTransaction,
            TransactionError::ClientMismatch,
            TransactionError::AlreadyDisputed,
            TransactionError::NotDisputed,
        ];
        for error in errors {
            assert!(!error.to_string().is_empty());
        }
    }
}
