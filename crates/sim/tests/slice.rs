//! The playable slice on a small synthetic map: wars, move orders, battles opened by moves, retreats, occupation.
//! These check that the systems do what `docs/CANON.md` ("Land movement", "Battles in the world") says we intend;
//! they are not proof of canon.

use common::Fixed;
use data::Tag;
use data::provinces::ProvinceId;
use data::states::StateId;
use sim::army::{Division, DivisionId, Template, TemplateId};
use sim::command::{Outcome, Rejection};
use sim::division::DivisionStats;
use sim::land_combat::{CombatRules, Guesses};
use sim::movement::{Edge, MovementRules, Network, Node};
use sim::organisation::OrgRules;
use sim::production::{CannotProduce, CountryProduction, Producible, ProductionRules};
use sim::research::{Blocked, CountryResearch, ResearchRules, Slot, TechInfo};
use sim::time::GameTime;
use sim::world::StateControl;
use sim::{Command, CommandKind, Issuer, Rules, Simulation, World, slice_systems};
use std::collections::BTreeMap;

fn f(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn tag(s: &str) -> Tag {
    Tag::parse(s).unwrap_or_else(|| panic!("tag {s}"))
}

fn p(id: u32) -> ProvinceId {
    ProvinceId(id)
}

/// The numbers of the base game's defines (read 2026-12-07); a 4 km/h division covers 1 of path cost an hour (oracle
/// O5), so an edge of cost 20 takes 20 hours.
fn rules() -> Rules {
    let combat = CombatRules {
        str_dice: 2,
        org_dice: 4,
        str_armor_dice: 2,
        org_armor_dice: 6,
        str_damage: f("0.06"),
        org_damage: f("0.053"),
        strength_loss: f("0.7"),
        hit_with_defense: f("0.1"),
        hit_without_defense: f("0.4"),
        piercing: vec![(f("1"), f("1")), (f("0.75"), f("0.8")), (f("0.5"), f("0.65")), (f("0"), f("0.5"))],
        night_penalty: f("-0.5"),
        river_small: f("-0.3"),
        river_large: f("-0.6"),
        minimum_hours: 4,
        tactic_swap_hours: 12,
        experience_per_hour: f("0.0001"),
        experience_levels: vec![f("0.1"), f("0.3"), f("0.75"), f("0.9")],
        experience_step: f("0.25"),
    };
    let movement = MovementRules {
        combat_speed: f("0.33"),
        retreat_bonus: f("0.25"),
        zero_org_modifier: f("-0.8"),
        low_org_for_attack: f("0.3"),
        org_loss_on_conquer: f("0.2"),
    };
    // 1 - 2 - 3 - 4 in a row, 20 pixels apart; 5 hangs off 3.
    let mut network = Network::default();
    let links = [(1, 2), (2, 3), (3, 4), (3, 5)];
    for id in 1..=5 {
        let edges = links
            .iter()
            .filter_map(|&(a, b)| match (a == id, b == id) {
                (true, _) => Some(b),
                (_, true) => Some(a),
                _ => None,
            })
            .map(|to| Edge { to: p(to), cost: Fixed::from_int(20) })
            .collect::<Vec<_>>();
        let mut edges = edges;
        edges.sort_by_key(|e| e.to);
        network.nodes.insert(p(id), Node { centre: (0, 0), terrain_attack: Fixed::ZERO, infrastructure_gap: 0, edges });
    }
    let organisation = OrgRules {
        infrastructure_impact: f("0.5"),
        reliability_at_rest: f("-0.3"),
        reliability_moving: f("-1.0"),
        moving: f("-0.2"),
        low_level: f("0.25"),
        low_bonus: f("1.0"),
        high_level: f("0.80"),
        high_penalty: f("-0.5"),
    };
    Rules {
        combat: Some(combat),
        guesses: Guesses::best_fit(),
        movement: Some(movement),
        organisation: Some(organisation),
        research: Some(research_rules()),
        production: Some(production_rules()),
        supply: None,
        network,
        territory: Default::default(),
    }
}

/// The base game's production defines (read 2026-12-10) and one equipment, `rifle` (cost 0.5), enabled by `basic`.
fn production_rules() -> ProductionRules {
    let mut equipment = BTreeMap::new();
    equipment.insert(
        "rifle".to_string(),
        Producible { cost: f("0.5"), max_factories: None, technologies: vec!["basic".into()] },
    );
    ProductionRules {
        factory_output: f("4.5"),
        start_efficiency: f("10"),
        max_efficiency: f("50"),
        growth: f("0.001"),
        unused_loss: f("1"),
        max_per_line: 150,
        factory_buildings: vec!["arms_factory".into()],
        equipment,
    }
}

/// The base game's research defines (read 2026-12-09) and two technologies: `basic` (cost 1, current in 1936) leads
/// to `improved` (cost 1, current in 1937).
fn research_rules() -> ResearchRules {
    let tech = |start_year: i64, parents: &[&str]| TechInfo {
        cost: Fixed::ONE,
        start_year: Some(start_year),
        parents: parents.iter().map(|p| p.to_string()).collect(),
        dependencies: Vec::new(),
        excludes: Vec::new(),
        selectable: true,
    };
    let mut techs = BTreeMap::new();
    techs.insert("basic".to_string(), tech(1936, &[]));
    techs.insert("improved".to_string(), tech(1937, &["basic"]));
    ResearchRules {
        base_days: f("110"),
        year_ahead_penalty: f("2"),
        saved_days_max: f("30"),
        min_speed: f("0.1"),
        techs,
    }
}

/// Infantry without a recovery rate, so that the tests of movement and battles see no regain.
fn infantry() -> DivisionStats {
    DivisionStats {
        soft_attack: f("36"),
        hard_attack: f("6"),
        defense: f("132"),
        breakthrough: f("18"),
        piercing: f("4"),
        speed: Some(f("4")),
        hp: f("150"),
        organisation: f("60"),
        ..Default::default()
    }
}

fn division(owner: &str, template: u32, location: u32) -> Division {
    let stats = infantry();
    Division {
        owner: tag(owner),
        name: None,
        template: TemplateId(template),
        location: p(location),
        strength: stats.hp,
        organisation: stats.organisation,
        equipment: Fixed::ONE,
        experience: Fixed::ZERO,
        movement: None,
    }
}

/// AAA holds provinces 1-2, BBB holds 3-5. AAA's division 1 stands in 1, BBB's division 2 in 3.
fn world(seed: u64) -> World {
    let mut w = World::empty(GameTime(1936 * 365 * 24), seed);
    w.countries = vec![tag("AAA"), tag("BBB")];
    for (id, owner) in [(1, "AAA"), (2, "AAA"), (3, "BBB"), (4, "BBB"), (5, "BBB")] {
        w.province_control.insert(p(id), tag(owner));
    }
    w.templates = vec![
        Template { owner: tag("AAA"), name: "inf".into(), stats: infantry() },
        Template { owner: tag("BBB"), name: "inf".into(), stats: infantry() },
    ];
    w.divisions.insert(DivisionId(1), division("AAA", 0, 1));
    w.divisions.insert(DivisionId(2), division("BBB", 1, 3));
    w.research.insert(tag("AAA"), CountryResearch { slots: vec![Slot::default()], ..Default::default() });
    // AAA's state 1 has 4 military factories.
    w.states.insert(StateId(1), StateControl { owner: Some(tag("AAA")), controller: Some(tag("AAA")) });
    w.military_factories.insert(StateId(1), 4);
    w.production.insert(tag("AAA"), CountryProduction::default());
    w
}

fn simulation(world: World) -> Simulation {
    let mut sim = Simulation::with_rules(world, rules());
    for system in slice_systems() {
        sim.add_system(system);
    }
    sim
}

fn order(sim: &mut Simulation, kind: CommandKind) {
    let tick = sim.world().time.plus_hours(1);
    sim.submit(Command { tick, issuer: Issuer(0), kind }).unwrap_or_else(|e| panic!("{e}"));
}

fn last_outcome(sim: &Simulation) -> Outcome {
    sim.log().last().map(|e| e.outcome.clone()).unwrap_or_else(|| panic!("no command executed"))
}

fn location(sim: &Simulation, id: u32) -> Option<ProvinceId> {
    sim.world().divisions.get(&DivisionId(id)).map(|d| d.location)
}

#[test]
fn a_move_takes_path_cost_over_speed() {
    let mut sim = simulation(world(1));
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(2) });
    // 20 pixels at one pixel an hour: the order executes in hour 1, the systems move it the same hour.
    sim.run_hours(19);
    assert_eq!(last_outcome(&sim), Outcome::Applied);
    assert_eq!(location(&sim, 1), Some(p(1)));
    sim.run_hours(1);
    assert_eq!(location(&sim, 1), Some(p(2)));
    assert!(sim.world().divisions[&DivisionId(1)].movement.is_none());
}

