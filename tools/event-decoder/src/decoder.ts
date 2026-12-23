import { xdr, scValToNative } from "@stellar/stellar-sdk";

export interface DecodedEvent {
  type: string;
  contractId?: string;
  topics: any[];
  data: any;
}

export function decodeDiagnosticEvent(eventXdr: string): DecodedEvent {
  const diagnosticEvent = xdr.DiagnosticEvent.fromXDR(eventXdr, "base64");
  const event = diagnosticEvent.event();
  
  return {
    type: event.type().name,
    contractId: event.contractId()?.toString("hex"),
    topics: event.body().v0().topics().map(topic => scValToNative(topic)),
    data: scValToNative(event.body().v0().data()),
  };
}

export function formatEvent(event: DecodedEvent): string {
  const topicsStr = event.topics.join(" | ");
  return `[Event] Type: ${event.type}
Contract: ${event.contractId || "N/A"}
Topics: ${topicsStr}
Data: ${JSON.stringify(event.data, null, 2)}
-----------------------------------`;
}
