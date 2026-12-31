//! Finds out which ships are missing in fleets, and who gets the next one.

use crate::session_data::{FleetId, Fleets, ShipTemplateId};
use crate::types::persistent_entity_id::PersistentFactionId;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// How many ships of every template already belong to the fleets, or are being built for them right now.
#[derive(Default, Debug)]
pub struct FleetStrengths(BTreeMap<FleetId, BTreeMap<ShipTemplateId, u32>>);

impl FleetStrengths {
    pub fn add(&mut self, fleet: FleetId, template: ShipTemplateId) {
        let ships = self.0.entry(fleet).or_default();
        *ships.entry(template).or_default() += 1;
    }

    #[must_use]
    pub fn count(&self, fleet: FleetId, template: ShipTemplateId) -> u32 {
        let ships = self.0.get(&fleet).and_then(|x| x.get(&template));
        ships.copied().unwrap_or(0)
    }

    pub fn templates_of(&self, fleet: FleetId) -> impl Iterator<Item = ShipTemplateId> {
        self.0
            .get(&fleet)
            .into_iter()
            .flat_map(|x| x.keys().copied())
    }
}

/// All the ships that fleets would like to get.
///
/// Whoever misses the largest share of its ships gets the next one. So a small fleet doesn't have to wait until a large one is
/// complete, and all kinds of ships within a fleet are replaced evenly.
#[derive(Debug)]
pub struct FleetRequests(BTreeMap<FleetId, FleetRequest>);

#[derive(Debug)]
struct FleetRequest {
    owner: PersistentFactionId,
    total: Demand,
    ships: BTreeMap<ShipTemplateId, Demand>,
}

#[derive(Default, Copy, Clone, Debug)]
struct Demand {
    wanted: u64,
    missing: u64,
}

impl Demand {
    fn new(wanted: u32, available: u32) -> Self {
        Self {
            wanted: wanted.into(),
            missing: wanted.saturating_sub(available).into(),
        }
    }

    /// Whoever misses the larger share is greater. None of them is wanted zero times.
    fn compare_share(&self, other: &Self) -> Ordering {
        let [ours, theirs] = [(self, other), (other, self)]
            .map(|(a, b)| u128::from(a.missing) * u128::from(b.wanted));
        ours.cmp(&theirs)
    }
}

impl FleetRequests {
    #[must_use]
    pub fn new(fleets: &Fleets, strengths: &FleetStrengths) -> Self {
        let requests = fleets.iter().filter_map(|(id, fleet)| {
            if !fleet.supplies.is_requesting_ships {
                return None;
            }
            let wanted = fleet.wanted_ships().iter();
            let ships: BTreeMap<_, _> = wanted
                .map(|(template, wanted)| {
                    let available = strengths.count(id, *template);
                    (*template, Demand::new(*wanted, available))
                })
                .collect();
            let total = ships.values().fold(Demand::default(), |sum, x| Demand {
                wanted: sum.wanted + x.wanted,
                missing: sum.missing + x.missing,
            });
            let owner = fleet.owner;
            (total.missing > 0).then_some((
                id,
                FleetRequest {
                    owner,
                    total,
                    ships,
                },
            ))
        });
        Self(requests.collect())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The most urgent request that can be fulfilled right now.
    pub fn next(
        &self,
        is_possible: impl Fn(PersistentFactionId, FleetId, ShipTemplateId) -> bool,
    ) -> Option<(FleetId, ShipTemplateId)> {
        let ships = self.0.iter().flat_map(|(id, request)| {
            let ships = request.ships.iter().filter(|(_, x)| x.missing > 0);
            ships.map(move |(template, demand)| (*id, *template, request, demand))
        });
        ships
            .filter(|(fleet, template, request, _)| is_possible(request.owner, *fleet, *template))
            .max_by(|a, b| {
                let order = a.2.total.compare_share(&b.2.total);
                let order = order.then_with(|| a.3.compare_share(b.3));
                // The oldest ones go first if there's no difference
                order.then_with(|| (b.0, b.1).cmp(&(a.0, a.1)))
            })
            .map(|(fleet, template, ..)| (fleet, template))
    }

    /// This fleet is about to get one of these ships.
    pub fn fulfill(&mut self, fleet: FleetId, template: ShipTemplateId) {
        let Some(request) = self.0.get_mut(&fleet) else {
            return;
        };
        if let Some(ships) = request.ships.get_mut(&template).filter(|x| x.missing > 0) {
            ships.missing -= 1;
            request.total.missing -= 1;
        }
        if request.total.missing == 0 {
            self.0.remove(&fleet);
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::session_data::ship_configs::{
        MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
    };
    use crate::types::persistent_entity_id::NextPersistentIds;

    const A: ShipTemplateId = MOCK_MINING_SHIP_CONFIG_ID.id;
    const B: ShipTemplateId = MOCK_TRANSPORT_SHIP_CONFIG_ID.id;

    fn create(wanted: &[&[(ShipTemplateId, u32)]]) -> (Fleets, Vec<FleetId>) {
        let (mut fleets, mut next_ids) = (Fleets::default(), NextPersistentIds::default());
        let owner = PersistentFactionId::next();
        let ids = wanted.iter().map(|ships| {
            let id = fleets.create(owner, String::new(), &mut next_ids);
            let fleet = fleets.get_mut(id).unwrap();
            fleet.set_wanted_ships(ships.iter().copied());
            id
        });
        let ids = ids.collect();
        (fleets, ids)
    }

    fn take_all(mut requests: FleetRequests) -> Vec<(FleetId, ShipTemplateId)> {
        let mut result = Vec::new();
        while let Some((fleet, template)) = requests.next(|_, _, _| true) {
            requests.fulfill(fleet, template);
            result.push((fleet, template));
        }
        assert!(requests.is_empty());
        result
    }

    #[test]
    fn whoever_misses_the_largest_share_goes_first() {
        let (fleets, ids) = create(&[&[(A, 4)], &[(A, 2)]]);
        let mut strengths = FleetStrengths::default();
        strengths.add(ids[0], A);
        let requests = FleetRequests::new(&fleets, &strengths);
        // 3/4 and 2/2, 3/4 and 1/2, 2/4 and 1/2, 1/4 and 1/2, 1/4
        let expected = [1, 0, 0, 1, 0].map(|x| (ids[x], A));
        assert_eq!(expected.to_vec(), take_all(requests));
    }

    #[test]
    fn all_kinds_of_ships_are_replaced_evenly() {
        let (fleets, ids) = create(&[&[(A, 1), (B, 3)]]);
        let requests = FleetRequests::new(&fleets, &FleetStrengths::default());
        let ships: Vec<_> = take_all(requests).into_iter().map(|x| x.1).collect();
        assert_eq!(1, ships[..2].iter().filter(|x| **x == A).count());
        assert_eq!(4, ships.len());
        assert_eq!(1, ids.len());
    }

    #[test]
    fn nobody_gets_more_than_necessary() {
        let (mut fleets, ids) = create(&[&[(A, 1)], &[(A, 1), (B, 0)], &[]]);
        let mut strengths = FleetStrengths::default();
        strengths.add(ids[0], A);
        strengths.add(ids[0], A);
        fleets.get_mut(ids[1]).unwrap().supplies.is_requesting_ships = false;
        assert!(FleetRequests::new(&fleets, &strengths).is_empty());

        let spare = |i: usize, template| {
            let fleet = fleets.get(ids[i]).unwrap();
            fleet.count_spare(template, 2)
        };
        assert_eq!([1, 2], [A, B].map(|x| spare(0, x)));
        assert_eq!(0, spare(2, A));
    }
}
