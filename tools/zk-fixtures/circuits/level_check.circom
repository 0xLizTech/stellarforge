pragma circom 2.1.6;

// Toy version of the statement in docs/zk/kyc-statement.md, used only to get a
// known proof with several public signals. It does not check any issuer
// signature, so it must never guard anything.
//
// Public signals: [nullifier, minLevel, currentLedger, issuerKey, subject]

template Bits(n) {
    signal input in;
    signal output out[n];
    var sum = 0;
    for (var i = 0; i < n; i++) {
        out[i] <-- (in >> i) & 1;
        out[i] * (out[i] - 1) === 0;
        sum += out[i] * (1 << i);
    }
    sum === in;
}

template LevelCheck() {
    signal output nullifier;

    signal input minLevel;
    signal input currentLedger;
    signal input issuerKey;
    signal input subject;

    signal input secret;
    signal input level;
    signal input expiry;

    // level - minLevel and expiry - currentLedger must not wrap around.
    component levelMargin = Bits(8);
    levelMargin.in <== level - minLevel;
    component expiryMargin = Bits(32);
    expiryMargin.in <== expiry - currentLedger;

    signal secretSquared;
    secretSquared <== secret * secret;
    nullifier <== secretSquared * secret + issuerKey;

    signal subjectSquared;
    subjectSquared <== subject * subject;
}

component main {public [minLevel, currentLedger, issuerKey, subject]} = LevelCheck();