#[test]
fn infrastructure_below_maximum_does_not_slow_the_entry() {
    // Oracle O5: infantry entering provinces 1 to 3 levels below the maximum kept its full speed.
    let mut rules = rules();
    if let Some(n) = rules.network.nodes.get_mut(&p(2)) {
        n.infrastructure_gap = 4;
    }
    let mut sim = Simulation::with_rules(world(1), rules);
    for system in slice_systems() {
        sim.add_system(system);
    }
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(2) });
    sim.run_hours(19);
    assert_eq!(location(&sim, 1), Some(p(1)));
    sim.run_hours(1);
    assert_eq!(location(&sim, 1), Some(p(2)));
}

#[test]
fn foreign_ground_needs_a_war() {
    let mut sim = simulation(world(1));
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(4) });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Rejected(Rejection::NoPath { division: DivisionId(1), target: p(4) }));

    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("AAA") });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Rejected(Rejection::SameCountry(tag("AAA"))));
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Applied);
    assert!(sim.world().at_war(tag("BBB"), tag("AAA")));
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("BBB"), defender: tag("AAA") });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Rejected(Rejection::AlreadyAtWar(tag("BBB"), tag("AAA"))));
}

#[test]
fn entering_an_empty_enemy_province_takes_it() {
    let mut w = world(1);
    w.divisions.remove(&DivisionId(2));
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
    let mut sim = simulation(w);
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
    sim.run_hours(1);
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
    sim.run_hours(20);
    assert_eq!(location(&sim, 1), Some(p(3)));
    assert_eq!(sim.world().province_control.get(&p(3)), Some(&tag("AAA")));
    // ORG_LOSS_FACTOR_ON_CONQUER = 0.2 of 60.
    assert_eq!(sim.world().divisions[&DivisionId(1)].organisation, f("48"));
}

