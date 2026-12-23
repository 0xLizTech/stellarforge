# Liquidity pool adapter integration module

`src/liquidity.rs` is the deposit/withdraw implementation layered onto the adapter scaffold tracked by #317. The scaffold should expose these functions from its contract entry points and publish the returned share/token amounts after successful forwarding. Beneficiaries are screened before authentication or external pool invocation, so a rejected account cannot move funds through the adapter.
