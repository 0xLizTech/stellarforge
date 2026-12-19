'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const snarkjs = require('snarkjs');

const SUBJECT = 'CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM';

function temporaryDirectory() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'zk-prover-'));
}

async function releaseCurve() {
  const curve = await snarkjs.curves.getCurveFromName('bn128');
  await curve.terminate();
}

module.exports = { SUBJECT, temporaryDirectory, releaseCurve };
