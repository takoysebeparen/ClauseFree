//! Oracle analysis (O11): fits a model of supply flow from one hub to the samples in
//! `oracle/data/o11_hub_samples.tsv` (floating point on purpose: this is analysis, not simulation).
//!
//! Model: the hub gives `START` in its own province; entering the i-th province along a path costs
//! `pen(i, province)`; the supply in a province is `START` minus the cheapest path's total (never below 0).
//!
//!   hubfit [tsv]        fits several penalty forms and prints the residuals of each
//!
//! Needs `HOI4_DIR`.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use data::provinces::ProvinceId;
use sim::Rules;

const START: f64 = 6.70;
const MAX_STEPS: usize = 8;

struct Node {
    terrain: f64,
    infra: f64,
    rail: f64,
    edges: Vec<u32>,
}

struct Sample {
    hub: u32,
    province: u32,
    value: f64,
}

#[derive(Clone, Copy)]
enum Form {
    /// (a + b(i-1)) * (1 - c*infra/5) + t*terrain
    AddTerrain,
    /// (a + b(i-1)) * (1 - c*infra/5) * (1 + t*terrain)
    MulTerrain,
    /// (a + b(i-1)) * (1 - c*infra/5 - r*rail/5) * (1 + t*terrain)
    MulTerrainRail,
    /// base * (1 - c*infra/5) + t * terrain * L(i), L = logistic of the step number from the defines
    AddLogistic,
    /// same with the clamp at 0.25
    AddLogisticMin,
}

fn logistic(i: usize) -> f64 {
    0.9 / (1.0 + (-1.3 * (i as f64 - 2.3)).exp())
}

fn penalty(form: Form, p: &[f64], i: usize, src: &Node, n: &Node) -> f64 {
    let (a, b, c, t, r) = (p[0], p[1], p[2], p[3], p[4]);
    let base = a + b * (i as f64 - 1.0);
    match form {
        Form::AddTerrain => base * (1.0 - c * src.infra / 5.0) + t * n.terrain,
        Form::MulTerrain => base * (1.0 - c * src.infra / 5.0) * (1.0 + t * n.terrain),
        Form::MulTerrainRail => base * (1.0 - c * src.infra / 5.0 - r * n.rail / 5.0) * (1.0 + t * n.terrain),
        Form::AddLogistic => base * (1.0 - c * src.infra / 5.0) + t * n.terrain * logistic(i),
        Form::AddLogisticMin => base * (1.0 - c * src.infra / 5.0) + t * n.terrain * logistic(i).max(0.25),
    }
}