#[test]
fn an_attack_opens_a_battle_and_the_loser_retreats() {
    let mut w = world(7);
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
    // The defender is weak, so the attacker wins.
    if let Some(d) = w.divisions.get_mut(&DivisionId(2)) {
        d.organisation = f("5");
    }
    let mut sim = simulation(w);
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
    sim.run_hours(1);
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
    sim.run_hours(1);
    let battle = sim.world().battles.get(&p(3)).unwrap_or_else(|| panic!("battle in 3"));
    assert_eq!(battle.attackers, vec![DivisionId(1)]);
    assert_eq!(battle.defenders, vec![DivisionId(2)]);
    assert!(battle.front.is_some());

    let mut retreated = false;
    for _ in 0..24 * 10 {
        sim.step();
        let d2 = &sim.world().divisions[&DivisionId(2)];
        retreated |= d2.retreating();
        if location(&sim, 1) == Some(p(3)) {
            break;
        }
    }
    assert!(retreated, "the beaten defender retreats");
    assert_eq!(location(&sim, 1), Some(p(3)), "the attacker moves in after the battle");
    assert!(sim.world().battles.is_empty());
    assert_eq!(sim.world().province_control.get(&p(3)), Some(&tag("AAA")));
    // The defender fell back to one of its own neighbours of 3 (4 is cheaper than 5 only by id).
    sim.run_hours(24 * 5);
    let d2 = &sim.world().divisions[&DivisionId(2)];
    assert_eq!(d2.location, p(4));
    assert!(d2.movement.is_none());
}

#[test]
fn a_defender_with_nowhere_to_go_is_destroyed() {
    let mut w = world(7);
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
    if let Some(d) = w.divisions.get_mut(&DivisionId(2)) {
        d.organisation = f("5");
    }
    // BBB keeps only province 3.
    w.province_control.insert(p(4), tag("AAA"));
    w.province_control.insert(p(5), tag("AAA"));
    let mut sim = simulation(w);
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
    sim.run_hours(1);
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
    sim.run_hours(24 * 10);
    assert!(!sim.world().divisions.contains_key(&DivisionId(2)));
    assert_eq!(location(&sim, 1), Some(p(3)));
}

