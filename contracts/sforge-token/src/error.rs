use soroban_sdk::contracterror;

/// Failure modes of the `SFORGE` token.
///
/// This crate is a scaffold (issue #332): only the constructor exists so far.
/// Discriminants are part of the contract's public interface once real entry
/// points land, so follow the same rule the rest of the workspace does (see
/// `registry::error::RegistryError`): existing variants keep their values,
/// new ones are appended, none are renumbered.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum SforgeTokenError {
    /// Admin state was absent when an entry point needed it. Unreachable in
    /// normal operation now that the constructor sets it during deployment;
    /// kept as a defined failure rather than an `unwrap` so the cause is
    /// legible if it ever does happen.
    NotInitialized = 1,
}
