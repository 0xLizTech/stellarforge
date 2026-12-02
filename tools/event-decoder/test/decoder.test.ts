import { describe, it, expect } from "vitest";
import { decodeDiagnosticEvent } from "../src/decoder.js";
import { xdr } from "@stellar/stellar-sdk";

describe("Event Decoder", () => {
  it("should decode a mock diagnostic event", () => {
    // Mock a simple diagnostic event XDR
    const event = new xdr.DiagnosticEvent({
      inSuccessfulContractCall: true,
      event: new xdr.ContractEvent({
        ext: xdr.ExtensionPoint.fromXDR("AAAAAA==", "base64"),
        contractId: Buffer.from("0".repeat(64), "hex"),
        type: xdr.ContractEventType.diagnostic(),
        body: xdr.ContractEventBody.v0(new xdr.ContractEventV0({
            topics: [xdr.ScVal.scvSymbol("test")],
            data: xdr.ScVal.scvU32(123)
        }))
      })
    });
    
    const xdrBase64 = event.toXDR("base64");
    const decoded = decodeDiagnosticEvent(xdrBase64);
    
    expect(decoded.type).toBe("diagnostic");
    expect(decoded.topics).toContain("test");
    expect(decoded.data).toBe(123);
  });
});
