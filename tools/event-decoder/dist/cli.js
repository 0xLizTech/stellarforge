import { rpc } from "@stellar/stellar-sdk";
import { decodeDiagnosticEvent, formatEvent } from "./decoder.js";
async function main() {
    const txHash = process.argv[2];
    const rpcUrl = process.argv[3] || "https://soroban-testnet.stellar.org";
    if (!txHash) {
        console.error("Usage: sforge-decode <tx-hash> [rpc-url]");
        process.exit(1);
    }
    const server = new rpc.Server(rpcUrl);
    try {
        console.log(`Fetching transaction ${txHash}...`);
        const txResponse = await server.getTransaction(txHash);
        if (txResponse.status === "NOT_FOUND") {
            console.error("Transaction not found.");
            process.exit(1);
        }
        const events = txResponse.diagnosticEvents || txResponse.diagnosticEventsXdr || [];
        console.log(`Found ${events.length} diagnostic events.\n`);
        for (const eventXdr of events) {
            // If it's already a string (XDR), use it, otherwise convert to XDR string
            const xdrString = typeof eventXdr === "string" ? eventXdr : eventXdr.toXDR("base64");
            const decoded = decodeDiagnosticEvent(xdrString);
            console.log(formatEvent(decoded));
        }
    }
    catch (error) {
        console.error("Error decoding events:", error);
        process.exit(1);
    }
}
main();
