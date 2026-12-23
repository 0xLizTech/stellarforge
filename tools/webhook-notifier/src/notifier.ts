import axios from "axios";

export interface ProtocolEvent {
  contractId: string;
  eventType: string;
  ledger: number;
  data: any;
}

export async function sendWebhookNotification(webhookUrl: string, event: ProtocolEvent) {
  const isDiscord = webhookUrl.includes("discord.com");
  
  const payload = isDiscord ? {
    embeds: [{
      title: `StellarForge Protocol Event: ${event.eventType}`,
      color: 0x00ff00,
      fields: [
        { name: "Contract", value: event.contractId, inline: true },
        { name: "Ledger", value: event.ledger.toString(), inline: true },
        { name: "Data", value: `\`\`\`json\n${JSON.stringify(event.data, null, 2)}\n\`\`\`` }
      ],
      timestamp: new Date().toISOString()
    }]
  } : {
    text: `*StellarForge Protocol Event Detected*\n*Type:* ${event.eventType}\n*Contract:* ${event.contractId}\n*Ledger:* ${event.ledger}\n*Data:* ` + JSON.stringify(event.data)
  };

  try {
    await axios.post(webhookUrl, payload);
    console.log(`Notification sent for ${event.eventType}`);
  } catch (error) {
    console.error("Failed to send webhook notification:", error);
  }
}
