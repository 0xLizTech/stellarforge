# ADR-011: `SFORGE` Token Design

**Status:** Proposed
**Date:** 2026-12-19
**Authors:** StellarForge Core Team

---

## Context

PRD §15.2 fixes `SFORGE`'s economics: a 100,000,000 fixed supply, no
inflation, a 40/25/20/15 community/team/treasury/early-supporter
distribution, and a stated utility of "protocol governance voting; staking
for insurance pool; required stake to submit governance proposals." Nothing
in §15.2 says the token itself is non-transferable — a fixed-supply,
buyback-and-burn (§15.3) token with a 4-year team vest (§15.2) is, by
construction, a token that moves.

Issue #331 asks this ADR to specify "non-transferable voting power" with
"earn rules, soulbound behavior and decay." Read against the token
*contract*, those two things are not actually in tension, because they
describe two different balances:

- **The `SFORGE` balance** — tradable, vested, bought back and burned, used
  to meet the proposal-stake requirement §13.3 describes (1,000 `SFORGE`,
  returned on a quorum-passing proposal).
- **Voting power** — what `governance::vote` actually reads. `governance`
  already expects this as an external, read-only `balance(id) -> i128` call
  (`contracts/governance/src/weight_source.rs`'s `WeightSourceInterface`),
  deliberately decoupled from any one token's internal representation so the
  weight source can be swapped without changing `governance` (see that
  file's doc comment, and ADR-004's reasoning for the same pattern between
  `rwa-asset` and `compliance`).

Having `governance` read raw transferable `SFORGE` balance as vote weight
reproduces the exact problem `governance`'s own Phase 1 doc comment already
names for self-declared weight: "a holder [could] vote, transfer the same
tokens onward, and vote again from the recipient." Snapshotting the
transferable balance at proposal creation (the fix that comment defers to
"the phase that introduces `SFORGE`," i.e. now) closes double-voting across
proposals, but does nothing about the underlying token also being traded,
borrowed against, or rented for the sole purpose of voting once and handing
it back — a cost-free attack a *transferable* weight can never fully close.
Making voting power its own non-transferable, time-decaying balance, earned
by giving up transferability on `SFORGE` for a chosen period, is the
standard answer to that (the same shape as `veCRV`/`veToken` designs): voting
power cannot be rented, because it cannot be transferred at all.

## Decision

### Two balances, one token contract

`sforge-token` (the crate issue #332 scaffolds) implements the ordinary
`SFORGE` fungible-token interface *and* a second, non-transferable "voting
power" ledger derived from locked `SFORGE`:

- `lock(owner: Address, amount: i128, duration_ledgers: u32)` — `owner`-
  authorized. Moves `amount` of the caller's transferable `SFORGE` into a
  lock (extending an existing lock's amount and/or duration is the same
  call, never shortening one — see Alternatives). Mints voting power
  proportional to `amount * duration_ledgers`, capped at
  `MAX_LOCK_LEDGERS` (the ve-style "lock longer, earn more power per token"
  curve), credited to `owner`'s voting-power balance.
- `unlock(owner: Address)` — `owner`-authorized. Callable only once
  `duration_ledgers` has fully elapsed; returns the locked `SFORGE` to the
  transferable balance and zeroes the voting-power this lock produced.
  There is no early-exit path: the "soulbound" half of this design is that
  voting power cannot be converted back to a transferable asset before its
  term is up, under any condition, including by the admin.
- `balance(id: Address) -> i128` — implements `WeightSourceInterface`
  directly, returning current voting power (post-decay), not the
  transferable `SFORGE` balance. `governance` is configured with this
  contract as its `weight_source` and needs no changes of its own; it already
  only ever reads this one method.
- `transfer`, `balance_of_transferable` (naming TBD at implementation,
  distinguished from `balance` above so no caller can confuse the two) — the
  ordinary SEP-41-shaped fungible-token interface for the §15.2 tradable
  balance. Locked `SFORGE` is excluded from this balance for the lock's
  duration, so a holder cannot vote and sell the same tokens in the same
  transaction.

### Decay, not a cliff

Voting power from a lock decays linearly from its minted value to zero over
`duration_ledgers`, rather than holding constant until `unlock` and then
dropping to zero. A cliff lets a holder lock for the legal minimum, vote at
full weight on everything up to the last ledger before expiry, then unlock
and immediately re-lock for another full term with no gap in maximum
weight — decay is what actually prices "how much of your capital's
optionality have you given up right now," which is the thing a longer lock
is supposed to cost. This matches `veCRV`'s decay curve for the same reason.

### Earn rules: locking is the only source of voting power

There is no other way to acquire voting power — no staking-for-yield path
that also grants it, no admin-grantable allocation. The only lever is
locking transferable `SFORGE`, for the same reason ADR-007 keeps dilution to
one explicit path: a second, parallel way to acquire the thing that decides
protocol parameters is a second attack surface that has to be reasoned about
independently, for a kind of grant (discretionary) this protocol already
tries to keep off the critical path (see `docs/SECURITY.md`'s own
`SFORGE`-bounty line, which is a treasury grant of the *transferable* token,
not a voting-power grant).

## Alternatives Considered

**Read raw transferable `SFORGE` balance as vote weight (no separate
ledger).** Rejected for the rent/double-vote reason given in Context — a
transferable balance can be borrowed into the exact state a vote wants,
cast, and returned, at a cost close to zero outside of snapshot
mechanics, and snapshotting per-proposal only closes the same-proposal
case, not the pattern itself.

**A single balance that is "locked" (frozen, not moved into a separate
ledger) for voting, with weight equal to the frozen amount — no decay, no
duration-weighting.** Simpler, and closer to a plain timelock. Rejected
because it has no answer to "how much power should a 90-day lock earn
versus a 7-day lock": either both get full weight per token (removing any
incentive to lock longer than the governance cycle actually requires,
undermining the proposal-stake-duration intent in PRD §13.3), or the
contract needs the same amount/duration curve this ADR already proposes,
at which point it is this design with extra steps and a less legible
accounting model (frozen-in-place balances versus a dedicated ledger).

**Let a lock be shortened or exited early for a penalty (burn some
`SFORGE`, release the rest).** Common in some ve-token forks. Rejected for
now: it reopens exactly the "rent voting power, then exit" attack this ADR
exists to close, just at a price instead of for free, and pricing that
penalty correctly (so renting is never profitable net of it) is a
calibration problem this ADR would rather not take on before Phase 3 has
real market data on `SFORGE`'s liquidity and lock demand. Revisit once that
data exists; nothing here blocks adding an early-exit path later as an
explicit, separately-reviewed change.

**Make voting power itself transferable (a separate ve-token holders can
trade).** Rejected outright: trading voting power is the thing "soulbound"
in the issue is asking this ADR to prevent, and a tradable ve-token
reduces to the rejected first alternative with extra steps.

## Consequences

- **Two balances to reason about per holder** instead of one: transferable
  `SFORGE` and voting power. Every integration that reads "does this address
  have influence" must call `balance` (voting power), and every integration
  that reads "does this address hold value" must use the transferable
  balance — conflating them is now a real integration bug, not just a
  naming one.
- **`governance` needs no change.** It already reads vote weight through
  `WeightSourceInterface::balance`, decoupled from any specific token's
  internal shape; pointing `weight_source` at `sforge-token` is the only
  wiring step.
- **Locking is a one-way commitment for its full duration**, with no admin
  override and no early exit. An operator or holder who locks for the
  `MAX_LOCK_LEDGERS` maximum to earn the highest weight-per-token ratio has
  genuinely given up access to that capital for the whole term — this is
  the intended cost of high voting power, not a bug to patch later, but it
  is also the thing most likely to surprise a holder who does not read this
  ADR before locking, and the SDK/UI should make the irreversibility
  explicit at the point of calling `lock`, not just in documentation.
- **Earning voting power costs the transferable-`SFORGE` opportunity cost of
  locking**, but nothing else — no burn, no fee. Locking does not reduce
  total `SFORGE` supply, so §15.2's fixed-supply guarantee is unaffected by
  how many holders choose to lock.
