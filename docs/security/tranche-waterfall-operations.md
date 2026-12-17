# Tranche waterfall operations

Yield fills senior target yield, then mezzanine target yield, and sends remaining excess to junior. Realized losses move in the opposite direction and accumulate as explicit class impairment. Wind-down freezes new deposits and allocates available cash senior-first; holders within a class share that class allocation pro-rata.

Each class may set a minimum compliance level. A zero level disables screening for that class; nonzero levels are checked before balances change. Pause blocks new exposure while retaining accounting, and wind-down cannot be reversed through the public ABI.

Residual risks include incorrect compliance data, insufficient real-world recoveries, stale valuations, admin key compromise, rounding within holder-level pro-rata distribution, and legal claims that do not match contract seniority. Operational monitoring should reconcile every yield, loss, pause, and wind-down event.
