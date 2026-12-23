import { sendWebhookNotification, ProtocolEvent } from "./notifier.js";

// Mock listener or integration entry point
export async function handleNewEvent(event: ProtocolEvent) {
  const webhookUrl = process.env.WEBHOOK_URL;
  if (webhookUrl) {
    await sendWebhookNotification(webhookUrl, event);
  } else {
    console.warn("WEBHOOK_URL not set, skipping notification.");
  }
}

// Minimal execution logic for testing
if (import.meta.url === `file://${process.argv[1]}`) {
    const testEvent: ProtocolEvent = {
        contractId: "CC...123",
        eventType: "TEST_EVENT",
        ledger: 12345,
        data: { message: "Webhook test successful" }
    };
    handleNewEvent(testEvent);
}
