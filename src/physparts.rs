//! Physics parts in people's terms: picking a rigid body under the cursor (a ray against its
//! live shape), friendly names ("Hair L" for 左髪), chains of parts (a twin-tail, a skirt
//! panel) found by following the joints from the parts that follow bones, simple "feel"
//! changes (stiffness, bounce, weight, drag) worked out from the model's own values, and
//! names for the collision groups.

use crate::model::{Joint, ModelData, RigidBody, RigidMode, Shape};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// ── Ray tests ─────────────────────────────────────────────────────────────────────────────

/// Nearest hit distance of a ray (origin, unit direction) with a sphere.
fn ray_sphere(o: Vec3, d: Vec3, c: Vec3, r: f32) -> Option<f32> {
    let m = o - c;
    let b = m.dot(d);
    let cc = m.dot(m) - r * r;
    if cc > 0.0 && b > 0.0 {
        return None;
    }
    let disc = b * b - cc;
    if disc < 0.0 {
        return None;
    }
    Some((-b - disc.sqrt()).max(0.0))
}

/// Ray against a shape placed by `t` (shape space → world). Box sizes are half extents,
/// capsules are (radius, height) along Y, spheres use x as the radius.
pub fn ray_shape(o: Vec3, d: Vec3, t: &Mat4, shape: Shape, size: Vec3) -> Option<f32> {
    let inv = t.inverse();
    let lo = inv.transform_point3(o);
    let ld = inv.transform_vector3(d);
    let scale = ld.length();
    if scale < 1e-9 {
        return None;
    }
    let ld = ld / scale;
    let hit = match shape {
        Shape::Sphere => ray_sphere(lo, ld, Vec3::ZERO, size.x.max(0.01)),
        Shape::Box => {
            let h = size.abs().max(Vec3::splat(0.01));
            let (mut tmin, mut tmax) = (0.0f32, f32::INFINITY);
            for k in 0..3 {
                if ld[k].abs() < 1e-9 {
                    if lo[k].abs() > h[k] {
                        return None;
                    }
                } else {
                    let (a, b) = ((-h[k] - lo[k]) / ld[k], (h[k] - lo[k]) / ld[k]);
                    tmin = tmin.max(a.min(b));
                    tmax = tmax.min(a.max(b));
                    if tmin > tmax {
                        return None;
                    }
                }
            }
            Some(tmin)
        }
        Shape::Capsule => {
            let (r, hh) = (size.x.max(0.01), size.y.max(0.0) * 0.5);
            // the cylinder part (infinite along Y, then clipped), then the two caps
            let mut best: Option<f32> = None;
            let (a, b, c) = (ld.x * ld.x + ld.z * ld.z, lo.x * ld.x + lo.z * ld.z, lo.x * lo.x + lo.z * lo.z - r * r);
            if a > 1e-9 {
                let disc = b * b - a * c;
                if disc >= 0.0 {
                    let tt = ((-b - disc.sqrt()) / a).max(0.0);
                    let y = lo.y + ld.y * tt;
                    if y.abs() <= hh && (c <= 0.0 || (-b - disc.sqrt()) >= 0.0) {
                        best = Some(tt);
                    }
                }
            }
            for cy in [hh, -hh] {
                if let Some(tt) = ray_sphere(lo, ld, Vec3::new(0.0, cy, 0.0), r) {
                    best = Some(best.map_or(tt, |x: f32| x.min(tt)));
                }
            }
            best
        }
    }?;
    // back to world distance
    Some(hit / scale)
}

// ── Friendly names ────────────────────────────────────────────────────────────────────────

