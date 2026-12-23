import { StrKey } from "@stellar/stellar-sdk";

export const BASE_PATH = "/preview";
export const RPC_URL = "https://rpc.mock.invalid";
export const VAULT_ID = StrKey.encodeContract(Buffer.alloc(32, 1));
export const GOVERNANCE_ID = StrKey.encodeContract(Buffer.alloc(32, 2));
