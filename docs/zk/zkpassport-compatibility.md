# zkPassport Compatibility Research

**Status:** Proposed
**Date:** 2026-12-18 (external facts as read on this date)
**Issue:** #372

## Recommendation

Do not verify zkPassport proofs on-chain yet. Let an approved identity provider
accept a zkPassport proof **off-chain** as one input to its KYC process, then
issue a credential for our own circuit or record KYC with `set_kyc`. A
zkPassport result alone should not be treated as KYC/AML clearance.

## What zkPassport provides

From its [FAQ][faq] and [API reference][api]:

- UltraHonk proofs, written in Noir and proved with Aztec's Barretenberg.
- Most passports, national IDs and residence permits that follow ICAO 9303,
  and some others.
- Selective disclosure and predicates: age, nationality, issuing country,
  document expiry, and other document fields.
- Sanctions screening against US, UK, EU and Swiss lists. The default strict
  mode checks names only.
- A unique identifier derived from the chip data, the service's domain and a
  scope. It can be salted through a verifiable OPRF, which requires a strict
  face match. It can also be omitted.

## Fit with StellarForge

| Requirement | zkPassport | Ours | Fit |
|---|---|---|---|
| Proof system | UltraHonk | Groth16 over BN254 | No |
| Public inputs | Its own layout | Five fixed inputs | No |
| Chains | [Verifier listed][onchain] on Ethereum, Sepolia and Base | Soroban | No |
| Bound to a Stellar address | `bind` circuit commits custom data | `binding_of(subject)` | Needs a mapping |
| Replay control | Scoped identifier, proof age | Nullifier and ledger window | Partly |
| Level 0 to 3 | No such concept | Required | Provider must assign it |

`zk-verifier` cannot check a zkPassport proof. Registering a different key
under another circuit id does not change that: the proof system differs.

## Options

**A. Verify UltraHonk on Soroban.** Nethermind's
[rs-soroban-ultrahonk][ultrahonk] verifies Noir UltraHonk proofs, and
OpenZeppelin audited it at an earlier commit. But:

- Its proofs are **non-zero-knowledge**. The [Stellar skill notes][skill] that
  this gives no witness-hiding guarantee. For passport data that defeats the
  purpose. A pull request adding the ZK flavor was [closed unmerged][pr38]
  while the project moves to a newer Barretenberg.
- Sources disagree on the required protocol: the skill file says 28 or newer,
  the current README says 30 or newer. Check the target network first.
- It does not match zkPassport's proof version out of the box as far as we
  could establish; this needs a spike with a real proof.
- Cost is about 80 million instructions, [per Nethermind][nethermind].

**B. Wrap the zkPassport proof in a Groth16 proof.** This would reuse our
verifier, but needs a recursive verification circuit, its own audit and
ceremony, and much heavier proving for the user. We found no production
implementation to cite, so this is our assessment only.

**C. Provider bridge (recommended).** The provider verifies with the zkPassport
SDK, applies its own AML and eligibility checks, and issues our credential. It
needs no contract change. The cost is that the chain trusts the provider, which
it already does for credentials and `set_kyc`.

| | A | B | C |
|---|---|---|---|
| Contract work | New verifier | New circuit | None |
| User privacy on-chain | Poor until ZK flavor exists | Good | Good |
| Trust in the provider | Not needed for identity | Not needed for identity | Needed |

## Integration rules for option C

- Set the unique identifier type explicitly and reject `NONE`. A proof with no
  identifier still verifies if the type is not requested.
- Fix the scope, and use the `bind` circuit to tie each request to the holder's
  Stellar address and a fresh nonce.
- Verify locally. In the default `auto` mode the SDK falls back to the
  zkPassport verifier API, which adds a third party to the trust and privacy
  boundary.
- Set the proof validity period deliberately; the default is 7 days.
- Do not store disclosed document fields longer than the legal obligation
  requires.

## Limits to accept

- **Audit status.** In [issue 154][issue154] a maintainer wrote that there had
  been no external audit, only internal reviews. Re-check before relying on it.
- **A document is not a person.** The identifier comes from document data, so
  we infer that a renewed or second passport yields a different identifier.
  Deduplicate people in the provider's records, not by identifier alone.
- **Revocation.** None of the pages read describes revocation of a lost or
  stolen document.
- **Not KYC/AML.** A passport proof says nothing about accreditation, source of
  funds or beneficial ownership.
- **Certificate registry.** Proofs commit to a certificate registry root, but
  the pages read do not explain who maintains it or how.

## When to revisit

Reconsider option A when all of these hold: a Soroban UltraHonk verifier with
zero knowledge is merged and audited, its protocol requirement is live on
mainnet, zkPassport has an external audit, and a real zkPassport proof verifies
in a test.

## Sources

- [zkPassport FAQ][faq] and [API reference][api]
- [zkPassport on-chain verification][onchain]
- [zkPassport circuits issue 154][issue154]
- [rs-soroban-ultrahonk][ultrahonk] and its [pull request 38][pr38]
- [Stellar developer skill: ZK proofs][skill]
- [Nethermind, cheaper Noir verification on Stellar][nethermind]

[faq]: https://docs.zkpassport.id/faq
[api]: https://docs.zkpassport.id/api
[onchain]: https://docs.zkpassport.id/getting-started/onchain
[issue154]: https://github.com/zkpassport/circuits/issues/154
[ultrahonk]: https://github.com/NethermindEth/rs-soroban-ultrahonk
[pr38]: https://github.com/NethermindEth/rs-soroban-ultrahonk/pull/38
[skill]: https://github.com/stellar/stellar-dev-skill/blob/main/skills/zk-proofs/SKILL.md
[nethermind]: https://www.nethermind.io/blog/making-noir-verification-cheaper-on-stellar
