# KYC circuit statement

What a Phase 4 compliance proof asserts, and what the verifier has to check
around it.

**Status:** draft, awaiting review by a cryptographer. Do not build a
production circuit on it before that review.

## Statement

> I hold an unrevoked-at-issuance credential, signed by the issuer with public
> key `K`, for jurisdiction `J`, at level at least `N`, that does not expire
> before ledger `T`.

Revocation after issuance is not covered. See [open questions](#open-questions).

## Parties and credential

The **issuer** is an identity provider that has checked the holder's identity.
The **holder** keeps the credential and makes proofs. The **consumer** is the
contract that relies on a proof.

The holder has a random secret `s`. The issuer signs, with EdDSA over Baby
Jubjub and Poseidon:

```text
attributes = Poseidon(DOMAIN_ATTR, salt, nameHash, birthDate, documentHash)
message    = Poseidon(DOMAIN_CRED, s, level, expiry, J, attributes)
```

`salt` is random, so that `attributes` cannot be guessed from known identity
data. `DOMAIN_ATTR` and `DOMAIN_CRED` are distinct fixed constants.

## Public inputs

In this order:

| # | Name | Meaning |
|---|---|---|
| 0 | `nullifier` | `Poseidon(DOMAIN_NULL, s, scope, epoch)` |
| 1 | `minLevel` | `N`, from 1 (basic) to 3 (accredited) |
| 2 | `issuerKeyX` | x coordinate of `K` |
| 3 | `issuerKeyY` | y coordinate of `K` |
| 4 | `jurisdiction` | `J`, ISO 3166-1 numeric code |
| 5 | `epoch` | proof epoch |
| 6 | `validThrough` | `T`, last ledger at which the proof may be used |
| 7 | `scope` | hash of the network id and the consumer's address |
| 8 | `subject` | hash of the address the proof is for |

`scope` and `subject` are SHA-256 digests with the top byte cleared, so that
they are below the field order.

## Private inputs

Identity attributes and the credential:

- `attributes`, the commitment to name, date of birth and document. The circuit
  does not need to open it, so the raw values never enter the prover.
- `level`, the credential's actual level.
- `expiry`, the last ledger at which the credential is valid.
- `s`, the holder secret.
- The issuer's signature `(R8x, R8y, S)`.

## Constraints

1. The signature verifies under `K` over `message`, with `K` and `R8` on the
   curve and `S` below the subgroup order.
2. `level`, `minLevel` and `jurisdiction` are range checked (2, 2 and 10 bits),
   and `minLevel <= level`.
3. `expiry`, `validThrough` and `epoch` are range checked (32 bits), and
   `validThrough <= expiry`.
4. `epoch * EPOCH <= validThrough < (epoch + 1) * EPOCH`, where `EPOCH` is
   120,960 ledgers (about seven days at five seconds a ledger).
5. `nullifier` is computed as in the table.
6. `subject` is bound by a constraint, so that changing it invalidates the
   proof.

Every comparison needs its range check first: without one, field arithmetic
wraps around and the comparison proves nothing.

## What the consumer must check

The proof says nothing about the chain. The consumer must reject a proof
unless all of these hold:

1. Every public input is below the field order.
2. `issuerKey` is on the consumer's list of approved issuers, set by its admin.
   Without this check anyone can sign their own credential. The admin must only
   add keys in the prime-order subgroup.
3. `jurisdiction` is allowed, and `minLevel` is at least what the asset needs.
4. `epoch * EPOCH <= current ledger <= validThrough`.
5. `scope` matches this network and this contract.
6. `subject` matches the address being admitted, and that address authorized
   the call.
7. `nullifier` has not been used. Keep it at least until `validThrough`.

"Not expired" is therefore split in two: the circuit proves the credential
outlives `validThrough`, and the consumer proves that `validThrough` has not
passed.

## Privacy

- On chain, observers see the level asked for, the issuer, the jurisdiction and
  the address. They do not see identity attributes.
- One credential gives one nullifier per consumer per epoch. Nullifiers cannot
  be linked across consumers or epochs without `s`.
- A small issuer or a rare jurisdiction makes the holder easier to identify.
- The issuer knows `s`, so it can link a holder's proofs. This is what allows
  disclosure under legal process (PRD 12.2), and it means there is no privacy
  from the issuer.

## Tradeoffs and recommendation

| Choice | Alternative | Why |
|---|---|---|
| Issuer key is public | Key as a circuit constant, or a Merkle root of issuers | One circuit and one setup serve all issuers. A Merkle root would hide the issuer, at the cost of a larger circuit |
| Jurisdiction is public | Deny list inside the circuit | The consumer can change policy without a new circuit, but observers learn the jurisdiction |
| Attributes only committed | Open attributes in the circuit | Nothing in the statement depends on them. Age or nationality predicates would need them opened |
| `validThrough` chosen by the prover | Exact current ledger | The prover cannot know the ledger in which the proof lands |

Recommendation: adopt this statement for the Phase 4 circuit after
cryptographic review, with [Groth16](../architecture/012-zk-proof-system.md).
A single-issuer circuit that fixes `K` and `J` as constants is a narrower
statement and does not meet this one.

## Open questions

For the reviewer:

1. Is revocation needed before mainnet, for example a non-revocation proof
   against an issuer-published tree, or are short expiries enough?
2. Should the issuer sign a commitment to `s` instead of `s`? That stops the
   issuer linking proofs, and removes the disclosure path in PRD 12.2.
3. Are the Poseidon parameters and domain separation adequate?
4. Is BN254's security margin acceptable for the value at stake?

## Sources

- [Product requirements](../prd/PRODUCT_REQUIREMENTS.md), sections 5.8 and 12.2
- [Grassi et al., "Poseidon"](https://eprint.iacr.org/2019/458)
- [ERC-2494: Baby Jubjub curve](https://eips.ethereum.org/EIPS/eip-2494)
- [circomlib](https://github.com/iden3/circomlib): `EdDSAPoseidonVerifier` and comparators
