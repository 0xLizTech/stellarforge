#![no_std]

//! Governance — on-chain proposal & voting skeleton.
//! Phase 1: create proposals and cast votes; execution hooks in Phase 3.
//!
//! # This does not decide anything yet
//!
//! `vote` accepts the weight its caller declares and verifies it against
//! nothing, and `finalize` applies no quorum. Any address can therefore carry
//! any proposal. Results are advisory until Phase 3 supplies a voting-power
//! source; nothing here should gate a privileged action.
//!
//! # Declared weight is verified against a snapshot, not capped against a
//! live balance (#336)
//!
//! A live balance read at vote time cannot fully verify weight: a holder
//! could vote, transfer the same tokens onward, and vote again from the
//! recipient, since neither read sees the other's point in time. `vote`
//! instead reads the voter's historical weight from the configured weight
//! source — typically `SFORGE`, whose `weight_at` answers "what did this
//! address hold at ledger N" from its checkpoint history — as of the
//! proposal's own `created_at_ledger`, and rejects the vote outright if the
//! caller's declared weight does not match it exactly. `SFORGE` is also
//! soulbound (balances never move between holders), so the transfer leg of
//! that attack has no contract left to execute it through.
//!
//! When no weight source is configured, `vote` accepts the declared weight
//! unverified, matching `rwa-asset`'s own fail-open-when-unconfigured
//! precedent (ADR-004) so this contract stays usable and testable without a
//! deployed token. `finalize` still applies no quorum, and outcomes remain
//! advisory in Phase 1.

mod error;
mod events;
mod weight_source;

pub use error::GovernanceError;
pub use events::{
    AdminTransferCancelled, AdminTransferProposed, AdminTransferred, DepositConfigured,
    ExecutionCancelled, GuardianSet, PassThresholdSet, ProposalActionSet, ProposalCancelled,
    ProposalCreated, ProposalDepositRefunded, ProposalExecuted, ProposalFinalized, ProposalQueued,
    QuorumSet, TargetAllowed, TargetDisallowed, VoteCast, WeightSourceSet,
};
pub use weight_source::{WeightSourceClient, WeightSourceInterface};

use soroban_sdk::{
    contract, contractimpl, contracttype, panic_with_error, symbol_short, token, Address, Bytes,
    BytesN, Env, String, Symbol, Val, Vec,
};
use stellarforge_common::{extend_instance, extend_persistent, storage::DAY_IN_LEDGERS};

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const PENDING_ADMIN_KEY: Symbol = symbol_short!("PADMIN");
const PROP_COUNT: Symbol = symbol_short!("PCOUNT");
/// Address of the contract `vote` queries to cap declared weight, absent when
/// capping is disabled.
const WEIGHT_SOURCE_KEY: Symbol = symbol_short!("WSRC");
const DEPOSIT_TOKEN_KEY: Symbol = symbol_short!("DEP_TOKEN");
const DEPOSIT_AMOUNT_KEY: Symbol = symbol_short!("DEP_AMT");
const QUORUM_KEY: Symbol = symbol_short!("QUORUM");
const PASS_BPS_KEY: Symbol = symbol_short!("PASSBPS");
/// Address allowed to `cancel_queued` a proposal within its timelock window,
/// absent when no guardian is configured (#326).
const GUARDIAN_KEY: Symbol = symbol_short!("GUARDIAN");

/// Ledgers a queued proposal must wait before `execute_proposal` will run it,
/// and the same window `cancel_queued` closes at (#325, #326). See
/// docs/architecture/010-governance-execution-hooks.md.
pub const EXECUTION_TIMELOCK_LEDGERS: u32 = DAY_IN_LEDGERS;

/// Shortest voting period `propose` accepts, about a day.
///
/// A proposer could previously pass 0 and have voting open only in the ledger
/// the proposal was created in, so nobody else could realistically see it,
/// let alone vote, before the proposer finalized it (IR-14).
pub const MIN_VOTING_PERIOD_LEDGERS: u32 = DAY_IN_LEDGERS;

/// Longest voting period `propose` accepts, about 90 days.
pub const MAX_VOTING_PERIOD_LEDGERS: u32 = 90 * DAY_IN_LEDGERS;

/// Longest title `propose` accepts, in bytes. The full text belongs in the
/// document `description_hash` points to.
pub const MAX_TITLE_BYTES: u32 = 256;

/// Largest page `list_proposals` will return.
///
/// Each listed proposal is its own ledger read, and a read-only simulation is
/// held to the same per-invocation read limits as a transaction, so a page
/// has to stay well inside them. Matches `registry::MAX_PAGE_SIZE`.
pub const MAX_PAGE_SIZE: u32 = 100;
/// `pass_threshold_bps` is a fraction of 10,000 (100.00%).
pub const MAX_PASS_THRESHOLD_BPS: u32 = 10_000;
/// A zero threshold would let a proposal pass with no support at all, which
/// is not a vote, so the floor sits just above it.
pub const MIN_PASS_THRESHOLD_BPS: u32 = 1;

/// Largest `args` payload `set_proposal_action` accepts, in bytes (#324).
///
/// `args` is read into persistent storage and re-emitted in full via
/// `get_proposal`, so an unbounded payload would let one proposal's action
/// grow its own storage rent and every reader's response size without limit.
/// 2 KiB comfortably fits an XDR-encoded argument list for a typical
/// contract call (a handful of addresses, amounts and symbols) while staying
/// well inside the network's per-entry size limits.
pub const MAX_ACTION_ARGS_BYTES: u32 = 2048;