/// Japanese words in part names and what to call them (longest first). `true` = a side or
/// direction (goes after the noun: "Hair L", "Skirt front").
const WORDS: &[(&str, &str, bool)] = &[
    ("後ろ髪", "Back hair", false),
    ("前髪", "Bangs", false),
    ("横髪", "Side hair", false),
    ("後髪", "Back hair", false),
    ("おっぱい", "Chest", false),
    ("スカート", "Skirt", false),
    ("ネクタイ", "Tie", false),
    ("リボン", "Ribbon", false),
    ("上半身", "Upper body", false),
    ("下半身", "Lower body", false),
    ("尻尾", "Tail", false),
    ("帽子", "Hat", false),
    ("後ろ", "back", true),
    ("髪", "Hair", false),
    ("胸", "Chest", false),
    ("乳", "Chest", false),
    ("袖", "Sleeve", false),
    ("耳", "Ear", false),
    ("裾", "Hem", false),
    ("紐", "String", false),
    ("頭", "Head", false),
    ("腕", "Arm", false),
    ("足", "Leg", false),
    ("脚", "Leg", false),
    ("左", "L", true),
    ("右", "R", true),
    ("前", "front", true),
    ("後", "back", true),
];

/// Does the name hold any word we know?
pub fn has_known_word(name: &str) -> bool {
    WORDS.iter().any(|(w, ..)| name.contains(w))
}

/// "左髪" → "Hair L", "スカート前" → "Skirt front"; unknown text stays as it is.
pub fn friendly(name: &str) -> String {
    friendly_with(name, WORDS)
}

/// Body words for bone names (checked with the part words above, longest first).
const BODY_WORDS: &[(&str, &str, bool)] = &[
    ("全ての親", "Root", false),
    ("センター", "Center", false),
    ("グルーブ", "Groove", false),
    ("つま先", "Toe", false),
    ("手首", "Wrist", false),
    ("足首", "Ankle", false),
    ("親指", "Thumb", false),
    ("人指", "Index", false),
    ("人差指", "Index", false),
    ("中指", "Middle", false),
    ("薬指", "Ring", false),
    ("小指", "Little", false),
    ("両目", "Eyes", false),
    ("ひじ", "Elbow", false),
    ("ひざ", "Knee", false),
    ("手", "Hand", false),
    ("肩", "Shoulder", false),
    ("首", "Neck", false),
    ("目", "Eye", false),
    ("腰", "Waist", false),
    ("捩", "Twist", false),
    ("先", "Tip", false),
];

/// A bone's friendly name: "右手首" → "Wrist R", "左足ＩＫ" → "Leg IK L"; unknown words stay.
pub fn friendly_bone(name: &str) -> String {
    let mut words: Vec<(&str, &str, bool)> = BODY_WORDS.iter().chain(WORDS.iter()).copied().collect();
    // longest first, so 手首 wins over 手 and 首
    words.sort_by_key(|w| std::cmp::Reverse(w.0.chars().count()));
    // full-width letters and digits as plain ones ("ＩＫ" → "IK", "１" → "1")
    let plain: String = name.chars().map(|c| if ('\u{FF01}'..='\u{FF5E}').contains(&c) { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c }).collect();
    friendly_with(&plain, &words)
}

