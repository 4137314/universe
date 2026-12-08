# Economy

## Goals

- Trade what players **make or discover**: artifacts, blueprints, knowledge.
- **Not pay-to-win:** everything tradeable can be obtained by playing; buying
  saves time, it does not unlock exclusive power.
- A **symbolic developer fee** funds the project, transparently.

## Fee

`universe-economy::FeeSchedule` defines the fee in basis points, split by
weight among core-developer wallets. The ceiling is `MAX_FEE_BPS` = 500 (5 %);
the default proposal is 100 (1 %). Settlement is exact integer arithmetic in the
token's base units and conserves the total. The schedule is loaded from
`economy.toml` (see `config/economy.example.toml`); without a valid one the
marketplace is disabled. No real address is hard-coded in the repository.

## Trust model

The network is peer-to-peer and the client is open source, so **any client can
be modified**: game state on peers cannot be trusted for anything with real
value. Therefore:

1. Ownership of tradeable assets lives **on-chain** (NFT for unique artifacts,
   blueprints and knowledge; fungible tokens for currency).
2. An asset's in-game parameters are **committed by hash** in its token
   metadata, and every client verifies the hash before honouring it.
3. Minting requires proof of in-game work that peers can re-verify
   deterministically (seeded generation makes this possible), and the fee is
   enforced by the marketplace contract, not by clients.

Chain choice, contract design and audits are open decisions (see the
roadmap). Wallet keys never touch the game process: signing goes through an
external wallet (WalletConnect or hardware wallet).

## Legal

Operating a marketplace that takes fees on crypto-asset transfers can be a
regulated activity (in the EU, MiCA). This must be reviewed by a lawyer before
any mainnet launch. Until then the marketplace runs on testnets only.
