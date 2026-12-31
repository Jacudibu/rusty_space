# economy
Contains everything related to storing and trading items: Inventories, buy & sell orders, and how their prices are calculated.

Inventories keep track of planned trades. Every order that's created needs to be either completed or cancelled for both trading partners.

Ships might have bays that only take ore or gas. These are always filled first, and everything that doesn't fit goes into the hold (`CargoSpace`).

A `StockPlan` decides what a station stores and trades, and how much space there is for each of these goods. `ItemFlows` creates it from everything that's produced and consumed. Goods that are only there for the workers never take up more space than they need.

This crate should only depend on `game_data`.
