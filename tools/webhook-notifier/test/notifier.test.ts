import { describe, it, expect, vi } from "vitest";
import { sendWebhookNotification } from "../src/notifier.js";
import axios from "axios";

vi.mock("axios");

describe("Webhook Notifier", () => {
  it("should format Discord payload correctly", async () => {
    const postSpy = vi.spyOn(axios, "post").mockResolvedValue({ status: 200 });
    const webhookUrl = "https://discord.com/api/webhooks/123";
    const event = {
      contractId: "test-contract",
      eventType: "TEST",
      ledger: 100,
      data: { key: "value" }
    };

    await sendWebhookNotification(webhookUrl, event);

    expect(postSpy).toHaveBeenCalledWith(webhookUrl, expect.objectContaining({
      embeds: expect.arrayContaining([
        expect.objectContaining({
          title: expect.stringContaining("TEST")
        })
      ])
    }));
  });
});