fn friendly_with(name: &str, words: &[(&str, &str, bool)]) -> String {
    let mut nouns: Vec<String> = Vec::new();
    let mut sides: Vec<&str> = Vec::new();
    let mut unknown = String::new();
    let mut rest = name.trim();
    while !rest.is_empty() {
        if let Some((w, en, side)) = words.iter().find(|(w, ..)| rest.starts_with(w)) {
            if !unknown.trim().is_empty() {
                nouns.push(unknown.trim().to_string());
            }
            unknown.clear();
            if *side {
                if !sides.contains(en) {
                    sides.push(en);
                }
            } else if !nouns.iter().any(|n| n == en) {
                nouns.push(en.to_string());
            }
            rest = &rest[w.len()..];
        } else {
            let c = rest.chars().next().unwrap();
            unknown.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !unknown.trim().is_empty() {
        nouns.push(unknown.trim().to_string());
    }
    let mut out = nouns.join(" ");
    for s in sides {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(s);
    }
    if out.is_empty() {
        name.to_string()
    } else {
        out
    }
}

/// A name without its numbers and separators at the end ("左髪6" → "左髪", "q_0_3" → "q").
pub fn stem(name: &str) -> String {
    name.trim_end_matches(|c: char| c.is_ascii_digit() || "_-.・ 　０１２３４５６７８９".contains(c)).to_string()
}

/// The shared beginning of several names (whole characters).
fn common_prefix(names: &[&str]) -> String {
    let Some(first) = names.first() else { return String::new() };
    let mut n = first.chars().count();
    for s in &names[1..] {
        n = n.min(first.chars().zip(s.chars()).take_while(|(a, b)| a == b).count());
    }
    first.chars().take(n).collect()
}

// ── Chains ────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Category {
    Hair,
    Skirt,
    Chest,
    Accessories,
    Other,
    Body,
}

impl Category {
    pub const ALL: [Category; 6] = [Category::Body, Category::Hair, Category::Skirt, Category::Chest, Category::Accessories, Category::Other];
    pub fn label(self) -> &'static str {
        match self {
            Category::Body => "Body",
            Category::Hair => "Hair",
            Category::Skirt => "Skirt",
            Category::Chest => "Chest",
            Category::Accessories => "Accessories",
            Category::Other => "Other",
        }
    }
    fn of(name: &str) -> Category {
        let has = |ws: &[&str]| ws.iter().any(|w| name.contains(w));
        if has(&["髪", "hair", "Hair", "ponytail", "tail_hair"]) {
            Category::Hair
        } else if has(&["スカート", "裾", "skirt", "Skirt"]) {
            Category::Skirt
        } else if has(&["胸", "おっぱい", "乳", "breast", "Breast", "bust"]) {
            Category::Chest
        } else if has(&["リボン", "ネクタイ", "帽子", "紐", "袖", "耳", "尻尾", "ribbon", "Ribbon", "tie", "hat", "sleeve", "ear", "tail", "string"]) {
            Category::Accessories
        } else {
            Category::Other
        }
    }
}

/// One run of parts from the root to the tip.
#[derive(Clone, Debug)]
pub struct SubChain {
    /// Rigid bodies, root first.
    pub parts: Vec<usize>,
}

/// Parts that move together: one strand (a twin-tail) or a group of strands joined sideways
/// (a skirt with its panels).
#[derive(Clone, Debug)]
pub struct Chain {
    pub name: String,
    /// The original word it was named from (shown dim).
    pub original: String,
    pub category: Category,
    pub subs: Vec<SubChain>,
}

impl Chain {
    pub fn parts(&self) -> Vec<usize> {
        self.subs.iter().flat_map(|s| s.parts.iter().copied()).collect()
    }
}

/// Every chain of a model, plus the parts that follow bones (the body's collision shapes).
#[derive(Clone, Debug, Default)]
pub struct Chains {
    pub chains: Vec<Chain>,
    pub body: Vec<usize>,
    /// For each rigid body: (chain, sub-chain, position from the root), when in a chain.
    pub place: Vec<Option<(usize, usize, usize)>>,
}

/// The name a part is known by: its own if it says something, else its bone's.
fn naming_source(d: &ModelData, i: usize) -> String {
    let rb = &d.rigid_bodies[i];
    if has_known_word(&rb.name) || rb.bone < 0 {
        return rb.name.clone();
    }
    match d.bones.get(rb.bone as usize) {
        Some(b) if has_known_word(&b.name) => b.name.clone(),
        _ => rb.name.clone(),
    }
}

