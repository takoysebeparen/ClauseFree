//! The playable slice on a small synthetic map: wars, move orders, battles opened by moves, retreats, occupation.
//! These check that the systems do what `docs/CANON.md` ("Land movement", "Battles in the world") says we intend;
//! they are not proof of canon.

use common::Fixed;
use data::Tag;
use data::provinces::ProvinceId;
use sim::army::{Division, DivisionId, Template, TemplateId};
use sim::command::{Outcome, Rejection};
use sim::division::DivisionStats;
use sim::land_combat::{CombatRules, Guesses};
use sim::movement::{Edge, MovementRules, Network, Node};
use sim::time::GameTime;
use sim::{Command, CommandKind, Issuer, Rules, Simulation, World, slice_systems};

fn f(s: &str) -> Fixed {
    Fixed::parse(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
}

fn tag(s: &str) -> Tag {
    Tag::parse(s).unwrap_or_else(|| panic!("tag {s}"))
}

fn p(id: u32) -> ProvinceId {
    ProvinceId(id)
}

/// The numbers of the base game's defines (read 2026-12-07), except a map scale of 4 km per pixel so that a 4 km/h
/// division covers one pixel an hour.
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
        km_per_pixel: f("4"),
        infrastructure_impact: f("-0.05"),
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
    Rules { combat: Some(combat), guesses: Guesses::best_fit(), movement: Some(movement), network }
}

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
fn infrastructure_below_maximum_slows_the_entry() {
    let mut rules = rules();
    if let Some(n) = rules.network.nodes.get_mut(&p(2)) {
        n.infrastructure_gap = 4; // -20%: 0.8 pixels an hour, 25 hours for 20 pixels
    }
    let mut sim = Simulation::with_rules(world(1), rules);
    for system in slice_systems() {
        sim.add_system(system);
    }
    order(&mut sim, CommandKind::Move { division: DivisionId(1), target: p(2) });
    sim.run_hours(24);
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
