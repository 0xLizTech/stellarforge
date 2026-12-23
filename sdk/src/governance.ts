import { nativeToScVal, scValToNative } from "@stellar/stellar-sdk";

import type { Transaction } from "@stellar/stellar-sdk";

import { ContractClient, hexToScVal, unwrapEnumVariant } from "./base.js";
import type {
  Proposal,
  ProposalCreated,
  ProposalStatus,
  StellarForgeConfig,
  TxResult,
} from "./types.js";

/**
 * Client for the deployed governance contract.
 *
 * # Results here are advisory
 *
 * The Phase 1 contract does not weigh votes against anything. `vote` accepts
 * whatever weight its caller declares and verifies it against no balance.
 * `finalize` does apply quorum and a pass threshold now (#135, both
 * admin-configurable via `setQuorum`/`setPassThresholdBps`), but against that
 * same unverified weight. **Any address can therefore still carry any
 * proposal** by declaring enough weight.
 *
 * Weight is deliberately unverified rather than read from a live token
 * balance, which would be worse: a holder could vote, transfer the same tokens
 * onward and vote again from the recipient. Correct weighting needs balances
 * snapshotted at proposal creation, which arrives with `SFORGE` in Phase 2/3.
 *
 * Do not gate anything privileged on an outcome read through this client.
 */
export class GovernanceClient extends ContractClient {
  /** Creates a governance client for the configured deployment. */
  constructor(config: StellarForgeConfig) {
    super(config, config.contracts.governance, "governance");
  }

  // ── Read-only queries ────────────────────────────────────────────────────

  /**
   * Fetches a proposal by id.
   *
   * @returns The proposal, or `null` when no proposal carries that id.
   */
  async getProposal(proposalId: bigint): Promise<Proposal | null> {
    const result = await this.simulateReadOnly("get_proposal", [
      nativeToScVal(proposalId, { type: "u64" }),
    ]);

    // get_proposal returns Option<Proposal>, and None decodes to null.
    const native = scValToNative(result) as Record<string, unknown> | null;
    if (native === null) {
      return null;
    }

    return {
      id: native["id"] as bigint,
      proposer: native["proposer"] as string,
      title: native["title"] as string,
      descriptionHash: Buffer.from(native["description_hash"] as Uint8Array).toString("hex"),
      votesFor: native["votes_for"] as bigint,
      votesAgainst: native["votes_against"] as bigint,
      deadlineLedger: native["deadline_ledger"] as number,
      // A unit enum variant decodes to a one-element array, not a string.
      status: unwrapEnumVariant(native["status"]) as ProposalStatus,
    };
  }

  /** Whether `voter` has already cast a vote on `proposalId`. */
  async hasVoted(proposalId: bigint, voter: string): Promise<boolean> {
    const result = await this.simulateReadOnly("has_voted", [
      nativeToScVal(proposalId, { type: "u64" }),
      nativeToScVal(voter, { type: "address" }),
    ]);
    return scValToNative(result) as boolean;
  }

  /** How many proposals exist. Ids run from 1 to this value. */
  async proposalCount(): Promise<bigint> {
    const result = await this.simulateReadOnly("proposal_count", []);
    return scValToNative(result) as bigint;
  }

  /**
   * Async generator yielding all governance proposals in id order (`1n` through
   * {@link proposalCount}).
   *
   * Reads {@link proposalCount} once, then fetches each proposal with
   * {@link getProposal}. Missing entries (`null`) are skipped. Stopping
   * iteration early avoids fetching remaining proposals.
   */
  async *proposals(): AsyncGenerator<Proposal, void, unknown> {
    const count = await this.proposalCount();
    for (let id = 1n; id <= count; id++) {
      const proposal = await this.getProposal(id);
      if (proposal !== null) {
        yield proposal;
      }
    }
  }

  /** The contract admin. */
  async admin(): Promise<string> {
    const result = await this.simulateReadOnly("admin", []);
    return scValToNative(result) as string;
  }

  /** Minimum total votes (`votesFor + votesAgainst`) a proposal needs before `finalize` evaluates it (#135). */
  async quorum(): Promise<bigint> {
    const result = await this.simulateReadOnly("quorum", []);
    return scValToNative(result) as bigint;
  }

