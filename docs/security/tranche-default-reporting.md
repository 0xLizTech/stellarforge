# Tranche default reporting trust boundary

Only the configured loss reporter may submit a default. Each report is positive, capped at deployment's `max_loss_per_report`, carries a 32-byte evidence hash, and emits reporter, amount, evidence, and ledger. Reporter rotation requires both administrator and incoming reporter authorization.

The cap limits one compromised invocation but not repeated valid-looking reports. Governance monitoring should rate-limit operational submissions, reconcile evidence to servicing records, and pause the tranche when cumulative loss changes unexpectedly. On-chain authorization cannot prove that off-chain evidence is true.
