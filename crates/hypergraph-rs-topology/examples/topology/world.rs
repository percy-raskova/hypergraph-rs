//! An invented world that changes: clubs and teams of people, joining, leaving, forming and
//! dissolving. Nothing here is random; every number comes from a hash of ids and the era.

use hypergraph_rs_topology::{EdgeFrame, NodeFrame, TopologyFrame};

/// How big the world is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Easy to read: 180 people, 28 groups.
    Small,
    /// For measuring: 2,000 people, 300 groups.
    Large,
}

impl Size {
    pub fn people(self) -> usize {
        match self {
            Size::Small => 180,
            Size::Large => 2_000,
        }
    }

    pub fn groups(self) -> usize {
        match self {
            Size::Small => 28,
            Size::Large => 300,
        }
    }
}

/// The swatches of the palette, by index: groups take them in turn.
pub const SWATCHES: usize = 6;

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A number in `[0, 1)` from three integers.
fn unit(a: u64, b: u64, c: u64) -> f64 {
    let h = mix(mix(mix(a) ^ b.wrapping_mul(0x632b_e59b_d9b4_e019)) ^ c);
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn group_name(g: usize) -> String {
    let kind = ["club", "team", "crew", "guild"][g % 4];
    format!("{kind} {g}")
}

/// The world in era `era`.
pub fn frame(size: Size, era: u64) -> TopologyFrame {
    let people = size.people();
    let groups = size.groups();
    // A few people come and go: the last ones are present in some eras only.
    let present = |i: usize| i < people - people / 12 || unit(i as u64, era / 2, 1) > 0.45;
    // Groups form and dissolve now and then.
    let alive = |g: usize| unit(g as u64, era / 3, 2) > 0.1;

    // Each person belongs to a home group, and some to a second one that shifts with the era.
    let mut members: Vec<Vec<(String, f64)>> = vec![Vec::new(); groups];
    let mut home_of = vec![0usize; people];
    for (i, home) in home_of.iter_mut().enumerate() {
        // Home groups are uneven: low numbers are popular.
        let u = unit(i as u64, 0, 3);
        *home = ((u * u) * groups as f64) as usize % groups;
        if !present(i) {
            continue;
        }
        let id = format!("p{i}");
        let w = 1.0 + 3.0 * unit(i as u64, era / 4, 4);
        members[*home].push((id.clone(), w));
        if unit(i as u64, era / 2, 5) < 0.12 {
            let near = (*home + 1 + (unit(i as u64, era, 6) * 5.0) as usize) % groups;
            if near != *home {
                members[near].push((id, 0.4 + unit(i as u64, era, 7)));
            }
        }
    }

    let nodes = (0..people)
        .filter(|i| present(*i))
        .map(|i| {
            let mut n = NodeFrame::new(format!("p{i}"), (home_of[i] % SWATCHES) as u16);
            let s = unit(i as u64, 0, 8);
            n.size = (0.55 + 2.6 * s * s * s) as f32;
            // A few people run hot each era.
            let g = unit(i as u64, era, 9);
            n.glow = (g * g * g * g) as f32;
            n
        })
        .collect();

    let edges = members
        .into_iter()
        .enumerate()
        .filter(|(g, m)| alive(*g) && m.len() >= 2)
        .map(|(g, m)| EdgeFrame {
            id: group_name(g),
            swatch: (g % SWATCHES) as u16,
            activity: (0.15 + 1.6 * unit(g as u64, era, 10)) as f32,
            members: m,
        })
        .collect();

    TopologyFrame { nodes, edges }
}
