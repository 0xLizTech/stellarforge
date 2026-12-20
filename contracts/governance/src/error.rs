use soroban_sdk::contracterror;

/// Failure modes of the governance contract.
///
/// Discriminants are part of the contract's public interface: clients match on
/// the numeric code, so existing variants must keep their values and new ones
/// must be appended. Renumbering silently changes what a deployed client
/// believes went wrong.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum GovernanceError {
    /// Reserved. Raised by the former `initialize` entry point, which a
    /// constructor replaced; a deployed contract is configured exactly once,
    /// by the deploy transaction itself, so nothing can raise this now.
    /// Retained rather than removed because discriminants are frozen
    /// (see ADR-003) and 1 must not be reused for anything else.
    AlreadyInitialized = 1,
    /// Admin state was absent when an entry point needed it. Unreachable in
    /// normal operation now that the constructor sets it during deployment;
    /// kept as a defined failure rather than an `unwrap` so the cause is
    /// legible if it ever does happen.
    NotInitialized = 2,
    /// No proposal exists with the given id.
    ProposalNotFound = 3,
    /// This voter has already cast a vote on this proposal.
    AlreadyVoted = 4,
    /// The proposal is no longer accepting votes or finalisation.
    ProposalNotActive = 5,
    /// The voting deadline has passed.
    VotingClosed = 6,
    /// The voting deadline has not yet passed.
    VotingNotClosed = 7,
    /// Vote weight was zero or negative.
    InvalidWeight = 8,
    /// An arithmetic operation overflowed.
    Overflow = 9,
    /// `propose` was given a voting period outside the allowed range.
    InvalidVotingPeriod = 10,
    /// `propose` was given a title longer than `MAX_TITLE_BYTES`.
    TitleTooLong = 11,
    /// `cancel_proposal` was called by neither the proposer nor the admin.
    NotAuthorizedToCancel = 12,
    /// `cancel_proposal` was called after the proposal had already received a
    /// vote.
    ProposalAlreadyHasVotes = 13,
    /// `list_proposals` was given a `limit` above `MAX_PAGE_SIZE`.
    PageTooLarge = 14,
    /// `set_proposal_deposit` was given a negative amount.
    InvalidDepositAmount = 15,
    /// `accept_admin` was called with no transfer pending, or after it was
    /// cancelled or already accepted.
    NoPendingAdminTransfer = 16,
    /// `set_quorum` was given a negative value.
    InvalidQuorum = 17,
    /// `set_pass_threshold_bps` was given a value outside
    /// `MIN_PASS_THRESHOLD_BPS..=MAX_PASS_THRESHOLD_BPS`.
    InvalidPassThresholdBps = 18,
    /// `propose` matches another currently-active proposal's title and
    /// description hash.
    DuplicateActiveProposal = 19,
    /// `set_proposal_action` was called by neither the proposer nor the
    /// admin.
    NotAuthorizedToSetAction = 20,
    /// `queue_proposal` or `execute_proposal` was called on a proposal with
    /// no action configured via `set_proposal_action`.
    NoActionSet = 21,
    /// `queue_proposal` was called on a proposal that is not `Passed` (it
    /// may still be `Active`, or it may already be `Rejected`, `Executed` or
    /// `Cancelled`), or `execute_proposal` ran against a proposal whose
    /// status moved on since it was queued (e.g. a guardian cancellation).
    ProposalNotPassed = 22,
    /// `queue_proposal` was called on a proposal that is already queued.
    AlreadyQueued = 23,
    /// `execute_proposal` or `cancel_queued` was called on a proposal that
    /// has not been queued (or whose queue entry was already consumed by a
    /// prior execution or cancellation).
    NotQueued = 24,
    /// `execute_proposal` was called before `EXECUTION_TIMELOCK_LEDGERS` had
    /// elapsed since `queue_proposal`.
    TimelockNotElapsed = 25,
    /// `execute_proposal` targeted a (contract, function) pair that is not
    /// on the allowlist `allow_target` configures.
    TargetNotAllowed = 26,
    /// `cancel_queued` was called while no guardian is configured.
    NoGuardianConfigured = 27,
    /// `cancel_queued` was called by an address other than the configured
    /// guardian.
    NotGuardian = 28,
    /// `cancel_queued` was called after `EXECUTION_TIMELOCK_LEDGERS` had
    /// already elapsed: the guardian's window to stop this execution has
    /// closed, matching `execute_proposal`'s own unlock condition exactly so
    /// there is no gap in which neither can act.
    TimelockWindowClosed = 29,
}
