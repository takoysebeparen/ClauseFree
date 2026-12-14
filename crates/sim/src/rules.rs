//! What the simulation reads but never changes: constants from the defines, the guesses in use and the province
//! graph. Built once from the game data; not part of the world state (it is not hashed or saved, because the same
//! data gives the same rules).

use data::Database;
use map::{IndexedLayer, ProvinceMap};

use crate::control::Territory;
use crate::land_combat::{CombatError, CombatRules, Guesses};
use crate::movement::{MissingDefine, MovementRules, Network, NetworkReport};
use crate::organisation::OrgRules;
use crate::production::ProductionRules;
use crate::research::ResearchRules;
use crate::supply::SupplyRules;

/// Read-only inputs of the systems and commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// `None`: battles are not fought (the defines are missing; see [`RulesReport`]).
    pub combat: Option<CombatRules>,
    /// The combat guesses the world fights with: [`Guesses::best_fit`].
    pub guesses: Guesses,
    /// `None`: divisions do not move.
    pub movement: Option<MovementRules>,
    /// `None`: divisions do not regain organisation.
    pub organisation: Option<OrgRules>,
    /// `None`: nothing is researched.
    pub research: Option<ResearchRules>,
    /// `None`: nothing is produced.
    /// `None`: no supply is computed.
    pub supply: Option<SupplyRules>,
    pub production: Option<ProductionRules>,
    pub network: Network,
    /// States' provinces and victory points, for occupation ([`crate::control`]).
    pub territory: Territory,
}

/// What could not be read while building the rules.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RulesReport {
    pub combat: Option<CombatError>,
    pub movement: Option<MissingDefine>,
    pub organisation: Option<MissingDefine>,
    pub research: Option<MissingDefine>,
    pub supply: Option<MissingDefine>,
    pub production: Option<MissingDefine>,
    pub network: NetworkReport,
}

impl Default for Rules {
    /// No combat, no movement, no regain, no research, no production, no provinces: for worlds that only keep the clock and the political map.
    fn default() -> Rules {
        Rules {
            combat: None,
            guesses: Guesses::best_fit(),
            movement: None,
            organisation: None,
            research: None,
            production: None,
            supply: None,
            network: Network::default(),
            territory: Territory::default(),
        }
    }
}

impl Rules {
    /// The rules of the loaded game, with the province graph from the province bitmap.
    /// `terrain` is `terrain.bmp` for the path costs (see [`Network::build`]); `None` uses the provinces' terrain.
    pub fn from_game(db: &Database, map: &ProvinceMap, terrain: Option<&IndexedLayer>) -> (Rules, RulesReport) {
        let mut report = RulesReport::default();
        let combat = CombatRules::from_defines(&db.defines).map_err(|e| report.combat = Some(e)).ok();
        let movement = MovementRules::from_defines(&db.defines).map_err(|e| report.movement = Some(e)).ok();
        let organisation = OrgRules::from_defines(&db.defines).map_err(|e| report.organisation = Some(e)).ok();
        let research = ResearchRules::from_database(db).map_err(|e| report.research = Some(e)).ok();
        let production = ProductionRules::from_database(db).map_err(|e| report.production = Some(e)).ok();
        let (network, network_report) = Network::build(db, map, terrain);
        let mut supply = SupplyRules::from_database(db, &network).map_err(|e| report.supply = Some(e)).ok();
        report.network = network_report;
        let territory = Territory::from_database(db);
        if let Some(s) = supply.as_mut() {
            s.dense = s.build_dense(&network, &territory);
        }
        (
            Rules {
                combat,
                guesses: Guesses::best_fit(),
                movement,
                organisation,
                research,
                production,
                supply,
                network,
                territory,
            },
            report,
        )
    }
}