impl Chains {
    pub fn build(d: &ModelData) -> Chains {
        let n = d.rigid_bodies.len();
        let moving = |i: usize| d.rigid_bodies[i].mode != RigidMode::FollowBone;
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for j in &d.joints {
            let (a, b) = (j.a, j.b);
            if a >= 0 && b >= 0 && (a as usize) < n && (b as usize) < n && a != b {
                adj[a as usize].push(b as usize);
                adj[b as usize].push(a as usize);
            }
        }
        let mut comp = vec![usize::MAX; n];
        let mut out = Chains { place: vec![None; n], ..Default::default() };
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for s in 0..n {
            if !moving(s) || comp[s] != usize::MAX {
                continue;
            }
            let id = groups.len();
            let mut q = VecDeque::from([s]);
            comp[s] = id;
            let mut members = Vec::new();
            while let Some(x) = q.pop_front() {
                members.push(x);
                for &y in &adj[x] {
                    if moving(y) && comp[y] == usize::MAX {
                        comp[y] = id;
                        q.push_back(y);
                    }
                }
            }
            members.sort();
            groups.push(members);
        }
        for members in groups {
            // roots: parts joined to a part that follows a bone (else the first one)
            let set: BTreeSet<usize> = members.iter().copied().collect();
            let mut roots: Vec<usize> = members.iter().copied().filter(|&x| adj[x].iter().any(|&y| !moving(y))).collect();
            if roots.is_empty() {
                roots.push(members[0]);
            }
            // every part goes with its nearest root (several roots = sub-chains side by side)
            let mut owner: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
            let mut q = VecDeque::new();
            for (k, &r) in roots.iter().enumerate() {
                owner.insert(r, (k, 0));
                q.push_back(r);
            }
            while let Some(x) = q.pop_front() {
                let (k, depth) = owner[&x];
                for &y in &adj[x] {
                    if set.contains(&y) && !owner.contains_key(&y) {
                        owner.insert(y, (k, depth + 1));
                        q.push_back(y);
                    }
                }
            }
            let mut subs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); roots.len()];
            for (&x, &(k, depth)) in &owner {
                subs[k].push((depth, x));
            }
            let subs: Vec<SubChain> = subs
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(|mut s| {
                    s.sort();
                    SubChain { parts: s.into_iter().map(|(_, x)| x).collect() }
                })
                .collect();
            let names: Vec<String> = members.iter().map(|&i| stem(&naming_source(d, i))).collect();
            let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            let mut original = stem(&common_prefix(&refs));
            if original.is_empty() {
                original = names[0].clone();
            }
            let category = Category::of(&original);
            let ci = out.chains.len();
            for (si, s) in subs.iter().enumerate() {
                for (pos, &x) in s.parts.iter().enumerate() {
                    out.place[x] = Some((ci, si, pos));
                }
            }
            out.chains.push(Chain { name: friendly(&original), original, category, subs });
        }
        out.body = (0..n).filter(|&i| !moving(i)).collect();
        // the same name twice: number them
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for c in &out.chains {
            *seen.entry(c.name.clone()).or_default() += 1;
        }
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for c in &mut out.chains {
            if seen[&c.name] > 1 {
                let k = count.entry(c.name.clone()).or_default();
                *k += 1;
                c.name = format!("{} {}", c.name, k);
            }
        }
        out
    }

    /// "Hair L · 6 (左髪6)" for a part in a chain, "Body · 上半身" for the rest.
    pub fn part_label(&self, d: &ModelData, i: usize) -> String {
        let orig = d.rigid_bodies.get(i).map(|r| r.name.as_str()).unwrap_or("");
        match self.place.get(i).copied().flatten() {
            Some((c, s, pos)) => {
                let ch = &self.chains[c];
                if ch.subs.len() > 1 {
                    format!("{} · {}.{} ({orig})", ch.name, s + 1, pos + 1)
                } else {
                    format!("{} · {} ({orig})", ch.name, pos + 1)
                }
            }
            None => format!("Body · {} ({orig})", friendly(&stem(orig))),
        }
    }

    /// Category of any part (body parts → Body).
    pub fn category_of(&self, i: usize) -> Category {
        match self.place.get(i).copied().flatten() {
            Some((c, ..)) => self.chains[c].category,
            None => Category::Body,
        }
    }

    /// Where a part sits from its chain's root: 0 at the root, 1 at the tip.
    pub fn root_to_tip(&self, i: usize) -> f32 {
        match self.place.get(i).copied().flatten() {
            Some((c, s, pos)) => {
                let n = self.chains[c].subs[s].parts.len();
                if n <= 1 {
                    0.0
                } else {
                    pos as f32 / (n - 1) as f32
                }
            }
            None => 0.0,
        }
    }
}

