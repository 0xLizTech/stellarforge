pragma circom 2.1.6;

include "circomlib/circuits/bitify.circom";
include "circomlib/circuits/comparators.circom";
include "circomlib/circuits/eddsaposeidon.circom";
include "circomlib/circuits/poseidon.circom";

// The KYC compliance statement (docs/zk/kyc-circuit.md):
//
//   "I hold a credential signed by this provider, for this jurisdiction, at
//    least at `level`, not expired anywhere in [windowStart, windowEnd]."
//
// The provider key, the jurisdiction and the epoch length are compile-time
// constants, so they are part of the verifying key and not public inputs.
//
// Public signals, in the order the zk-verifier contract reads them:
//   [nullifier, level, windowStart, windowEnd, subjectBinding]
// snarkjs lists outputs first, then public inputs in declaration order. Do not
// reorder these declarations.
template KycCompliance(providerAx, providerAy, jurisdiction, epochLedgers) {
    signal output nullifier;

    signal input level;
    signal input windowStart;
    signal input windowEnd;
    signal input subjectBinding;

    // Private.
    signal input holderSecret;
    signal input credentialLevel;
    signal input credentialExpiry;
    signal input epoch;
    signal input sigR8x;
    signal input sigR8y;
    signal input sigS;

    // The provider signed this secret, level, jurisdiction and expiry.
    component message = Poseidon(4);
    message.inputs[0] <== holderSecret;
    message.inputs[1] <== credentialLevel;
    message.inputs[2] <== jurisdiction;
    message.inputs[3] <== credentialExpiry;

    component signature = EdDSAPoseidonVerifier();
    signature.enabled <== 1;
    signature.Ax <== providerAx;
    signature.Ay <== providerAy;
    signature.R8x <== sigR8x;
    signature.R8y <== sigR8y;
    signature.S <== sigS;
    signature.M <== message.out;

    // Comparators are only sound on range-checked operands.
    component levelBits = Num2Bits(2);
    levelBits.in <== level;
    component credentialLevelBits = Num2Bits(2);
    credentialLevelBits.in <== credentialLevel;
    component expiryBits = Num2Bits(32);
    expiryBits.in <== credentialExpiry;
    component epochBits = Num2Bits(32);
    epochBits.in <== epoch;
    component windowEndBits = Num2Bits(64);
    windowEndBits.in <== windowEnd;

    // level <= credentialLevel
    component levelOk = LessEqThan(2);
    levelOk.in[0] <== level;
    levelOk.in[1] <== credentialLevel;
    levelOk.out === 1;

    // The window starts on an epoch boundary and stays inside that epoch.
    windowStart === epoch * epochLedgers;
    component afterStart = LessEqThan(64);
    afterStart.in[0] <== windowStart;
    afterStart.in[1] <== windowEnd;
    afterStart.out === 1;
    component beforeEpochEnd = LessEqThan(64);
    beforeEpochEnd.in[0] <== windowEnd;
    beforeEpochEnd.in[1] <== windowStart + epochLedgers - 1;
    beforeEpochEnd.out === 1;

    // The credential outlives the whole window.
    component unexpired = LessEqThan(64);
    unexpired.in[0] <== windowEnd;
    unexpired.in[1] <== credentialExpiry;
    unexpired.out === 1;

    // One nullifier per credential per epoch, whatever the subject, level or
    // window end, so one credential cannot verify two addresses in an epoch.
    component nullifierHash = Poseidon(2);
    nullifierHash.inputs[0] <== holderSecret;
    nullifierHash.inputs[1] <== epoch;
    nullifier <== nullifierHash.out;

    // Constrain the otherwise unused public input so the proof is tied to it.
    signal subjectBindingSquared;
    subjectBindingSquared <== subjectBinding * subjectBinding;
}
