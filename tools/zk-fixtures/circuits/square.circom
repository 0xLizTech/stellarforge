pragma circom 2.1.6;

// Smallest useful statement, "I know a square root of y". It has one public
// signal, so the benchmarks can show how cost grows with public inputs.
template Square() {
    signal output y;
    signal input x;
    y <== x * x;
}

component main = Square();