/// A name for each of the 16 collision groups after what's mostly in it ("Group 7" when it's
/// empty or mixed with nothing standing out).
pub fn group_names(d: &ModelData, ch: &Chains) -> Vec<String> {
    let mut names: Vec<String> = (0..16).map(|g| format!("Group {}", g + 1)).collect();
    let mut counts: Vec<BTreeMap<Category, usize>> = vec![BTreeMap::new(); 16];
    for (i, rb) in d.rigid_bodies.iter().enumerate() {
        *counts[(rb.group as usize).min(15)].entry(ch.category_of(i)).or_default() += 1;
    }
    for g in 0..16 {
        if let Some((cat, _)) = counts[g].iter().max_by_key(|(c, n)| (**n, std::cmp::Reverse(**c))) {
            names[g] = cat.label().to_string();
        }
    }
    // the same name twice: number them (counted on the names before numbering)
    let base = names.clone();
    for g in 0..16 {
        let same: Vec<usize> = (0..16).filter(|&k| base[k] == base[g] && !counts[k].is_empty()).collect();
        if same.len() > 1 && !counts[g].is_empty() {
            let k = same.iter().position(|&x| x == g).unwrap() + 1;
            names[g] = format!("{} {k}", base[g]);
        }
    }
    names
}

/// Groups that have any part in them.
pub fn used_groups(d: &ModelData) -> Vec<usize> {
    let mut v: Vec<usize> = d.rigid_bodies.iter().map(|r| (r.group as usize).min(15)).collect();
    v.sort();
    v.dedup();
    v
}

// ── Feel ──────────────────────────────────────────────────────────────────────────────────

/// Which end of a chain a feel change is strongest at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Fade {
    /// The same everywhere.
    #[default]
    Even,
    /// Strongest at the root, fading to the tip.
    RootToTip,
    /// Strongest at the tip.
    TipToRoot,
}

/// Simple changes relative to the model's own values (0 = as the model made it), each −1…1.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Feel {
    pub stiffness: f32,
    pub bounce: f32,
    pub weight: f32,
    pub drag: f32,
    #[serde(default)]
    pub fade: Fade,
}

impl Feel {
    pub fn is_zero(&self) -> bool {
        self.stiffness == 0.0 && self.bounce == 0.0 && self.weight == 0.0 && self.drag == 0.0
    }
    /// How strongly the change applies at a place along the chain (0 root … 1 tip).
    pub fn weight_at(&self, along: f32) -> f32 {
        match self.fade {
            Fade::Even => 1.0,
            Fade::RootToTip => 1.0 - 0.85 * along,
            Fade::TipToRoot => 0.15 + 0.85 * along,
        }
    }
}

/// Ready-made feels for a chain.
pub const FEEL_PRESETS: [(&str, &str, Feel); 6] = [
    ("Soft hair", "Light, loose and swingy, calmer at the tips", Feel { stiffness: -0.4, bounce: 0.3, weight: -0.2, drag: 0.0, fade: Fade::RootToTip }),
    ("Heavy hair", "Swings slowly and settles quickly", Feel { stiffness: 0.2, bounce: -0.3, weight: 0.5, drag: 0.2, fade: Fade::Even }),
    ("Light skirt", "Flutters easily", Feel { stiffness: -0.3, bounce: 0.2, weight: -0.4, drag: 0.2, fade: Fade::TipToRoot }),
    ("Heavy skirt", "Hangs and swings less", Feel { stiffness: 0.2, bounce: -0.4, weight: 0.6, drag: 0.1, fade: Fade::Even }),
    ("Stiff accessory", "Keeps its shape, barely moves", Feel { stiffness: 0.8, bounce: -0.5, weight: 0.0, drag: 0.0, fade: Fade::Even }),
    ("Jiggly", "Bouncy and lively", Feel { stiffness: -0.2, bounce: 0.7, weight: -0.1, drag: -0.3, fade: Fade::Even }),
];

