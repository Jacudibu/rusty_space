use crate::{
    ConstructableSiteData, PlanetBuildingData, PlanetBuildingKind, PlanetClimateId,
    PlanetClimateManifest, RecipeElement,
};

/// Buildings aren't equally expensive everywhere: Some planets need additional materials, and the more buildings there
/// already are, the more of everything the next one needs. Every planet counts on its own.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct BuildingCosts {
    pub climate: PlanetClimateId,
    /// How many buildings are already there, no matter what they are.
    pub existing_buildings: u32,
}

impl BuildingCosts {
    /// How much more expensive every building makes the next one, in percent of the original costs.
    const INCREASE_PER_BUILDING: u32 = 10;

    /// What everything after this one is going to cost.
    #[must_use]
    pub fn after(self, amount: u32) -> Self {
        Self {
            existing_buildings: self.existing_buildings.saturating_add(amount),
            ..self
        }
    }

    pub(crate) fn of(
        &self,
        building: &PlanetBuildingData,
        climates: &PlanetClimateManifest,
    ) -> ConstructableSiteData {
        let base = &building.constructable_data;
        let mut materials = base.required_materials.clone();

        // Spaceports are the same everywhere, nobody would be able to settle on some of the planets otherwise
        let is_spaceport = matches!(building.kind, PlanetBuildingKind::Spaceport { .. });
        if let Some(climate) = climates.get(&self.climate)
            && !is_spaceport
        {
            for additional in &climate.additional_materials {
                match (materials.iter_mut()).find(|x| x.item_id == additional.item_id) {
                    Some(material) => material.amount += additional.amount,
                    None => materials.push(*additional),
                }
            }
        }

        let increase = Self::INCREASE_PER_BUILDING.saturating_mul(self.existing_buildings);
        let percent = u64::from(increase.saturating_add(100));
        let materials = materials.into_iter().map(|x| RecipeElement {
            item_id: x.item_id,
            amount: u32::try_from((u64::from(x.amount) * percent).div_ceil(100))
                .unwrap_or(u32::MAX),
        });
        ConstructableSiteData::new(base.required_build_power, materials.collect())
    }
}
