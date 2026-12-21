# Tranche Contract

Institutional-grade yield tranche contract for Stellar/Soroban.

The tranche contract enables risk-stratified yield distribution by issuing separate class tokens (Senior, Mezzanine, Junior) backed by an underlying RWA asset. Each class has its own cap, balance tracking, and waterfall payment logic.

## Overview

Users deposit underlying assets into a chosen tranche class and receive class tokens in return. The deposit amount is converted to class tokens using a fixed exchange rate per class.

## Entry Points

### Initialization

- **`__constructor(admin: Address, config: TrancheConfig)`** — Initializes the contract with admin, underlying token, tranche classes, and optional compliance contract.
  - Requires `admin.require_auth()`
  - Reads decimals from underlying token
  - Validates configuration (1-10 classes, positive exchange rates, non-negative caps)
  - Initializes total supply and cap tracking for each class

### Deposit

- **`deposit(from: Address, class_id: u32, amount: i128) -> i128`** — Deposits underlying tokens into a chosen class and mints class tokens.
  - Requires `from.require_auth()`
  - Validates class_id is in range [0, num_classes)
  - Validates amount > 0
  - Checks compliance (if configured)
  - Calculates class tokens: `class_tokens = amount * class.exchange_rate`
  - Enforces class cap: `total_supply + class_tokens <= class.cap` (if cap > 0)
  - Transfers underlying from depositor to contract
  - Mints class tokens to depositor
  - Emits `Deposit` event with (from, class_id, amount, class_tokens)
  - Returns the number of class tokens minted

### Reads

- **`balance(owner: Address, class_id: u32) -> i128`** — Returns the balance of class tokens for an account in a specific class.
- **`total_supply(class_id: u32) -> i128`** — Returns the total supply of class tokens for a class.
- **`class_cap(class_id: u32) -> i128`** — Returns the cap on class tokens (0 = uncapped).
- **`allowance(owner: Address, spender: Address, class_id: u32) -> i128`** — Returns the spender's allowance over owner's class tokens.
- **`decimals() -> u32`** — Returns the number of decimals (read from underlying).
- **`admin() -> Address`** — Returns the current admin.
- **`paused() -> bool`** — Returns whether the contract is paused.

### Transfers (SEP-41)

- **`transfer(from: Address, to: Address, class_id: u32, amount: i128)`** — Transfer class tokens.
  - Requires `from.require_auth()`
  - Validates class_id and amount > 0
  - Checks compliance for both from and to
  - Checks balance >= amount
  - Updates balances

- **`approve(owner: Address, spender: Address, class_id: u32, amount: i128, live_until_ledger: u32)`** — Approve allowance.
  - Requires `owner.require_auth()`
  - Validates class_id and amount >= 0
  - Sets allowance with expiration

### Admin Operations

- **`set_class_cap(class_id: u32, cap: i128)`** — Updates the cap for a tranche class.
  - Requires `admin.require_auth()`
  - Validates class_id and cap >= 0
  - Setting cap to 0 removes the cap (uncapped)
  - Emits `ClassCapSet` event

- **`set_paused(paused: bool)`** — Pauses or unpauses the contract.
  - Requires `admin.require_auth()`
  - Disables state-changing operations (deposit, transfer, approve)
  - Reads remain available
  - Emits `Paused` event

- **`transfer_admin(new_admin: Address)`** — Transfers admin role.
  - Requires current `admin.require_auth()`
  - Updates admin
  - Emits `AdminTransferred` event

## Events

- **`Deposit { from, class_id, amount, class_tokens }`** — Emitted when user deposits.
  - Topics: `deposit` (implicit), `from` (Address topic)
  - Data: class_id, amount, class_tokens

- **`Transfer { from, to, class_id, amount }`** — Emitted on class token transfer.
  - Topics: `transfer` (implicit), `from`, `to` (Address topics)
  - Data: class_id, amount

- **`Approve { owner, spender, class_id, amount, live_until_ledger }`** — Emitted on approval.
  - Topics: `approve` (implicit), `owner`, `spender` (Address topics)
  - Data: class_id, amount, live_until_ledger

- **`ClassCapSet { class_id, cap }`** — Emitted when cap is updated.
  - Topics: `set_class_cap` (implicit)
  - Data: class_id, cap