fn damp_toward(base: f32, k: f32, up: bool) -> f32 {
    // more damping: closer to 1; less: closer to 0 (2× / ½ of the distance per full step)
    let f = 2f32.powf(k * 2.0);
    let v = if up { 1.0 - (1.0 - base) / f } else { base / f };
    v.clamp(0.0, 0.999)
}

/// A rigid body with a feel applied at strength `w` (from the model's own values).
pub fn feel_body(base: &RigidBody, feel: &Feel, w: f32) -> RigidBody {
    let mut rb = base.clone();
    if feel.weight != 0.0 {
        rb.mass = (base.mass * 4f32.powf(feel.weight * w)).max(0.001);
    }
    if feel.bounce != 0.0 {
        // bouncy = less turn damping, calm = more
        rb.angular_damping = if feel.bounce > 0.0 { damp_toward(base.angular_damping, feel.bounce * w, false) } else { damp_toward(base.angular_damping, -feel.bounce * w, true) };
    }
    if feel.drag != 0.0 {
        // floaty = more move damping
        rb.linear_damping = if feel.drag > 0.0 { damp_toward(base.linear_damping, feel.drag * w, true) } else { damp_toward(base.linear_damping, -feel.drag * w, false) };
    }
    rb
}

/// A joint with a stiffness feel applied at strength `w`: springs stronger and turn limits
/// narrower when stiffer (and the reverse).
pub fn feel_joint(base: &Joint, feel: &Feel, w: f32) -> Joint {
    let mut j = base.clone();
    if feel.stiffness != 0.0 {
        let s = feel.stiffness * w;
        j.spring_ang = base.spring_ang * 4f32.powf(s);
        j.spring_lin = base.spring_lin * 4f32.powf(s);
        // limits only narrow or widen where the axis isn't locked or free
        let k = 2f32.powf(-s);
        for a in 0..3 {
            if base.ang_min[a] < base.ang_max[a] {
                j.ang_min[a] = base.ang_min[a] * k;
                j.ang_max[a] = base.ang_max[a] * k;
            }
        }
    }
    j
}

/// The bodies and joints a feel changes for the given parts: (body index, new body) and
/// (joint index, new joint), all from the model's own values (`base`). A joint goes with the
/// part on its child side (`b`), else its `a` side.
pub fn apply_feel(base: (&[RigidBody], &[Joint]), ch: &Chains, parts: &BTreeSet<usize>, feel: &Feel) -> (Vec<(usize, RigidBody)>, Vec<(usize, Joint)>) {
    let mut bodies = Vec::new();
    for &i in parts {
        let Some(b) = base.0.get(i) else { continue };
        let w = feel.weight_at(ch.root_to_tip(i));
        bodies.push((i, if feel.is_zero() { b.clone() } else { feel_body(b, feel, w) }));
    }
    let mut joints = Vec::new();
    for (k, j) in base.1.iter().enumerate() {
        let owner = [j.b, j.a].into_iter().filter(|&x| x >= 0).map(|x| x as usize).find(|x| parts.contains(x));
        if let Some(i) = owner {
            let w = feel.weight_at(ch.root_to_tip(i));
            joints.push((k, if feel.stiffness == 0.0 { j.clone() } else { feel_joint(j, feel, w) }));
        }
    }
    (bodies, joints)
}

