💡 **Idea**

Money in a space age is a weird concept. That's why I want to try out something different.

✅ **Implemented:** Stations already have prices, which depend on how much they have in stock. Ships use them to find the best trades, but nobody has to pay anything.

## Where does Money come from?
That depends on how the universe [starts](../README.md#start):

- **Small fish, huge universe:** NPC factions could just have infinite money pouches, like in X. That works well as long as they make up most of the universe.
- **Tiny pockets of space:** Nobody has any money at the start, and there's nobody who could bring some into the game. So maybe there isn't any, and factions don't trade with each other at all.

If a [new trading partner](factions.md#meeting-other-factions) shows up on such an empty map, both sides could barter, for example shield components for wafers. The rate could depend on how badly they need the goods.

## Favor
> You scratch our backs, we scratch yours.

I'd call it quite literally **Favor**.
It's still a numerical value which technically works mostly just like money, but the concept is a little different, as it's also combined with faction standing.

As such, favor is faction specific.

#### Just like money, you will
- Receive Favor for selling goods to a faction.
- Pay (or lose) Favor for buying goods from a faction.
- Be rewarded with favor if you attack enemies of this faction (basically like bounties)

#### Unlike money, you will
- Lose favor when you attack the faction.
- Lose favor when you attack friends of the faction.
- Lose favor when scheduled shipments are delayed.
  - This is probably the most interesting point, as it also affects other factions. You could sow distrust between two factions by raiding their transport ships.

You require a certain amount of favor to be able to trade with a faction.

## Perception
Suddenly being liked less by someone just because you bought a bunch of stuff from them is weird. That's why there's a secondary attribute we'll call **Perception**. As long as you don't do anything bad, Perception is the maximum favor you've ever gained with a faction, and used for your public standing with that faction.

Doing "Bad things" decrease both your Favor and Perception, however, your Perception will be affected more heavily the bigger the difference to your current favor is.

So if you just purchased *a lot* of super expensive goods and then blow up the station producing said goods, the faction will immediately recognize this as high-level sabotage. Similarly, if you are high on favor and do a little whoopsiedoodle by assaulting their allies, the faction will be more lenient with you.

## Open Questions
- What does a new trading partner pay with?
- Is there still any need for Favor on a map without trade between factions?
- How is this supposed to work in multiplayer with different player factions?
    - Could be solved by just using global credits after all, but still use the favor mechanic in the background for standing. Probably easier for the player to understand, too.
