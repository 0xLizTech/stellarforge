export interface ProtocolEvent {
    contractId: string;
    eventType: string;
    ledger: number;
    data: any;
}
export declare function sendWebhookNotification(webhookUrl: string, event: ProtocolEvent): Promise<void>;