- **`Paused { paused }`** — Emitted when pause state changes.
  - Topics: `paused` (implicit)
  - Data: paused boolean

- **`AdminTransferred { previous, new_admin }`** — Emitted when admin transfers.
  - Topics: `transfer_admin` (implicit), `previous` (Address topic)
  - Data: new_admin

## Errors

| Code | Name | Meaning |
|------|------|---------|
| 1 | `NotInitialized` | Contract configuration or admin missing |
| 2 | `ContractPaused` | Contract is paused; state-changing call rejected |
| 3 | `InvalidAmount` | Amount is zero or negative |
| 4 | `InsufficientBalance` | Account balance below requested transfer amount |
| 5 | `InsufficientAllowance` | Spender allowance below requested amount |
| 6 | `Overflow` | Arithmetic overflow in i128 calculation |
| 7 | `InvalidTrancheClass` | Class ID out of range [0, num_classes) |
| 8 | `ExceedsTrancheClassCap` | Deposit would exceed class cap |
| 9 | `TransferFailed` | Underlying token transfer failed |
| 10 | `NotCompliant` | Address fails compliance check |
| 11 | `InvalidClassCap` | Class cap is negative |
| 12 | `InvalidUnderlying` | Underlying token is invalid or not SEP-41 |
| 13 | `InvalidConfiguration` | Initial config invalid (0 classes, >10 classes, negative exchange rate, negative cap) |

## Data Types

### TrancheClass

```rust
pub struct TrancheClass {
    pub name: String,              // "Senior", "Mezzanine", "Junior", etc.
    pub exchange_rate: i128,       // Underlying per class token (>= 1)
    pub cap: i128,                 // Max class tokens (0 = uncapped)
}
```

### TrancheConfig

```rust
pub struct TrancheConfig {
    pub underlying: Address,           // Underlying RWA asset token
    pub classes: Vec<TrancheClass>,   // 1-10 tranche classes
    pub compliance: Option<Address>,   // Optional compliance contract
    pub min_compliance_level: u32,     // Min KYC level (0-3)
}
```

### AllowanceValue

```rust
pub struct AllowanceValue {
    pub amount: i128,              // Allowance amount
    pub live_until_ledger: u32,    // Expiration ledger
}
```

## Storage

### Instance Storage

- `ADMIN`: Current admin address
- `PAUSED`: Boolean pause flag
- `CONFIG`: TrancheConfig
- `DECIMALS`: Share decimals (from underlying)

### Persistent Storage

For each class, per depositor:
- `Balance(Address, class_id)`: i128 balance of class tokens
- `TotalSupply(class_id)`: i128 total supply of class tokens
- `ClassCap(class_id)`: i128 cap (0 = uncapped)
- `Allowance(owner, spender, class_id)`: AllowanceValue for delegated spending

## Compliance Integration

If a compliance contract is configured, the tranche contract will:
- Call `compliance.get_kyc(address)` before allowing deposits and transfers
- Reject if KYC level < `min_compliance_level`
- Reject if address has no KYC record

## Requirements Met

✅ **Accept class id and amount**: `deposit(from, class_id, amount)` accepts both parameters with validation.

✅ **Enforce class caps**: Deposit checks `total_supply + class_tokens <= class.cap` before minting. Admin can configure caps via `set_class_cap`.

✅ **Emit events**: 
- `Deposit { from, class_id, amount, class_tokens }` on successful deposit
- `ClassCapSet { class_id, cap }` when admin updates cap
- `Transfer`, `Approve`, `Paused`, `AdminTransferred` for other operations

✅ **Rustdoc**: All public functions documented with purpose, parameters, errors, and return values.

✅ **Tests**: Comprehensive test suite in `tests/test_deposit.rs` covering deposit validation, cap enforcement, event emission, and error cases.

## See Also

- [ADR-006: Vault Fractionalization](../../docs/architecture/006-vault.md) — Underlying vault structure
- [PRD 5.6: Yield Tranching](../../docs/prd/PRODUCT_REQUIREMENTS.md#56-yield-tranching-phase-3) — Full product requirements
- [ROADMAP.md Phase 3](../../ROADMAP.md#phase-3--defi-primitives--tranching) — Project roadmap
