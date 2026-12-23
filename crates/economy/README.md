# economy
Contains everything related to storing and trading items: Inventories, buy & sell orders, and how their prices are calculated.

Inventories keep track of planned trades. Every order that's created needs to be either completed or cancelled for both trading partners.

This crate should only depend on `game_data`.
