//! Opt-in item loss on damage (`[DamageLoss]` in a zone's arena.conf).
//!
//! When a zone authors the section, it replaces the reference game's
//! `DamageFactor` roll. Each non-lethal hit that leaves the ship below
//! `EnergyPercent` of its maximum energy may cost one item the player owns,
//! chosen evenly among the listed items they hold. The chance is zero at the
//! threshold and rises with the square of the shortfall to `MaxChance` (per
//! mille) at zero energy. Only owned items are candidates, so a loss always
//! takes something and never falls back to an energy penalty.

/// Prize ids the section may list (positive Continuum prize numbers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LossItem {
    Bounce,
    MultiFire,
    Proximity,
    Shrapnel,
}

impl LossItem {
    pub(crate) const ALL: [Self; 4] = [
        Self::Bounce,
        Self::MultiFire,
        Self::Proximity,
        Self::Shrapnel,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Bounce => "Bounce",
            Self::MultiFire => "MultiFire",
            Self::Proximity => "Proximity",
            Self::Shrapnel => "Shrapnel",
        }
    }

    pub(crate) fn prize_id(self) -> i16 {
        match self {
            Self::Bounce => 10,
            Self::MultiFire => 15,
            Self::Proximity => 16,
            Self::Shrapnel => 19,
        }
    }

    pub(crate) fn owned(self, weapons: &crate::authority::WeaponInventory) -> bool {
        match self {
            Self::Bounce => weapons.bouncing_bullets,
            Self::MultiFire => weapons.multifire_capable,
            Self::Proximity => weapons.proximity_bombs,
            Self::Shrapnel => weapons.shrapnel > 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DamageLossRules {
    /// Energy, as a percentage of maximum, below which losses can happen.
    pub(crate) energy_percent: u8,
    /// Chance per hit at zero energy, in parts per thousand.
    pub(crate) max_chance_per_mille: u16,
    pub(crate) items: Vec<LossItem>,
}

impl DamageLossRules {
    /// Chance in parts per million that a hit leaving `energy` of `max_energy`
    /// costs an item.
    pub(crate) fn chance_per_million(&self, energy: u32, max_energy: u32) -> u32 {
        if max_energy == 0 || self.energy_percent == 0 {
            return 0;
        }
        // Work in hundredths of a percent of the maximum to stay integral.
        let threshold = u64::from(self.energy_percent) * 100;
        let level = u64::from(energy) * 10_000 / u64::from(max_energy);
        if level >= threshold {
            return 0;
        }
        let shortfall = threshold - level;
        (u64::from(self.max_chance_per_mille) * 1_000 * shortfall * shortfall
            / (threshold * threshold)) as u32
    }

    /// Roll one hit. Returns the prize id to remove, if any.
    pub(crate) fn roll(
        &self,
        rng_seed: &mut i32,
        energy: u32,
        max_energy: u32,
        weapons: &crate::authority::WeaponInventory,
    ) -> Option<i16> {
        let chance = self.chance_per_million(energy, max_energy);
        if chance == 0 {
            return None;
        }
        if crate::vie::vie_rng_next(rng_seed) % 1_000_000 >= chance {
            return None;
        }
        let owned = self
            .items
            .iter()
            .copied()
            .filter(|item| item.owned(weapons))
            .collect::<Vec<_>>();
        if owned.is_empty() {
            return None;
        }
        let pick = crate::vie::vie_rng_next(rng_seed) as usize % owned.len();
        Some(owned[pick].prize_id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> DamageLossRules {
        DamageLossRules {
            energy_percent: 50,
            max_chance_per_mille: 100,
            items: LossItem::ALL.to_vec(),
        }
    }

    #[test]
    fn the_chance_is_zero_at_half_energy_and_rises_toward_empty() {
        let rules = rules();
        assert_eq!(rules.chance_per_million(2000, 2000), 0);
        assert_eq!(rules.chance_per_million(1000, 2000), 0);
        let just_below = rules.chance_per_million(990, 2000);
        assert!(just_below > 0 && just_below < 100, "{just_below}");
        assert_eq!(rules.chance_per_million(500, 2000), 25_000);
        assert_eq!(rules.chance_per_million(0, 2000), 100_000);
        assert!(rules.chance_per_million(100, 2000) > rules.chance_per_million(400, 2000));
        assert_eq!(rules.chance_per_million(0, 0), 0);
    }

    #[test]
    fn only_owned_items_are_lost() {
        let rules = DamageLossRules {
            max_chance_per_mille: 1000,
            ..rules()
        };
        let weapons = crate::authority::WeaponInventory {
            proximity_bombs: true,
            ..Default::default()
        };
        let mut seed = 7;
        for _ in 0..200 {
            assert_eq!(rules.roll(&mut seed, 0, 2000, &weapons), Some(16));
        }
        let empty = crate::authority::WeaponInventory::default();
        assert_eq!(rules.roll(&mut seed, 0, 2000, &empty), None);
    }

    #[test]
    fn every_owned_item_can_be_picked() {
        let rules = DamageLossRules {
            max_chance_per_mille: 1000,
            ..rules()
        };
        let weapons = crate::authority::WeaponInventory {
            bouncing_bullets: true,
            multifire_capable: true,
            proximity_bombs: true,
            shrapnel: 3,
            ..Default::default()
        };
        let mut seed = 11;
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..400 {
            seen.extend(rules.roll(&mut seed, 0, 2000, &weapons));
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![10, 15, 16, 19]);
    }
}