fn reach(form: Form, p: &[f64], nodes: &BTreeMap<u32, Node>, hub: u32) -> BTreeMap<u32, f64> {
    // best[i][node] = cheapest total penalty reaching `node` in exactly i steps.
    let mut best: Vec<BTreeMap<u32, f64>> = vec![BTreeMap::new(); MAX_STEPS + 1];
    best[0].insert(hub, 0.0);
    for i in 1..=MAX_STEPS {
        let prev: Vec<(u32, f64)> = best[i - 1].iter().map(|(k, v)| (*k, *v)).collect();
        for (from, cost) in prev {
            let Some(f) = nodes.get(&from) else { continue };
            for to in &f.edges {
                let Some(n) = nodes.get(to) else { continue };
                let c = cost + penalty(form, p, i, f, n).max(0.0);
                let e = best[i].entry(*to).or_insert(f64::INFINITY);
                if c < *e {
                    *e = c;
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    for layer in &best {
        for (k, v) in layer {
            let e = out.entry(*k).or_insert(f64::INFINITY);
            if *v < *e {
                *e = *v;
            }
        }
    }
    out.into_iter().map(|(k, v)| (k, (START - v).max(0.0))).collect()
}

fn sse(form: Form, p: &[f64], nodes: &BTreeMap<u32, Node>, samples: &[Sample]) -> f64 {
    let mut cache: BTreeMap<u32, BTreeMap<u32, f64>> = BTreeMap::new();
    let mut total = 0.0;
    for s in samples {
        let r = cache.entry(s.hub).or_insert_with(|| reach(form, p, nodes, s.hub));
        let pred = r.get(&s.province).copied().unwrap_or(0.0);
        total += (pred - (s.value + 0.005)).powi(2);
    }
    total
}

fn fit(form: Form, free: &[usize], start: &[f64], nodes: &BTreeMap<u32, Node>, samples: &[Sample]) -> (Vec<f64>, f64) {
    let mut p = start.to_vec();
    let mut best = sse(form, &p, nodes, samples);
    let mut step = 0.25;
    while step > 1e-4 {
        let mut improved = false;
        for &k in free {
            for dir in [-1.0, 1.0] {
                let mut q = p.clone();
                q[k] += dir * step;
                let e = sse(form, &q, nodes, samples);
                if e < best - 1e-12 {
                    best = e;
                    p = q;
                    improved = true;
                }
            }
        }
        if !improved {
            step *= 0.5;
        }
    }
    (p, best)
}

fn main() -> ExitCode {
    let Ok(dir) = std::env::var("HOI4_DIR") else {
        eprintln!("set HOI4_DIR to the game directory");
        return ExitCode::FAILURE;
    };
    let tsv = std::env::args().nth(1).unwrap_or_else(|| "oracle/data/o11_hub_samples.tsv".to_string());
    let vfs = vfs::Vfs::new(vfs::discover_game_layers(Path::new(&dir)));
    let (db, _report) = data::Database::load(&vfs, &data::LoadOptions::default());
    let map = match map::load_province_map(&vfs, &db.provinces) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("province map: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (rules, _report) = Rules::from_game(&db, &map, None);
    let mut infra_of: BTreeMap<ProvinceId, f64> = BTreeMap::new();
    for st in db.states.by_id.values() {
        let infra = st.history.buildings.state.iter().find(|b| b.building == "infrastructure").map_or(0, |b| b.level);
        for p in &st.provinces {
            infra_of.insert(*p, infra as f64);
        }
    }
    let mut rail_of: BTreeMap<ProvinceId, f64> = BTreeMap::new();
    for r in &db.supply.railways {
        for p in &r.provinces {
            let e = rail_of.entry(*p).or_insert(0.0);
            *e = e.max(f64::from(r.level));
        }
    }
    let mut nodes: BTreeMap<u32, Node> = BTreeMap::new();
    for (id, n) in &rules.network.nodes {
        let terrain_name = db.provinces.by_id.get(id).map(|d| d.terrain.as_str()).unwrap_or("");
        let terrain = db
            .terrain
            .get(terrain_name)
            .and_then(|c| c.supply_flow_penalty_factor)
            .map_or(0.0, |f| f.raw() as f64 / 1e5);
        nodes.insert(
            id.0,
            Node {
                terrain,
                infra: infra_of.get(id).copied().unwrap_or(0.0),
                rail: rail_of.get(id).copied().unwrap_or(0.0),
                edges: n.edges.iter().map(|e| e.to.0).collect(),
            },
        );
    }
    let Ok(text) = std::fs::read_to_string(&tsv) else {
        eprintln!("cannot read {tsv}");
        return ExitCode::FAILURE;
    };
    let mut samples = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("hub\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 8 {
            continue;
        }
        let (Ok(hub), Ok(province), Ok(value)) =
            (f[1].parse::<u32>(), f[2].trim_end_matches('*').parse::<u32>(), f[7].parse::<f64>())
        else {
            continue;
        };
        samples.push(Sample { hub, province, value });
    }
    println!("{} samples", samples.len());
    let forms: [(&str, Form, Vec<usize>); 5] = [
        ("add logistic", Form::AddLogistic, vec![0, 1, 2, 3]),
        ("add logistic min", Form::AddLogisticMin, vec![0, 1, 2, 3]),
        ("add terrain", Form::AddTerrain, vec![0, 1, 2, 3]),
        ("mul terrain", Form::MulTerrain, vec![0, 1, 2, 3]),
        ("mul terrain + rail", Form::MulTerrainRail, vec![0, 1, 2, 3, 4]),
    ];
    for (name, form, free) in forms {
        let (p, e) = fit(form, &free, &[0.5, 1.2, 0.3, 1.0, 0.0], &nodes, &samples);
        println!(
            "\n{name}: sse {e:.4} a={:.3} b={:.3} infra={:.3} terrain={:.3} rail={:.3}",
            p[0], p[1], p[2], p[3], p[4]
        );
        let mut cache: BTreeMap<u32, BTreeMap<u32, f64>> = BTreeMap::new();
        for s in &samples {
            let r = cache.entry(s.hub).or_insert_with(|| reach(form, &p, &nodes, s.hub));
            let pred = r.get(&s.province).copied().unwrap_or(0.0);
            let n = nodes.get(&s.province);
            println!(
                "  hub {} prov {:>5} obs {:.2} pred {:.2} diff {:+.2}  infra {} rail {} terr {:+.2}",
                s.hub,
                s.province,
                s.value,
                pred,
                pred - s.value,
                n.map_or(0.0, |n| n.infra),
                n.map_or(0.0, |n| n.rail),
                n.map_or(0.0, |n| n.terrain)
            );
        }
    }
    println!("\nfixed values from the defines (a 0.5, b 1.2, infra 0.3):");
    for (name, form, t) in [
        ("add terrain x0", Form::AddTerrain, 0.0),
        ("add terrain x1", Form::AddTerrain, 1.0),
        ("mul terrain x1", Form::MulTerrain, 1.0),
    ] {
        let p = [0.5, 1.2, 0.3, t, 0.0];
        println!("  {name}: sse {:.4}", sse(form, &p, &nodes, &samples));
    }
    ExitCode::SUCCESS
}