#[test]
fn a_beaten_attacker_gives_up() {
    let mut w = world(3);
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
    if let Some(d) = w.divisions.get_mut(&DivisionId(1)) {
        d.organisation = f("5");
    }
    let mut sim = simulation(w);
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
    sim.run_hours(1);
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
    sim.run_hours(24 * 5);
    let d1 = &sim.world().divisions[&DivisionId(1)];
    assert_eq!(d1.location, p(2));
    assert!(d1.movement.is_none());
    assert!(sim.world().battles.is_empty());
    assert_eq!(location(&sim, 2), Some(p(3)));
}

/// The world of [`world`] with O7's infantry (recovery 0.30, reliability 90%) and a network whose infrastructure is
/// 4 of 5 everywhere.
fn recovering_world(seed: u64) -> (World, Rules) {
    let mut w = world(seed);
    for t in &mut w.templates {
        t.stats.recovery = f("0.3");
        t.stats.reliability = f("0.9");
    }
    let mut rules = rules();
    rules.network.infrastructure_max = 5;
    for n in rules.network.nodes.values_mut() {
        n.infrastructure_gap = 1;
    }
    (w, rules)
}

fn organisation(sim: &Simulation, id: u32) -> Fixed {
    sim.world().divisions[&DivisionId(id)].organisation
}

#[test]
fn a_resting_division_regains_organisation() {
    let (mut w, rules) = recovering_world(1);
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).organisation = Fixed::ZERO;
    let mut sim = Simulation::with_rules(w, rules);
    for system in slice_systems() {
        sim.add_system(system);
    }
    // 0.3 × (1 + 15% − 3% + 100%) = 0.636 an hour below a quarter of 60.
    sim.run_hours(1);
    assert_eq!(organisation(&sim, 1), f("0.636"));
    sim.run_hours(23);
    assert_eq!(organisation(&sim, 1), f("15.264"));
    // Then 0.336 an hour up to 80%, 0.186 above, never past full.
    sim.run_hours(1);
    assert_eq!(organisation(&sim, 1), f("15.6"));
    sim.run_hours(24 * 20);
    assert_eq!(organisation(&sim, 1), f("60"));
}

#[test]
fn a_marching_division_regains_less() {
    let (mut w, rules) = recovering_world(1);
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).organisation = Fixed::ZERO;
    let mut sim = Simulation::with_rules(w, rules);
    for system in slice_systems() {
        sim.add_system(system);
    }
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(2) });
    // Moving at 0 organisation: 0.3 × (1 + 15% − 10% − 20% + 100%) = 0.555.
    sim.run_hours(1);
    assert!(sim.world().divisions[&DivisionId(1)].movement.is_some());
    assert_eq!(organisation(&sim, 1), f("0.555"));
}

#[test]
fn a_division_in_battle_regains_nothing() {
    // The same battle with and without the regain system: while it lasts, both sides lose exactly the same.
    let run = |with_regain: bool| {
        let (mut w, rules) = recovering_world(7);
        w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
        let mut sim = Simulation::with_rules(w, rules);
        for system in slice_systems() {
            if with_regain || system.name() != "organisation regain" {
                sim.add_system(system);
            }
        }
        order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
        sim.run_hours(1);
        order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
        sim.run_hours(5);
        assert!(sim.world().battles.contains_key(&p(3)), "the battle still goes on");
        (organisation(&sim, 1), organisation(&sim, 2))
    };
    let with = run(true);
    assert!(with.0 < f("60") && with.1 < f("60"), "both sides lost organisation: {with:?}");
    assert_eq!(with, run(false));
}

#[test]
fn the_same_orders_give_the_same_world() {
    let run = |seed: u64| {
        let mut w = world(seed);
        w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
        let mut sim = simulation(w);
        order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
        sim.run_hours(1);
        order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(5) });
        let mut hashes = Vec::new();
        for _ in 0..24 * 30 {
            sim.step();
            hashes.push(sim.hash());
        }
        hashes
    };
    assert_eq!(run(11), run(11));
    assert_ne!(run(11), run(12));
}

fn research(sim: &Simulation) -> &CountryResearch {
    &sim.world().research[&tag("AAA")]
}