/// `finalize`'s behavior before quorum/threshold existed: more for than
/// against, with no minimum turnout. Kept as the default so a contract that
/// never calls `set_quorum`/`set_pass_threshold_bps` behaves exactly as it
/// did before this change.
pub const DEFAULT_QUORUM: i128 = 0;
pub const DEFAULT_PASS_THRESHOLD_BPS: u32 = 5_001;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Proposal(u64),
    Vote(u64, Address),
    /// Hash of (title, description_hash) for the currently active proposal
    /// that produced it, keyed by the hash itself so a second `propose` with
    /// identical content can be rejected by one lookup (#136) rather than a
    /// linear scan of every open proposal.
    ActiveProposalHash(BytesN<32>),
    /// The ledger sequence `queue_proposal` ran at, present only while a
    /// proposal is queued and awaiting `execute_proposal` or a guardian
    /// `cancel_queued` (#325, #326). Removed by whichever of the two runs
    /// first.
    QueuedAt(u64),
    /// Whether (target, function) may be called by `execute_proposal`
    /// (#327). Absent (not merely `false`) means not allowed, same
    /// "unconfigured means off" shape as the rest of this contract's
    /// `Option`-based admin config.
    Allowlist(Address, Symbol),
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum ProposalStatus {
    Active,
    Passed,
    Rejected,
    Executed,
    Cancelled,
}

#[contracttype]
#[derive(Clone, Debug)]
pub struct Proposal {
    pub id: u64,
    pub proposer: Address,
    pub title: String,
    pub description_hash: soroban_sdk::Bytes,
    pub votes_for: i128,
    pub votes_against: i128,
    pub deadline_ledger: u32,
    pub status: ProposalStatus,
    /// The token `propose` collected a deposit in, or `None` if no deposit
    /// was configured when this proposal was created. Carried on the
    /// proposal itself, rather than read from `deposit_token()` at refund
    /// time, so `finalize` refunds in the same token this proposal actually
    /// paid in, even if `set_proposal_deposit` later changes or clears the
    /// configured token (#134).
    pub deposit_token: Option<Address>,
    /// The amount collected in `deposit_token`, alongside it for the same
    /// reason; always `0` when `deposit_token` is `None`. The deposit is an
    /// anti-spam cost of proposing, not a stake on the result, so `finalize`
    /// refunds it regardless of outcome.
    pub deposit_amount: i128,
    /// sha256(title ++ description_hash), stored so `finalize` can clear this
    /// proposal's `DataKey::ActiveProposalHash` entry without recomputing it
    /// from a (title, description_hash) that may no longer be in scope.
    pub content_hash: BytesN<32>,
    /// The contract `execute_proposal` calls once this proposal passes, is
    /// queued and its timelock elapses, or `None` if `set_proposal_action`
    /// was never called — such a proposal can still pass a vote (voting is
    /// independent of execution) but can never be queued (#325–#328; see
    /// docs/architecture/010-governance-execution-hooks.md).
    pub action_target: Option<Address>,
    /// The function `execute_proposal` invokes on `action_target`. `Some`
    /// exactly when `action_target` is `Some` — both are always set together
    /// by `set_proposal_action`.
    pub action_function: Option<Symbol>,
    /// Arguments passed to `action_function`. `Some(empty Vec)` (a call that
    /// takes no arguments) is distinct from `None` (no action configured at
    /// all) the same way the rest of this contract distinguishes
    /// "configured to the empty/zero case" from "unconfigured."
    pub action_args: Option<Vec<Val>>,
}

#[contract]
pub struct GovernanceContract;

#[contractimpl]
impl GovernanceContract {
    /// Configures the contract as part of the deploy transaction.
    ///
    /// A constructor rather than a separate `initialize` entry point: the two
    /// are equivalent once the contract is running, but a separate call leaves
    /// a window in which the contract exists with no admin and anyone may name
    /// themselves. `require_auth` on `admin` still applies, so a deployer
    /// cannot hand the role to a key whose holder has not signed for it.
    pub fn __constructor(env: Env, admin: Address) {
        admin.require_auth();
        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&PROP_COUNT, &0_u64);
        env.storage().instance().set(&QUORUM_KEY, &DEFAULT_QUORUM);
        env.storage()
            .instance()
            .set(&PASS_BPS_KEY, &DEFAULT_PASS_THRESHOLD_BPS);

