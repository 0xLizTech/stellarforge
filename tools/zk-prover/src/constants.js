'use strict';

/** BN254 scalar field modulus. */
const FIELD_MODULUS =
  21888242871839275222246405745257275088548364400416034343698204186575808495617n;

/** Ledgers per proof epoch: seven days, the longest window the verifier accepts. */
const EPOCH_LEDGERS = 7 * 17280;

/** Highest level on the compliance scale (`compliance::MAX_LEVEL`). */
const MAX_LEVEL = 3;

const U32_MAX = 0xffffffff;

/** Public signal order shared by the circuit and the zk-verifier contract. */
const PUBLIC_SIGNALS = ['nullifier', 'level', 'windowStart', 'windowEnd', 'subjectBinding'];

module.exports = { FIELD_MODULUS, EPOCH_LEDGERS, MAX_LEVEL, U32_MAX, PUBLIC_SIGNALS };