fn research_order(sim: &mut Simulation, slot: usize, tech: Option<&str>) {
    order(sim, CommandKind::Research { country: tag("AAA"), slot, tech: tech.map(str::to_string) });
}

#[test]
fn a_technology_is_researched_in_its_days() {
    let mut sim = simulation(world(1));
    // The order executes in hour 1 of 1 January 1936; research runs at each midnight.
    research_order(&mut sim, 0, Some("basic"));
    sim.run_hours(109 * 24);
    assert_eq!(last_outcome(&sim), Outcome::Applied);
    // 109 points after 109 midnights; a technology of cost 1 needs 110.
    assert!(!research(&sim).known.contains("basic"));
    assert_eq!(research(&sim).slots[0].tech.as_deref(), Some("basic"));
    sim.run_hours(24);
    assert!(research(&sim).known.contains("basic"));
    assert_eq!(research(&sim).slots[0].tech, None, "the slot is free again");
}

#[test]
fn research_orders_are_checked() {
    let mut sim = simulation(world(1));
    research_order(&mut sim, 0, Some("improved"));
    sim.run_hours(1);
    assert_eq!(
        last_outcome(&sim),
        Outcome::Rejected(Rejection::CannotResearch { tech: "improved".into(), why: Blocked::NoParent })
    );
    research_order(&mut sim, 1, Some("basic"));
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Rejected(Rejection::UnknownSlot { country: tag("AAA"), slot: 1 }));
    order(&mut sim, CommandKind::Research { country: tag("BBB"), slot: 0, tech: Some("basic".into()) });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Rejected(Rejection::UnknownCountry(tag("BBB"))));
}

#[test]
fn an_idle_slot_saves_days_for_the_next_technology() {
    let mut sim = simulation(world(1));
    sim.run_hours(40 * 24);
    assert_eq!(research(&sim).slots[0].saved, f("30"), "capped at BASE_RESEARCH_POINTS_SAVED");
    research_order(&mut sim, 0, Some("basic"));
    sim.run_hours(1);
    assert_eq!(research(&sim).slots[0].saved, Fixed::ZERO);
    assert_eq!(research(&sim).progress["basic"], f("30"), "30 saved days are 30 points");
}

fn stockpile(sim: &Simulation, equipment: &str) -> i64 {
    sim.world().production[&tag("AAA")].stockpile.get(equipment).copied().unwrap_or(0)
}

fn add_line(sim: &mut Simulation, factories: i64) {
    let kind = CommandKind::AddProductionLine { country: tag("AAA"), equipment: "rifle".into(), factories };
    order(sim, kind);
}

#[test]
fn military_factories_produce_on_a_line() {
    let mut w = world(1);
    w.research.get_mut(&tag("AAA")).unwrap_or_else(|| panic!("AAA")).known.insert("basic".into());
    let mut sim = simulation(w);
    add_line(&mut sim, 10);
    sim.run_hours(24);
    assert_eq!(last_outcome(&sim), Outcome::Applied);
    let line = &sim.world().production[&tag("AAA")].lines[0];
    // Asks for 10, the country has 4: 4.5 × (4 × 10%) = 1.8 of cost, three rifles of 0.5 and 0.3 left.
    assert_eq!(line.assigned, 4);
    assert_eq!(stockpile(&sim, "rifle"), 3);
    assert_eq!(line.progress, f("0.3"));
    assert_eq!(line.efficiency[0], f("10.25"));
    assert_eq!(line.efficiency[9], f("10"), "unused slots stay at the base");
}

#[test]
fn an_occupied_state_gives_its_owner_no_factories() {
    let mut w = world(1);
    w.research.get_mut(&tag("AAA")).unwrap_or_else(|| panic!("AAA")).known.insert("basic".into());
    w.states.insert(StateId(1), StateControl { owner: Some(tag("AAA")), controller: Some(tag("BBB")) });
    let mut sim = simulation(w);
    add_line(&mut sim, 4);
    sim.run_hours(24);
    assert_eq!(sim.world().production[&tag("AAA")].lines[0].assigned, 0);
    assert_eq!(stockpile(&sim, "rifle"), 0);
}