/// The key a feel is stored under: the parts it applies to.
pub fn feel_key(parts: &BTreeSet<usize>) -> String {
    parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(friendly("左髪"), "Hair L");
        assert_eq!(friendly("スカート前"), "Skirt front");
        assert_eq!(friendly("右袖"), "Sleeve R");
        assert_eq!(friendly("前髪"), "Bangs");
        assert_eq!(friendly("アホ毛"), "アホ毛");
        assert_eq!(stem("左髪6"), "左髪");
        assert_eq!(stem("スカート前2_3"), "スカート前");
    }

    #[test]
    fn rays() {
        let t = Mat4::from_translation(Vec3::new(0.0, 0.0, -10.0));
        let d = Vec3::new(0.0, 0.0, -1.0);
        let s = ray_shape(Vec3::ZERO, d, &t, Shape::Sphere, Vec3::splat(1.0)).unwrap();
        assert!((s - 9.0).abs() < 1e-4);
        let b = ray_shape(Vec3::ZERO, d, &t, Shape::Box, Vec3::splat(2.0)).unwrap();
        assert!((b - 8.0).abs() < 1e-4);
        let c = ray_shape(Vec3::ZERO, d, &t, Shape::Capsule, Vec3::new(1.0, 4.0, 0.0)).unwrap();
        assert!((c - 9.0).abs() < 1e-4);
        assert!(ray_shape(Vec3::new(5.0, 0.0, 0.0), d, &t, Shape::Sphere, Vec3::splat(1.0)).is_none());
    }

    #[test]
    fn feel_zero_is_exact() {
        let rb = RigidBody { name: "x".into(), bone: 0, group: 0, mask: 0xffff, shape: Shape::Sphere, size: Vec3::ONE, position: Vec3::ZERO, rotation: Vec3::ZERO, mass: 1.3, linear_damping: 0.37, angular_damping: 0.61, restitution: 0.0, friction: 0.5, mode: RigidMode::Physics };
        let f = Feel { stiffness: 0.5, bounce: 0.4, weight: 0.3, drag: 0.2, fade: Fade::Even };
        let changed = feel_body(&rb, &f, 1.0);
        assert!(changed != rb);
        assert_eq!(feel_body(&rb, &Feel::default(), 1.0), rb);
    }
}

// ── Selection ─────────────────────────────────────────────────────────────────────────────

/// Physics parts picked in the view or the list (several at once), and the one under the
/// cursor.
#[derive(Clone, Debug, Default)]
pub struct PhysPick {
    pub model: u64,
    pub bodies: BTreeSet<usize>,
    pub joints: BTreeSet<usize>,
    /// (is joint, index) under the cursor.
    pub hover: Option<(bool, usize)>,
    /// The list should bring the picked part into sight.
    pub scroll: bool,
}

impl PhysPick {
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.joints.is_empty()
    }
    pub fn has(&self, joint: bool, i: usize) -> bool {
        if joint {
            self.joints.contains(&i)
        } else {
            self.bodies.contains(&i)
        }
    }
}

/// A key that changes when the chains would (part types and joints).
pub fn chains_key(d: &ModelData) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |x: u64| {
        h ^= x;
        h = h.wrapping_mul(0x100_0000_01b3);
    };
    for rb in &d.rigid_bodies {
        mix(rb.mode as u64);
    }
    for j in &d.joints {
        mix(j.a as u64);
        mix(j.b as u64 ^ 0xffff);
    }
    mix(d.rigid_bodies.len() as u64);
    h
}

/// "Fix clipping": the parts collide with the body groups (and those with them) and grow 8 %.
/// None when the model has no body collision group.
pub fn fix_clipping_changes(d: &ModelData, ch: &Chains, parts: &[usize]) -> Option<Vec<(usize, RigidBody)>> {
    let names = group_names(d, ch);
    let body_groups: Vec<usize> = used_groups(d).into_iter().filter(|&g| names[g].starts_with("Body")).collect();
    if body_groups.is_empty() {
        return None;
    }
    let body_mask: u16 = body_groups.iter().fold(0, |m, &g| m | (1 << g));
    let own_mask: u16 = parts.iter().fold(0, |m, &i| m | (1 << d.rigid_bodies[i].group.min(15)));
    let mut changes = Vec::new();
    for &i in parts {
        let mut b = d.rigid_bodies[i].clone();
        b.mask |= body_mask;
        b.size *= 1.08;
        changes.push((i, b));
    }
    for (i, rb) in d.rigid_bodies.iter().enumerate() {
        if body_groups.contains(&(rb.group as usize)) && rb.mask & own_mask != own_mask && !parts.contains(&i) {
            let mut b = rb.clone();
            b.mask |= own_mask;
            changes.push((i, b));
        }
    }
    Some(changes)
}
