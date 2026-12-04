use vgc_core::{ProcessedBattle, Side};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedRoles {
    pub leads: Option<Vec<String>>,
    pub backs: Option<Vec<String>>,
    pub backs_complete: bool,
}

/// Positive observed identities are useful even when an unused selection stays
/// hidden. A partial list never asserts that the remaining slots were empty.
pub fn observed_roles(battle: &ProcessedBattle, side: Side) -> ObservedRoles {
    let coverage = &battle.coverage[side.index()];
    let names = |members: &[u8]| -> Option<Vec<String>> {
        members
            .iter()
            .map(|member| {
                battle
                    .roster
                    .iter()
                    .find(|p| p.side == side && p.member == *member && p.identity_reliable)
                    .map(|p| p.species.clone())
            })
            .collect()
    };
    let leads = (coverage.leads_known && coverage.identity_complete)
        .then(|| names(&coverage.leads))
        .flatten();
    let backs = leads.as_ref().and_then(|_| {
        if coverage.backs.is_empty() && !coverage.selection_known {
            None
        } else {
            names(&coverage.backs)
        }
    });
    let backs_complete = backs.is_some() && coverage.selection_known;
    ObservedRoles {
        leads,
        backs,
        backs_complete,
    }
}

#[cfg(test)]
#[path = "roles_tests.rs"]
mod tests;