#[test]
fn production_orders_are_checked() {
    let mut sim = simulation(world(1));
    add_line(&mut sim, 4);
    sim.run_hours(1);
    assert_eq!(
        last_outcome(&sim),
        Outcome::Rejected(Rejection::CannotProduce { equipment: "rifle".into(), why: CannotProduce::NotEnabled })
    );
    order(&mut sim, CommandKind::AddProductionLine { country: tag("AAA"), equipment: "tank".into(), factories: 1 });
    sim.run_hours(1);
    assert_eq!(
        last_outcome(&sim),
        Outcome::Rejected(Rejection::CannotProduce { equipment: "tank".into(), why: CannotProduce::NotProducible })
    );
    order(&mut sim, CommandKind::SetLineFactories { country: tag("AAA"), line: 0, factories: 2 });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Rejected(Rejection::UnknownLine { country: tag("AAA"), line: 0 }));
}

#[test]
fn a_researched_technology_opens_production() {
    let mut sim = simulation(world(1));
    research_order(&mut sim, 0, Some("basic"));
    sim.run_hours(111 * 24);
    assert!(research(&sim).known.contains("basic"));
    add_line(&mut sim, 4);
    order(&mut sim, CommandKind::SetLineFactories { country: tag("AAA"), line: 0, factories: 1 });
    sim.run_hours(1);
    assert_eq!(last_outcome(&sim), Outcome::Applied);
    assert_eq!(sim.world().production[&tag("AAA")].lines[0].factories, 1);
    order(&mut sim, CommandKind::RemoveProductionLine { country: tag("AAA"), line: 0 });
    sim.run_hours(1);
    assert!(sim.world().production[&tag("AAA")].lines.is_empty());
}

#[test]
fn progress_beyond_a_province_carries_over() {
    // Oracle O5: what is left after an edge counts towards the next one.
    let mut w = world(1);
    w.divisions.remove(&DivisionId(2));
    for id in [3, 4] {
        w.province_control.insert(p(id), tag("AAA"));
    }
    w.templates[0].stats.speed = Some(f("6")); // 1.5 an hour: 20 takes 14 hours, leaving 1
    let mut sim = simulation(w);
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
    sim.run_hours(14);
    assert_eq!(location(&sim, 1), Some(p(2)));
    // 1 + 13 × 1.5 = 20.5: in 3 after 27 hours, not 28.
    sim.run_hours(12);
    assert_eq!(location(&sim, 1), Some(p(2)));
    sim.run_hours(1);
    assert_eq!(location(&sim, 1), Some(p(3)));
}

#[test]
fn taking_most_victory_points_takes_the_state_and_its_factories() {
    // Oracle O9: a state goes to whoever controls more than half of its victory points, and its owner loses its
    // military factories. BBB's state 2: provinces 3 (3 points), 4 (1 point) and 5, with 2 factories.
    let mut w = world(1);
    w.divisions.remove(&DivisionId(2));
    w.divisions.get_mut(&DivisionId(1)).unwrap_or_else(|| panic!("division 1")).location = p(2);
    w.states.insert(StateId(2), StateControl { owner: Some(tag("BBB")), controller: Some(tag("BBB")) });
    w.military_factories.insert(StateId(2), 2);
    let mut r = rules();
    for id in [3, 4, 5] {
        r.territory.state_of.insert(p(id), StateId(2));
    }
    r.territory.provinces.insert(StateId(2), vec![p(3), p(4), p(5)]);
    r.territory.victory_points.insert(p(3), f("3"));
    r.territory.victory_points.insert(p(4), f("1"));
    let mut sim = Simulation::with_rules(w, r);
    for system in slice_systems() {
        sim.add_system(system);
    }
    assert_eq!(sim::production::available_factories(sim.world()).get(&tag("BBB")), Some(&2));
    order(&mut sim, CommandKind::DeclareWar { attacker: tag("AAA"), defender: tag("BBB") });
    sim.run_hours(1);
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(3) });
    sim.run_hours(20);
    assert_eq!(location(&sim, 1), Some(p(3)));
    assert_eq!(sim.world().states[&StateId(2)].controller, Some(tag("AAA")), "3 of 4 points");
    assert_eq!(sim.world().states[&StateId(2)].owner, Some(tag("BBB")), "occupation keeps the owner");
    assert_eq!(sim::production::available_factories(sim.world()).get(&tag("BBB")), None);
}
