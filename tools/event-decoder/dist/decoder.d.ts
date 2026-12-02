export interface DecodedEvent {
    type: string;
    contractId?: string;
    topics: any[];
    data: any;
}
export declare function decodeDiagnosticEvent(eventXdr: string): DecodedEvent;
export declare function formatEvent(event: DecodedEvent): string;