        extend_instance(&env);
    }

    pub fn propose(
        env: Env,
        proposer: Address,
        title: String,
        description_hash: soroban_sdk::Bytes,
        voting_period_ledgers: u32,
    ) -> u64 {
        proposer.require_auth();
        // Defensive only, and unreachable since the constructor runs at deploy.
        // It guarded a hazard that no longer has a way to occur: `initialize`
        // reset the counter to zero, so a proposal created beforehand had its
        // id handed out a second time — the later proposal overwrote the
        // earlier one, while the vote records keyed to that id survived and
        // locked out everyone who had already voted. Nothing resets the
        // counter now.
        Self::require_initialized(&env);

        // Bounded now rather than in Phase 3, so proposals created under looser
        // rules are not inherited once outcomes can execute.
        if !(MIN_VOTING_PERIOD_LEDGERS..=MAX_VOTING_PERIOD_LEDGERS).contains(&voting_period_ledgers)
        {
            panic_with_error!(&env, GovernanceError::InvalidVotingPeriod);
        }
        if title.len() > MAX_TITLE_BYTES {
            panic_with_error!(&env, GovernanceError::TitleTooLong);
        }

        // Reject a second active proposal with identical content (#136).
        // Hashed rather than compared field-by-field so duplicate detection
        // is one storage lookup regardless of how many proposals are
        // currently active, and so the check covers title+action together:
        // changing either one produces a different hash and a legitimately
        // distinct proposal.
        let content_hash = Self::proposal_content_hash(&env, &title, &description_hash);
        if env
            .storage()
            .persistent()
            .has(&DataKey::ActiveProposalHash(content_hash.clone()))
        {
            panic_with_error!(&env, GovernanceError::DuplicateActiveProposal);
        }

        let count: u64 = env.storage().instance().get(&PROP_COUNT).unwrap_or(0);
        let id = match count.checked_add(1) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::Overflow),
        };

        // A voting period long enough to overflow the ledger sequence would
        // wrap the deadline into the past and close voting immediately.
        let deadline_ledger = match env.ledger().sequence().checked_add(voting_period_ledgers) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::Overflow),
        };

        // IR-14's remaining follow-up (#134): an optional admin-configured
        // deposit, so spam proposals cost the proposer rather than only fees
        // and rent. Collected here in whatever token and amount are
        // configured right now, and that same token/amount pair travels with
        // the proposal so `finalize` refunds correctly even if the admin
        // reconfigures or clears the deposit before this proposal closes.
        let configured_token = Self::deposit_token(env.clone());
        let configured_amount = Self::deposit_amount(env.clone());
        let (deposit_token, deposit_amount) = match &configured_token {
            Some(token_address) if configured_amount > 0 => {
                token::Client::new(&env, token_address).transfer(
                    &proposer,
                    env.current_contract_address(),
                    &configured_amount,
                );
                (configured_token, configured_amount)
            }
            _ => (None, 0),
        };

        let proposal = Proposal {
            id,
            proposer,
            title,
            description_hash,
            votes_for: 0,
            votes_against: 0,
            deadline_ledger,
            status: ProposalStatus::Active,
            deposit_token,
            deposit_amount,
            content_hash: content_hash.clone(),
            action_target: None,
            action_function: None,
            action_args: None,
        };

        env.storage()
            .persistent()
            .set(&DataKey::Proposal(id), &proposal);
        env.storage()
            .persistent()
            .set(&DataKey::ActiveProposalHash(content_hash.clone()), &id);
        env.storage().instance().set(&PROP_COUNT, &id);

        extend_instance(&env);
        extend_persistent(&env, &DataKey::Proposal(id));
        extend_persistent(&env, &DataKey::ActiveProposalHash(content_hash));

        events::ProposalCreated {
            proposal_id: id,
            proposer: proposal.proposer,
            title: proposal.title,
            description_hash: proposal.description_hash,
            deadline_ledger,
            deposit_amount: proposal.deposit_amount,
        }
        .publish(&env);

        id
    }

    pub fn vote(env: Env, voter: Address, proposal_id: u64, support: bool, weight: i128) {
        voter.require_auth();
        if weight <= 0 {
            panic_with_error!(&env, GovernanceError::InvalidWeight);
        }

        let mut proposal = Self::load_proposal(&env, proposal_id);

        if proposal.status != ProposalStatus::Active {
            panic_with_error!(&env, GovernanceError::ProposalNotActive);
        }
        if env.ledger().sequence() > proposal.deadline_ledger {
            panic_with_error!(&env, GovernanceError::VotingClosed);
        }

        let vote_key = DataKey::Vote(proposal_id, voter.clone());
        let already_voted: bool = env.storage().persistent().get(&vote_key).unwrap_or(false);
        if already_voted {
            panic_with_error!(&env, GovernanceError::AlreadyVoted);
        }

        // Verify the declared weight against the voter's weight read from
        // the configured weight source at this proposal's creation ledger
        // (#336), rather than capping it at a live balance: a live read
        // cannot distinguish "held it at proposal creation" from "holds it
        // now," which is exactly what let a holder vote, transfer, and vote
        // again from a second address under the old capping design. Any
        // mismatch is rejected outright instead of silently adjusted, so a
        // caller cannot inflate its vote by declaring more than it actually
        // held at the snapshot. Uncapped when no source is configured
        // (module docs explain why, and ADR-004 is the precedent).
        Self::require_weight_matches_snapshot(&env, &voter, proposal.created_at_ledger, weight);

        let tally = if support {
            &mut proposal.votes_for
        } else {
            &mut proposal.votes_against
        };
        *tally = match tally.checked_add(weight) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::Overflow),
        };

        env.storage()
            .persistent()
            .set(&DataKey::Proposal(proposal_id), &proposal);
        env.storage().persistent().set(&vote_key, &true);

        extend_instance(&env);
        extend_persistent(&env, &DataKey::Proposal(proposal_id));
        extend_persistent(&env, &vote_key);

        events::VoteCast {
            proposal_id,
            voter,
            support,
            weight,
        }
        .publish(&env);
    }

    pub fn finalize(env: Env, proposal_id: u64) {
        let mut proposal = Self::load_proposal(&env, proposal_id);

        if env.ledger().sequence() <= proposal.deadline_ledger {
            panic_with_error!(&env, GovernanceError::VotingNotClosed);
        }
        if proposal.status != ProposalStatus::Active {
            panic_with_error!(&env, GovernanceError::ProposalNotActive);
        }

        let total_votes = match proposal.votes_for.checked_add(proposal.votes_against) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::Overflow),
        };
        let quorum: i128 = env
            .storage()
            .instance()
            .get(&QUORUM_KEY)
            .unwrap_or(DEFAULT_QUORUM);
        let pass_threshold_bps: u32 = env
            .storage()
            .instance()
            .get(&PASS_BPS_KEY)
            .unwrap_or(DEFAULT_PASS_THRESHOLD_BPS);

        // Below quorum fails outright, before the threshold is even
        // evaluated: a proposal nobody looked at should not pass on the
        // strength of a 1-0 vote just because the one vote was "for". Zero
        // votes is rejected unconditionally, independent of quorum: the
        // threshold comparison below is for_bps/total_votes >= threshold,
        // which is vacuously satisfied at 0/0 and would otherwise let an
        // unvoted proposal pass whenever quorum is left at its default of 0.
        proposal.status = if total_votes == 0 || total_votes < quorum {
            ProposalStatus::Rejected
        } else {
            // votes_for / total_votes >= pass_threshold_bps / 10_000, without
            // the division: cross-multiply to stay in integer arithmetic.
            // total_votes is bounded by i128 (each weight is checked_add'd in
            // `vote`), and pass_threshold_bps <= 10_000, so the product does
            // not approach i128::MAX for any input `vote` itself accepts.
            let for_bps = proposal
                .votes_for
                .saturating_mul(MAX_PASS_THRESHOLD_BPS as i128);
            let required = total_votes.saturating_mul(pass_threshold_bps as i128);
            if for_bps >= required {
                ProposalStatus::Passed
            } else {
                ProposalStatus::Rejected
            }
        };

        env.storage()
            .persistent()
            .set(&DataKey::Proposal(proposal_id), &proposal);
        // The slot that blocked a duplicate while this proposal was active is
        // released the moment it stops being active, so a genuinely new
        // proposal with the same content can be made afterward (#136 only
        // bars a *concurrent* duplicate, not a resubmission once the first
        // has been decided).
        env.storage()
            .persistent()
            .remove(&DataKey::ActiveProposalHash(proposal.content_hash.clone()));

        extend_persistent(&env, &DataKey::Proposal(proposal_id));

        // Refunded regardless of status (#134): the deposit is a cost of
        // spamming the proposal list, not a stake on the outcome, so it is
        // returned whether the proposal passed or was rejected, in the same
        // token it was paid in. `finalize` runs at most once per proposal
        // (the `ProposalNotActive` check above), so this cannot
        // double-refund.
        if let Some(token_address) = &proposal.deposit_token {
            token::Client::new(&env, token_address).transfer(
                &env.current_contract_address(),
                &proposal.proposer,
                &proposal.deposit_amount,
            );

            events::ProposalDepositRefunded {
                proposal_id,
                proposer: proposal.proposer.clone(),
                amount: proposal.deposit_amount,
            }
            .publish(&env);
        }

        events::ProposalFinalized {
            proposal_id,
            status: proposal.status,
            votes_for: proposal.votes_for,
            votes_against: proposal.votes_against,
        }
        .publish(&env);
    }

    /// Withdraws a mistaken proposal before anyone has voted on it.
    ///
    /// Restricted to before the first vote rather than before the deadline: a
    /// voter commits weight to an outcome the moment they vote, and letting a
    /// later cancellation erase that vote (with no way for the voter to react)
    /// would make every "yes" or "no" provisional for as long as the proposer
    /// or admin cared to withdraw it. A proposal with zero votes has no such
    /// voter to protect.
    ///
    /// Either the proposer or the admin may call this: the proposer owns a
    /// genuine mistake, and the admin covers a proposer who is unreachable or
    /// no longer holds the key that created it.
    pub fn cancel_proposal(env: Env, caller: Address, proposal_id: u64) {
        caller.require_auth();

        let mut proposal = Self::load_proposal(&env, proposal_id);

        if caller != proposal.proposer && caller != Self::admin(env.clone()) {
            panic_with_error!(&env, GovernanceError::NotAuthorizedToCancel);
        }
        if proposal.status != ProposalStatus::Active {
            panic_with_error!(&env, GovernanceError::ProposalNotActive);
        }
        if proposal.votes_for > 0 || proposal.votes_against > 0 {
            panic_with_error!(&env, GovernanceError::ProposalAlreadyHasVotes);
        }

        proposal.status = ProposalStatus::Cancelled;

        env.storage()
            .persistent()
            .set(&DataKey::Proposal(proposal_id), &proposal);

        extend_persistent(&env, &DataKey::Proposal(proposal_id));

        events::ProposalCancelled {
            proposal_id,
            cancelled_by: caller,
        }
        .publish(&env);
    }

    // ── Governance Execution Hooks (Phase 3, #325–#328) ─────────────────────
    //
    // docs/architecture/010-governance-execution-hooks.md designs the full
    // flow: configure an action, pass the vote, queue it, wait out a fixed
    // timelock a guardian may cancel within, then execute a cross-contract
    // call restricted to an admin allowlist.

    /// Configures (or replaces) the cross-contract call `execute_proposal`
    /// will make if this proposal passes, is queued, and its timelock
    /// elapses. Either the proposer or the admin may call this, and only
    /// while the proposal is still `Active` — matching `cancel_proposal`'s
    /// own authorization shape, since both let the same two parties shape a
    /// proposal before voting decides it.
    pub fn set_proposal_action(
        env: Env,
        caller: Address,
        proposal_id: u64,
        target: Address,
        function: Symbol,
        args: Vec<Val>,
    ) {
        caller.require_auth();

        let mut proposal = Self::load_proposal(&env, proposal_id);
        if caller != proposal.proposer && caller != Self::admin(env.clone()) {
            panic_with_error!(&env, GovernanceError::NotAuthorizedToSetAction);
        }
        if proposal.status != ProposalStatus::Active {
            panic_with_error!(&env, GovernanceError::ProposalNotActive);
        }

        proposal.action_target = Some(target.clone());
        proposal.action_function = Some(function.clone());
        proposal.action_args = Some(args);

        env.storage()
            .persistent()
            .set(&DataKey::Proposal(proposal_id), &proposal);
        extend_persistent(&env, &DataKey::Proposal(proposal_id));

        events::ProposalActionSet {
            proposal_id,
            target,
            function,
        }
        .publish(&env);
    }

    /// Admin-configures whether `execute_proposal` may call `function` on
    /// `target` at all. A proposal passing a vote is not by itself
    /// authorization to call arbitrary contracts and functions (#327) — the
    /// allowlist is the second, independent gate `execute_proposal` checks
    /// alongside the vote outcome and the timelock.
    pub fn allow_target(env: Env, target: Address, function: Symbol) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .set(&DataKey::Allowlist(target.clone(), function.clone()), &true);
        extend_instance(&env);

        events::TargetAllowed { target, function }.publish(&env);
    }

    /// Reverses `allow_target`.
    pub fn disallow_target(env: Env, target: Address, function: Symbol) {
        Self::require_admin(&env);
        env.storage()
            .instance()
            .remove(&DataKey::Allowlist(target.clone(), function.clone()));
        extend_instance(&env);

        events::TargetDisallowed { target, function }.publish(&env);
    }

    pub fn is_target_allowed(env: Env, target: Address, function: Symbol) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Allowlist(target, function))
            .unwrap_or(false)
    }

    /// Starts this passed proposal's timelock. Callable by anyone (like
    /// `finalize`): queuing carries out what the vote already decided, it
    /// does not decide anything new, so there is no one party whose
    /// authorization it needs.
    pub fn queue_proposal(env: Env, proposal_id: u64) {
        let proposal = Self::load_proposal(&env, proposal_id);
        if proposal.status != ProposalStatus::Passed {
            panic_with_error!(&env, GovernanceError::ProposalNotPassed);
        }
        if proposal.action_target.is_none() {
            panic_with_error!(&env, GovernanceError::NoActionSet);
        }

        let key = DataKey::QueuedAt(proposal_id);
        if env.storage().persistent().has(&key) {
            panic_with_error!(&env, GovernanceError::AlreadyQueued);
        }

        let queued_at_ledger = env.ledger().sequence();
        env.storage().persistent().set(&key, &queued_at_ledger);
        extend_persistent(&env, &key);

        events::ProposalQueued {
            proposal_id,
            queued_at_ledger,
        }
        .publish(&env);
    }

    /// Runs a queued proposal's configured action, once
    /// `EXECUTION_TIMELOCK_LEDGERS` has elapsed since it was queued.
    ///
    /// Marks the proposal `Executed` and clears its queue entry *before* the
    /// cross-contract call (CEI — the same ordering ADR-004's cross-contract
    /// call uses), so a reentrant call back into this contract never finds
    /// the proposal still queued or still executable. A reverting call
    /// reverts this entire invocation, including that write: Soroban
    /// transactions are atomic, so there is no separate "execution failed"
    /// status to track — `execute_proposal` remains callable (and will keep
    /// failing the same way) until the target stops reverting.
    pub fn execute_proposal(env: Env, proposal_id: u64) {
        let key = DataKey::QueuedAt(proposal_id);
        let queued_at_ledger: u32 = match env.storage().persistent().get(&key) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::NotQueued),
        };
        let unlock_ledger = queued_at_ledger.saturating_add(EXECUTION_TIMELOCK_LEDGERS);
        if env.ledger().sequence() < unlock_ledger {
            panic_with_error!(&env, GovernanceError::TimelockNotElapsed);
        }

        let mut proposal = Self::load_proposal(&env, proposal_id);
        // Reached if the proposal was `Executed` by an earlier call (the
        // `NotQueued` check above should already have caught that, since
        // execution removes the queue entry — kept as a second, independent
        // check since it is cheap and this is a privileged-action gate) or
        // `Cancelled` by the guardian since being queued.
        if proposal.status != ProposalStatus::Passed {
            panic_with_error!(&env, GovernanceError::ProposalNotPassed);
        }

        let target = match proposal.action_target.clone() {
            Some(t) => t,
            None => panic_with_error!(&env, GovernanceError::NoActionSet),
        };
        let function = match proposal.action_function.clone() {
            Some(f) => f,
            None => panic_with_error!(&env, GovernanceError::NoActionSet),
        };
        let args = proposal
            .action_args
            .clone()
            .unwrap_or_else(|| Vec::new(&env));

        if !Self::is_target_allowed(env.clone(), target.clone(), function.clone()) {
            panic_with_error!(&env, GovernanceError::TargetNotAllowed);
        }

        proposal.status = ProposalStatus::Executed;
        env.storage()
            .persistent()
            .set(&DataKey::Proposal(proposal_id), &proposal);
        env.storage().persistent().remove(&key);
        extend_persistent(&env, &DataKey::Proposal(proposal_id));

        // Authorized as this contract acting as itself: `target` sees this
        // contract's own address as the caller, the same way
        // `env.current_contract_address()` already authorizes `propose`'s
        // token transfer and `finalize`'s refund above. This is exactly the
        // authority a target like `rwa-asset` checks when this contract is
        // configured as *its* admin via `propose_admin`/`accept_admin`
        // (#328).
        let _: Val = env.invoke_contract(&target, &function, args);

        events::ProposalExecuted {
            proposal_id,
            target,
            function,
        }
        .publish(&env);
    }

    /// Admin-configures the address that may `cancel_queued` within a
    /// proposal's timelock window, or pass `None` to remove the role
    /// entirely (#326).
    pub fn set_guardian(env: Env, guardian: Option<Address>) {
        Self::require_admin(&env);
        match &guardian {
            Some(addr) => env.storage().instance().set(&GUARDIAN_KEY, addr),
            None => env.storage().instance().remove(&GUARDIAN_KEY),
        }
        extend_instance(&env);

        events::GuardianSet { guardian }.publish(&env);
    }

    pub fn guardian(env: Env) -> Option<Address> {
        env.storage().instance().get(&GUARDIAN_KEY)
    }

    /// Stops a queued proposal's execution. Only the configured guardian may
    /// call this, and only inside the same timelock window
    /// `execute_proposal` is itself still blocked by — the guardian is an
    /// emergency stop on a specific pending action, not a second admin: it
    /// cannot cancel a proposal that has not been queued, cannot cancel one
    /// whose timelock has already elapsed (at that point `execute_proposal`
    /// is just as entitled to run it), and can never reverse an action that
    /// already executed.
    pub fn cancel_queued(env: Env, guardian: Address, proposal_id: u64) {
        guardian.require_auth();

        let configured = match Self::guardian(env.clone()) {
            Some(g) => g,
            None => panic_with_error!(&env, GovernanceError::NoGuardianConfigured),
        };
        if guardian != configured {
            panic_with_error!(&env, GovernanceError::NotGuardian);
        }

        let key = DataKey::QueuedAt(proposal_id);
        let queued_at_ledger: u32 = match env.storage().persistent().get(&key) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::NotQueued),
        };
        let unlock_ledger = queued_at_ledger.saturating_add(EXECUTION_TIMELOCK_LEDGERS);
        if env.ledger().sequence() >= unlock_ledger {
            panic_with_error!(&env, GovernanceError::TimelockWindowClosed);
        }

        let mut proposal = Self::load_proposal(&env, proposal_id);
        proposal.status = ProposalStatus::Cancelled;
        env.storage()
            .persistent()
            .set(&DataKey::Proposal(proposal_id), &proposal);
        env.storage().persistent().remove(&key);
        extend_persistent(&env, &DataKey::Proposal(proposal_id));

        events::ExecutionCancelled {
            proposal_id,
            guardian,
        }
        .publish(&env);
    }

    /// The ledger sequence `execute_proposal` will accept this proposal at,
    /// or `None` if it is not currently queued.
    pub fn queued_at(env: Env, proposal_id: u64) -> Option<u32> {
        env.storage()
            .persistent()
            .get(&DataKey::QueuedAt(proposal_id))
    }

    /// A pure query. Proposals must stay readable long after their deadline,
    /// which the network-maximum extension on the write paths provides without
    /// charging every reader for it.
    pub fn get_proposal(env: Env, proposal_id: u64) -> Option<Proposal> {
        env.storage()
            .persistent()
            .get(&DataKey::Proposal(proposal_id))
    }

    /// Proposals in creation order, `limit` of them starting at index `start`.
    ///
    /// `start` is a zero-based index into the directory, not a proposal id:
    /// index 0 is proposal id 1, since ids are assigned starting at 1 and
    /// never reused. A page shorter than `limit` means the end of the
    /// directory was reached; a `start` at or past [`GovernanceContract::proposal_count`]
    /// returns an empty page. `limit` above [`MAX_PAGE_SIZE`] is rejected
    /// rather than quietly truncated, so a caller cannot mistake a clipped
    /// page for the whole directory.
    pub fn list_proposals(env: Env, start: u32, limit: u32) -> Vec<Proposal> {
        if limit > MAX_PAGE_SIZE {
            panic_with_error!(&env, GovernanceError::PageTooLarge);
        }

        let count: u64 = env.storage().instance().get(&PROP_COUNT).unwrap_or(0);
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let end = start.saturating_add(limit).min(count);

        let mut page = Vec::new(&env);
        for index in start..end {
            // Every index below the count was written by `propose` and
            // nothing removes one (cancellation changes status, not
            // existence), so this is always present. Proposal ids start at
            // 1, one past the zero-based `index`.
            let id = u64::from(index) + 1;
            if let Some(proposal) = env.storage().persistent().get(&DataKey::Proposal(id)) {
                page.push_back(proposal);
            }
        }
        page
    }

    pub fn has_voted(env: Env, proposal_id: u64, voter: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Vote(proposal_id, voter))
            .unwrap_or(false)
    }

    pub fn proposal_count(env: Env) -> u64 {
        env.storage().instance().get(&PROP_COUNT).unwrap_or(0)
    }

    /// Proposes `new_admin` as the next admin. Only the current admin may
    /// call this; `new_admin` has not authorized anything yet.
    ///
    /// Two-step handover (#125), replacing the single-transaction dual-auth
    /// `transfer_admin` ADR-002 originally specified. ADR-002 rejected this
    /// shape for Phase 1 only because the SDK could not build a transaction
    /// carrying two distinct signers (#31); #31 is closed, and ADR-006
    /// revisits the tradeoff now that it no longer applies. The underlying
    /// guarantee is unchanged: a handover to a key nobody controls still
    /// cannot complete, because `accept_admin` still requires that key's own
    /// signature. The admin has no powers in Phase 1, but Phase 3 execution
    /// hooks will hang off it, and a role that cannot be rotated would reach
    /// them already unrecoverable if its key were lost or exposed (IR-04).
    ///
    /// Calling this again before `accept_admin` replaces the pending
    /// proposal rather than requiring `cancel_admin_transfer` first.
    pub fn propose_admin(env: Env, new_admin: Address) {
        let current = Self::admin(env.clone());
        current.require_auth();
        env.storage().instance().set(&PENDING_ADMIN_KEY, &new_admin);
        extend_instance(&env);

        events::AdminTransferProposed {
            current,
            proposed_admin: new_admin,
        }
        .publish(&env);
    }

    /// Completes a handover `propose_admin` started. Only the proposed admin
    /// may call this, and only its own signature is required: the current
    /// admin already authorized the proposal, which is where the "both
    /// sides consented" guarantee comes from now.
    pub fn accept_admin(env: Env) {
        let pending: Address = match env.storage().instance().get(&PENDING_ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, GovernanceError::NoPendingAdminTransfer),
        };
        pending.require_auth();

        let previous = Self::admin(env.clone());
        env.storage().instance().set(&ADMIN_KEY, &pending);
        env.storage().instance().remove(&PENDING_ADMIN_KEY);
        extend_instance(&env);

        events::AdminTransferred {
            previous,
            new_admin: pending,
        }
        .publish(&env);
    }

    /// Withdraws a pending proposal before it is accepted. Only the current
    /// admin may call this, which is what makes a mistaken or no-longer-wanted
    /// proposal reversible without waiting for the proposed admin to act (or
    /// refuse to).
    pub fn cancel_admin_transfer(env: Env) {
        let current = Self::admin(env.clone());
        current.require_auth();
        let pending: Address = match env.storage().instance().get(&PENDING_ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, GovernanceError::NoPendingAdminTransfer),
        };
        env.storage().instance().remove(&PENDING_ADMIN_KEY);
        extend_instance(&env);

        events::AdminTransferCancelled {
            cancelled_proposed_admin: pending,
        }
        .publish(&env);
    }

    /// The address `accept_admin` would install if called now, or `None` if
    /// no transfer is pending.
    pub fn pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&PENDING_ADMIN_KEY)
    }

    pub fn admin(env: Env) -> Address {
        match env.storage().instance().get(&ADMIN_KEY) {
            Some(a) => a,
            None => panic_with_error!(&env, GovernanceError::NotInitialized),
        }
    }

    /// Point `vote` at a contract to query for a weight cap, or pass `None`
    /// to vote uncapped again.
    ///
    /// Mirrors `rwa-asset::set_compliance` (ADR-004): a structural binding to
    /// whatever address is given, not a dependency on a specific crate, so
    /// the weight source can be swapped (a different token, a mock in tests)
    /// without rebuilding this contract.
    pub fn set_weight_source(env: Env, weight_source: Option<Address>) {
        Self::require_admin(&env);
        match &weight_source {
            Some(addr) => env.storage().instance().set(&WEIGHT_SOURCE_KEY, addr),
            None => env.storage().instance().remove(&WEIGHT_SOURCE_KEY),
        }
        extend_instance(&env);

        events::WeightSourceSet { weight_source }.publish(&env);
    }

    pub fn weight_source(env: Env) -> Option<Address> {
        env.storage().instance().get(&WEIGHT_SOURCE_KEY)
    }

    // ── Proposal Deposit Configuration (#134) ───────────────────────────────

    /// Configures the proposal deposit, or pass `token = None` to disable it.
    ///
    /// `amount` is ignored (and stored as `0`) whenever `token` is `None`, so
    /// a disabled deposit cannot be re-enabled by accident through a stale
    /// `amount` left over from an earlier configuration. Mirrors
    /// `rwa-asset::set_compliance`'s `Option<Address>` shape (ADR-004):
    /// unconfigured means the feature is off, not that it defaults to some
    /// token address.
    pub fn set_proposal_deposit(env: Env, token: Option<Address>, amount: i128) {
        Self::require_admin(&env);
        if amount < 0 {
            panic_with_error!(&env, GovernanceError::InvalidDepositAmount);
        }

        let stored_amount = if token.is_some() { amount } else { 0 };
        match &token {
            Some(addr) => env.storage().instance().set(&DEPOSIT_TOKEN_KEY, addr),
            None => env.storage().instance().remove(&DEPOSIT_TOKEN_KEY),
        }
        env.storage()
            .instance()
            .set(&DEPOSIT_AMOUNT_KEY, &stored_amount);
        extend_instance(&env);

        events::DepositConfigured {
            token,
            amount: stored_amount,
        }
        .publish(&env);
    }

    // ── Quorum and Pass Threshold (#135) ────────────────────────────────────

    /// Sets the minimum total votes (`votes_for + votes_against`) a proposal
    /// needs before `finalize` will even evaluate its threshold (#135). Zero
    /// disables the check, matching `finalize`'s pre-#135 behavior.
    pub fn set_quorum(env: Env, quorum: i128) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        if quorum < 0 {
            panic_with_error!(&env, GovernanceError::InvalidQuorum);
        }
        env.storage().instance().set(&QUORUM_KEY, &quorum);
        extend_instance(&env);

        events::QuorumSet { admin, quorum }.publish(&env);
    }

    pub fn quorum(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&QUORUM_KEY)
            .unwrap_or(DEFAULT_QUORUM)
    }

    /// Sets the fraction of cast votes (in basis points of
    /// `votes_for + votes_against`) that must be `votes_for` for a proposal
    /// to pass (#135). Replaces the old unconditional "strictly more for
    /// than against" rule once quorum is also met.
    pub fn set_pass_threshold_bps(env: Env, pass_threshold_bps: u32) {
        let admin = Self::admin(env.clone());
        admin.require_auth();
        if !(MIN_PASS_THRESHOLD_BPS..=MAX_PASS_THRESHOLD_BPS).contains(&pass_threshold_bps) {
            panic_with_error!(&env, GovernanceError::InvalidPassThresholdBps);
        }
        env.storage()
            .instance()
            .set(&PASS_BPS_KEY, &pass_threshold_bps);
        extend_instance(&env);

        events::PassThresholdSet {
            admin,
            pass_threshold_bps,
        }
        .publish(&env);
    }

    pub fn deposit_token(env: Env) -> Option<Address> {
        env.storage().instance().get(&DEPOSIT_TOKEN_KEY)
    }

    /// The amount `propose` currently collects, in `deposit_token()`'s token.
    /// Always `0` when no deposit token is configured.
    pub fn deposit_amount(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DEPOSIT_AMOUNT_KEY)
            .unwrap_or(0)
    }

    fn require_admin(env: &Env) {
        Self::admin(env.clone()).require_auth();
    }

    /// The share of cast votes, in basis points, `finalize` requires to be
    /// `votes_for` (#135).
    pub fn pass_threshold_bps(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&PASS_BPS_KEY)
            .unwrap_or(DEFAULT_PASS_THRESHOLD_BPS)
    }

    fn require_initialized(env: &Env) {
        if !env.storage().instance().has(&ADMIN_KEY) {
            panic_with_error!(env, GovernanceError::NotInitialized);
        }
    }

    /// sha256 of `title`'s bytes followed by `description_hash`, the key
    /// #136's duplicate check stores and looks up. `title` participates
    /// (not just `description_hash`) so renaming a proposal while keeping the
    /// same description document counts as a distinct proposal, matching
    /// what a human reviewing the directory would call "different."
    fn proposal_content_hash(env: &Env, title: &String, description_hash: &Bytes) -> BytesN<32> {
        let mut buf = title.to_bytes();
        buf.append(description_hash);
        env.crypto().sha256(&buf).to_bytes()
    }

    fn load_proposal(env: &Env, proposal_id: u64) -> Proposal {
        match env
            .storage()
            .persistent()
            .get(&DataKey::Proposal(proposal_id))
        {
            Some(p) => p,
            None => panic_with_error!(env, GovernanceError::ProposalNotFound),
        }
    }

    /// Panics with `WeightMismatch` unless `weight` equals `voter`'s weight
    /// in the configured weight source as of `created_at_ledger`. A no-op
    /// when no source is configured, matching `rwa-asset::require_compliant`'s
    /// fail-open behaviour for the same reason: this contract must stay
    /// usable before an operator has wired up a weight source.
    fn require_weight_matches_snapshot(
        env: &Env,
        voter: &Address,
        created_at_ledger: u32,
        weight: i128,
    ) {
        let Some(source) = Self::weight_source(env.clone()) else {
            return;
        };
        let client = WeightSourceClient::new(env, &source);
        let snapshot_weight = client.weight_at(voter, &created_at_ledger);
        if snapshot_weight != weight {
            panic_with_error!(env, GovernanceError::WeightMismatch);
        }
    }

    // ── Delegation (#337) ───────────────────────────────────────────────────

    /// Delegates `delegator`'s current weight-source balance to `delegate`,
    /// so it counts once, toward `delegate`'s vote, instead of toward a
    /// direct vote `delegator` no longer casts (`vote` rejects one while a
    /// delegation is active).
    ///
    /// A delegator must `undelegate` before delegating to someone else;
    /// requiring that instead of silently moving the delegation keeps the
    /// weight taken off the old delegate and added to the new one as two
    /// explicit, independently observable events rather than one that hides
    /// the handover.
    ///
    /// Delegating to a delegate who has themself delegated away is allowed
    /// (nothing here forbids it), but that incoming weight sits uncounted
    /// until the chain's end delegates to nobody or votes directly: `vote`
    /// only ever reads one hop of `delegated_weight`, it does not walk a
    /// chain. Out of scope for #337's minimal "delegate and undelegate."
    pub fn delegate(env: Env, delegator: Address, delegate: Address) {
        delegator.require_auth();
        if delegator == delegate {
            panic_with_error!(&env, GovernanceError::CannotDelegateToSelf);
        }
        if Self::delegate_of(env.clone(), delegator.clone()).is_some() {
            panic_with_error!(&env, GovernanceError::AlreadyDelegated);
        }

        let weight = match Self::weight_source(env.clone()) {
            Some(source) => WeightSourceClient::new(&env, &source)
                .balance(&delegator)
                .max(0),
            None => 0,
        };

        env.storage()
            .persistent()
            .set(&DataKey::DelegateOf(delegator.clone()), &delegate);
        env.storage().persistent().set(
            &DataKey::DelegatedAmount(delegator.clone()),
            &weight,
        );
        let total = Self::delegated_weight(env.clone(), delegate.clone());
        let new_total = match total.checked_add(weight) {
            Some(v) => v,
            None => panic_with_error!(&env, GovernanceError::Overflow),
        };
        env.storage()
            .persistent()
            .set(&DataKey::DelegatedWeight(delegate.clone()), &new_total);

        extend_persistent(&env, &DataKey::DelegateOf(delegator.clone()));
        extend_persistent(&env, &DataKey::DelegatedAmount(delegator.clone()));
        extend_persistent(&env, &DataKey::DelegatedWeight(delegate.clone()));

        events::Delegated {
            delegator,
            delegate,
            weight,
        }
        .publish(&env);
    }

    /// Clears `delegator`'s active delegation, removing exactly the weight
    /// `delegate` recorded when it was made.
    pub fn undelegate(env: Env, delegator: Address) {
        delegator.require_auth();
        let Some(delegate) = Self::delegate_of(env.clone(), delegator.clone()) else {
            panic_with_error!(&env, GovernanceError::NoActiveDelegation);
        };
        let amount: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::DelegatedAmount(delegator.clone()))
            .unwrap_or(0);

        let total = Self::delegated_weight(env.clone(), delegate.clone());
        env.storage().persistent().set(
            &DataKey::DelegatedWeight(delegate.clone()),
            &total.saturating_sub(amount).max(0),
        );
        env.storage()
            .persistent()
            .remove(&DataKey::DelegateOf(delegator.clone()));
        env.storage()
            .persistent()
            .remove(&DataKey::DelegatedAmount(delegator.clone()));

        extend_persistent(&env, &DataKey::DelegatedWeight(delegate.clone()));

        events::Undelegated {
            delegator,
            delegate,
            weight: amount,
        }
        .publish(&env);
    }

    /// The address `delegator` currently delegates to, or `None`.
    pub fn delegate_of(env: Env, delegator: Address) -> Option<Address> {
        env.storage().persistent().get(&DataKey::DelegateOf(delegator))
    }

    /// Total weight currently delegated to `delegate` by others. Zero if
    /// nobody currently delegates to it.
    pub fn delegated_weight(env: Env, delegate: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::DelegatedWeight(delegate))
            .unwrap_or(0)
    }
}