  /** Fraction of cast votes, in basis points, that must be `votesFor` for a proposal to pass (#135). */
  async passThresholdBps(): Promise<number> {
    const result = await this.simulateReadOnly("pass_threshold_bps", []);
    return scValToNative(result) as number;
  }

  // ── Write path ───────────────────────────────────────────────────────────

  /** Sets the quorum (#135). `admin` sources and signs this transaction. */
  async buildSetQuorumTx(admin: string, quorum: bigint): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_quorum", [nativeToScVal(quorum, { type: "i128" })]);
  }

  /** Sets the minimum declared vote weight required for a proposal to pass. */
  async setQuorum(admin: string, quorum: bigint): Promise<TxResult> {
    return this.submit(await this.buildSetQuorumTx(admin, quorum), admin);
  }

  /** Sets the pass threshold in basis points (#135). `admin` sources and signs this transaction. */
  async buildSetPassThresholdBpsTx(admin: string, passThresholdBps: number): Promise<Transaction> {
    return this.buildWriteTx(admin, "set_pass_threshold_bps", [
      nativeToScVal(passThresholdBps, { type: "u32" }),
    ]);
  }

  /** Sets the required share of declared votes in basis points. */
  async setPassThresholdBps(admin: string, passThresholdBps: number): Promise<TxResult> {
    return this.submit(await this.buildSetPassThresholdBpsTx(admin, passThresholdBps), admin);
  }

  /**
   * Opens a proposal, authorized and paid for by `proposer`.
   *
   * @param descriptionHash - Hex of the off-chain document's hash.
   * @param votingPeriodLedgers - Ledgers from now until voting closes.
   */
  async buildProposeTx(
    proposer: string,
    title: string,
    descriptionHash: string,
    votingPeriodLedgers: number,
  ): Promise<Transaction> {
    return this.buildWriteTx(proposer, "propose", [
      nativeToScVal(proposer, { type: "address" }),
      nativeToScVal(title, { type: "string" }),
      hexToScVal(descriptionHash),
      nativeToScVal(votingPeriodLedgers, { type: "u32" }),
    ]);
  }

  /**
   * Submits a proposal and returns the id the contract assigned.
   *
   * The id comes from the transaction's return value. Reading `proposalCount`
   * afterwards would race with anyone else proposing in the same ledger.
   */
  async propose(
    proposer: string,
    title: string,
    descriptionHash: string,
    votingPeriodLedgers: number,
  ): Promise<ProposalCreated> {
    const tx = await this.buildProposeTx(proposer, title, descriptionHash, votingPeriodLedgers);
    const { hash, ledger, returnValue } = await this.signAndSubmit(tx, proposer);

    if (!returnValue) {
      throw new Error(`Transaction ${hash} succeeded but returned no proposal id`);
    }

    return { hash, ledger, proposalId: scValToNative(returnValue) as bigint };
  }

  /**
   * Casts a vote.
   *
   * `weight` is accepted as declared and checked against nothing beyond being
   * positive. See the class documentation before treating a tally as meaningful.
   */
  async buildVoteTx(
    voter: string,
    proposalId: bigint,
    support: boolean,
    weight: bigint,
  ): Promise<Transaction> {
    return this.buildWriteTx(voter, "vote", [
      nativeToScVal(voter, { type: "address" }),
      nativeToScVal(proposalId, { type: "u64" }),
      nativeToScVal(support),
      nativeToScVal(weight, { type: "i128" }),
    ]);
  }

  /** Casts a support or opposition vote with the caller-declared weight. */
  async vote(
    voter: string,
    proposalId: bigint,
    support: boolean,
    weight: bigint,
  ): Promise<TxResult> {
    return this.submit(await this.buildVoteTx(voter, proposalId, support, weight), voter);
  }

  /**
   * Closes voting and settles a proposal as Passed or Rejected. A tie fails.
   *
   * The contract calls `require_auth` on nobody, so anyone may finalize. The
   * `source` here is simply whoever pays the fee, and must sign because it
   * sources the transaction.
   *
   * Fails with `VotingNotClosed` before the deadline ledger, which surfaces
   * while building rather than on-chain.
   */
  async buildFinalizeTx(source: string, proposalId: bigint): Promise<Transaction> {
    return this.buildWriteTx(source, "finalize", [nativeToScVal(proposalId, { type: "u64" })]);
  }

  /** Finalizes a proposal after its voting deadline has passed. */
  async finalize(source: string, proposalId: bigint): Promise<TxResult> {
    return this.submit(await this.buildFinalizeTx(source, proposalId), source);
  }

  // ── Execution (queue / execute / cancel) ────────────────────────────────

  /**
   * Starts a passed proposal's timelock. Callable by anyone, like `finalize`:
   * queuing carries out what the vote already decided, it does not decide
   * anything new, so `source` is simply whoever pays the fee.
   *
   * Fails on-chain if the proposal has not passed, has no action configured
   * (see `set_proposal_action`), or is already queued.
   */
  async buildQueueProposalTx(source: string, proposalId: bigint): Promise<Transaction> {
    return this.buildWriteTx(source, "queue_proposal", [
      nativeToScVal(proposalId, { type: "u64" }),
    ]);
  }

  /** Queues a passed proposal, starting its execution timelock. */
  async queueProposal(source: string, proposalId: bigint): Promise<TxResult> {
    return this.submit(await this.buildQueueProposalTx(source, proposalId), source);
  }

  /**
   * Runs a queued proposal's configured action, once its timelock has
   * elapsed. Callable by anyone, for the same reason as `queue_proposal`.
   *
   * Fails on-chain before the timelock elapses, if the proposal was never
   * queued, or if its target/function is not on the admin allowlist
   * (`allow_target`/`is_target_allowed`).
   */
  async buildExecuteProposalTx(source: string, proposalId: bigint): Promise<Transaction> {
    return this.buildWriteTx(source, "execute_proposal", [
      nativeToScVal(proposalId, { type: "u64" }),
    ]);
  }

  /** Executes a queued proposal's action after its timelock has elapsed. */
  async executeProposal(source: string, proposalId: bigint): Promise<TxResult> {
    return this.submit(await this.buildExecuteProposalTx(source, proposalId), source);
  }

  /**
   * Cancels a queued proposal within its timelock window. Only the address
   * `guardian()` currently reports may call this, and `guardian` both
   * sources and signs the transaction, since the contract requires its
   * authorization.
   *
   * Fails on-chain if no guardian is configured, the caller is not it, the
   * proposal is not queued, or its timelock window has already closed.
   */
  async buildCancelQueuedTx(guardian: string, proposalId: bigint): Promise<Transaction> {
    return this.buildWriteTx(guardian, "cancel_queued", [
      nativeToScVal(guardian, { type: "address" }),
      nativeToScVal(proposalId, { type: "u64" }),
    ]);
  }

  /** Cancels a queued proposal's execution, as the configured guardian. */
  async cancelQueued(guardian: string, proposalId: bigint): Promise<TxResult> {
    return this.submit(await this.buildCancelQueuedTx(guardian, proposalId), guardian);
  }

  /**
   * The ledger sequence `execute_proposal` will accept `proposalId` at, or
   * `null` if it is not currently queued.
   */
  async queuedAt(proposalId: bigint): Promise<number | null> {
    const result = await this.simulateReadOnly("queued_at", [
      nativeToScVal(proposalId, { type: "u64" }),
    ]);
    return scValToNative(result) as number | null;
  }

  /** The address configured to call `cancelQueued`, or `null` if none is set. */
  async guardian(): Promise<string | null> {
    const result = await this.simulateReadOnly("guardian", []);
    return scValToNative(result) as string | null;
  }

  /** Whether `execute_proposal` is currently allowed to call `function` on `target`. */
  async isTargetAllowed(target: string, functionName: string): Promise<boolean> {
    const result = await this.simulateReadOnly("is_target_allowed", [
      nativeToScVal(target, { type: "address" }),
      nativeToScVal(functionName, { type: "symbol" }),
    ]);
    return scValToNative(result) as boolean;
  }
}
