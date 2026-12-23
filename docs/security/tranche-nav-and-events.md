# Tranche NAV and event controls

Class NAV uses the oracle's pool-level value and applies any shortfall junior-first, then mezzanine, then senior. The per-token value uses fixed 7-decimal scaling and returns zero for an empty class. This preserves total value while preventing an impaired junior class from diluting senior claims.

State changes emit a `tranche` namespace topic with a stable action (`state` or `admin`) and indexed class or previous administrator. Consumers should snapshot the exact topic and data XDR before a release. Constructor authorization prevents assigning an unwilling administrator; rotation requires both the current and incoming administrator.

The oracle remains a trust boundary. A stale or manipulated pool NAV produces correspondingly incorrect class values, and off-chain asset recoveries must be reported before they affect NAV.
