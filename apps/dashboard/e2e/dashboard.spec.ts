import { expect, test, type Page } from "@playwright/test";
import { Networks } from "@stellar/stellar-sdk";

import { GOVERNANCE_ID, VAULT_ID } from "./env";
import { mockChain, type Options } from "./mocks";

let consoleErrors: string[];

test.beforeEach(({ page }) => {
  consoleErrors = [];
  page.on("console", (message) => {
    if (message.type() === "error") consoleErrors.push(message.text());
  });
  page.on("pageerror", (error) => consoleErrors.push(error.message));
});

test.afterEach(() => {
  expect(consoleErrors).toEqual([]);
});

async function open(page: Page, options?: Options) {
  const chain = await mockChain(page, options);
  await page.goto("./");
  return chain;
}

async function connect(page: Page) {
  await page.getByRole("button", { name: "Connect wallet" }).click();
  await expect(page.getByRole("status")).toHaveText("Wallet connected.");
}

async function deposit(page: Page, amount: string) {
  await page.getByLabel("Amount of underlying asset").fill(amount);
  await page.getByRole("button", { name: "Deposit" }).click();
}

test("connects the wallet and enables the forms", async ({ page }) => {
  const chain = await open(page);
  await expect(page.getByRole("button", { name: "Deposit" })).toBeDisabled();
  await expect(page.getByRole("button", { name: "Cast vote" })).toBeDisabled();

  await connect(page);

  await expect(page.getByText(`Connected: ${chain.address}`)).toBeVisible();
  await expect(page.getByText("Your shares: 0")).toBeVisible();
  await expect(page.getByRole("button", { name: "Deposit" })).toBeEnabled();
  await expect(page.getByRole("button", { name: "Cast vote" })).toBeEnabled();
});

test("refuses a wallet that is not on testnet", async ({ page }) => {
  await open(page, { walletPassphrase: Networks.PUBLIC });

  await page.getByRole("button", { name: "Connect wallet" }).click();

  await expect(page.getByRole("alert").filter({ hasText: "Testnet" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Deposit" })).toBeDisabled();
});

test("deposits the exact base units, signed by the wallet", async ({ page }) => {
  const chain = await open(page);
  await connect(page);

  await deposit(page, "12.5");

  await expect(page.getByRole("status")).toHaveText(/^Deposit confirmed: [0-9a-f]{64}$/);
  await expect(page.getByText("Your shares: 12.5")).toBeVisible();
  expect(chain.submitted).toEqual([
    {
      contractId: VAULT_ID,
      method: "deposit",
      args: [chain.address, 125_000_000n],
      signedByWallet: true,
    },
  ]);
});

for (const support of ["for", "against"] as const) {
  test(`votes ${support} a proposal`, async ({ page }) => {
    const chain = await open(page);
    await connect(page);

    await page.getByLabel("Proposal ID").fill("3");
    await page.getByRole("combobox", { name: "Vote" }).selectOption(support);
    await page.getByLabel("Weight").fill("40");
    await page.getByRole("button", { name: "Cast vote" }).click();

    await expect(page.getByRole("status")).toHaveText(/^Vote confirmed: [0-9a-f]{64}$/);
    expect(chain.submitted).toEqual([
      {
        contractId: GOVERNANCE_ID,
        method: "vote",
        args: [chain.address, 3n, support === "for", 40n],
        signedByWallet: true,
      },
    ]);
  });
}

test("rejects an amount it would have to round", async ({ page }) => {
  const chain = await open(page);
  await connect(page);

  await deposit(page, "1.00000001");

  await expect(page.getByRole("alert").filter({ hasText: "7 decimal places" })).toBeVisible();
  expect(chain.submitted).toEqual([]);
});

test("submits nothing when the contract refuses in simulation", async ({ page }) => {
  const chain = await open(page, { refuse: "deposit" });
  await connect(page);

  await deposit(page, "1");

  await expect(page.getByRole("alert").filter({ hasText: "Error(Contract, #13)" })).toBeVisible();
  expect(chain.submitted).toEqual([]);
});

test("submits nothing when the user declines to sign", async ({ page }) => {
  const chain = await open(page, { declineSignature: true });
  await connect(page);

  await deposit(page, "1");

  await expect(page.getByRole("alert").filter({ hasText: "rejected this request" })).toBeVisible();
  expect(chain.submitted).toEqual([]);
});

test("reports a transaction that fails on the network", async ({ page }) => {
  await open(page, { failOnChain: true });
  await connect(page);

  await deposit(page, "1");

  await expect(page.getByRole("alert").filter({ hasText: "failed on the network" })).toBeVisible();
  await expect(page.getByRole("status")).toHaveText("");
});

test("can connect and deposit using only the keyboard", async ({ page }) => {
  const chain = await open(page);

  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Connect wallet" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("status")).toHaveText("Wallet connected.");

  await page.getByLabel("Amount of underlying asset").focus();
  await page.keyboard.type("2");
  await page.keyboard.press("Enter");

  await expect(page.getByRole("status")).toHaveText(/^Deposit confirmed/);
  expect(chain.submitted.map((call) => call.method)).toEqual(["deposit"]);
});
