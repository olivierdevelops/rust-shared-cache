use crate::domain::{
    AlignedCrate, AlignmentReport, Difference, ExplainedEntry, Root, VariantReport,
};
use crate::features::explain::compare_variants::unit_reports;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A variant: (unit label, 1-based variant index).
type VariantId = (String, u32);

/// Where a non-reference variant's duplication comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Cause {
    /// It differs in something of its own.
    Root,
    /// It differs only because these root crates did.
    Follows(BTreeSet<String>),
}

// vhco:usecase explain.plan_alignment(entries: Vec<ExplainedEntry>, min_variants: u32) -> AlignmentReport
// vhco:label Rank what to unify and trace root causes
// vhco:about Lists every crate stored in several variants by the bytes its extra variants hold, and traces variants that differ only in their dependencies back to the dependency variant that caused them, so one feature difference deep in the graph is reported once, as the root, rather than as a dozen unrelated duplicates (PROP-2026-0006 R18).
// vhco:example entries=[…] min_variants=2 => {"roots":[{"crate":"bitflags","fields":["features"],…}],"crates":[…],"total_reclaimable_bytes":…}
pub fn plan_alignment(entries: &[ExplainedEntry], min_variants: u32) -> AlignmentReport {
    // Units, not crate names: coexisting versions and different packages'
    // build scripts are never variants of each other (R19). Keyed by label.
    let all: Vec<&ExplainedEntry> = entries.iter().collect();
    let reports: BTreeMap<String, VariantReport> = unit_reports(&all)
        .into_iter()
        .map(|report| (report.label.clone(), report))
        .collect();

    // Output digest prefix -> the variant whose entry produced that file.
    let mut produced_by: HashMap<&str, VariantId> = HashMap::new();
    for (name, report) in &reports {
        for variant in &report.variants {
            for key in &variant.keys {
                if let Some(entry) = entries.iter().find(|entry| &entry.key == key) {
                    for digest in &entry.output_digests {
                        produced_by.insert(digest.as_str(), (name.clone(), variant.index));
                    }
                }
            }
        }
    }

    // vhco:todo attribute-extern-only-variants -- a non-reference variant whose only differing field is externs follows the variants of the dependencies whose digests changed: the digest is looked up in every entry's output digests; a match on a non-reference variant of a multi-variant crate follows that variant's attribution transitively (R18)
    let mut resolver = Resolver {
        reports: &reports,
        produced_by: &produced_by,
        causes: HashMap::new(),
        stack: Vec::new(),
        cyclic: BTreeSet::new(),
    };
    for (name, report) in &reports {
        if report.variants.len() < 2 {
            continue;
        }
        for variant in report.variants.iter().skip(1) {
            resolver.resolve(&(name.clone(), variant.index));
        }
    }
    let causes = resolver.causes;

    // vhco:todo rank-multi-variant-crates -- for every unit with at least min_variants variants, reclaimable bytes are those of all non-reference variants; units sort by reclaimable desc, then label
    let mut crates = Vec::new();
    let mut root_variants: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for (name, report) in &reports {
        if report.variants.len() < (min_variants.max(2) as usize) {
            continue;
        }
        let extra = &report.variants[1..];
        let mut fields: BTreeSet<String> = BTreeSet::new();
        let mut follows: BTreeSet<String> = BTreeSet::new();
        let mut is_root = false;
        for variant in extra {
            fields.extend(variant.differs.iter().map(|d| d.field.clone()));
            match causes.get(&(name.clone(), variant.index)) {
                Some(Cause::Follows(roots)) => follows.extend(roots.iter().cloned()),
                _ => {
                    is_root = true;
                    root_variants
                        .entry(name.clone())
                        .or_default()
                        .push(variant.index);
                }
            }
        }
        crates.push(AlignedCrate {
            crate_name: name.clone(),
            variants: report.variants.len() as u32,
            reclaimable_bytes: extra.iter().map(|v| v.allocated_bytes).sum(),
            fields: fields.into_iter().collect(),
            follows_from: if is_root {
                Vec::new()
            } else {
                follows.into_iter().collect()
            },
        });
    }
    crates.sort_by(|a, b| {
        b.reclaimable_bytes
            .cmp(&a.reclaimable_bytes)
            .then_with(|| a.crate_name.cmp(&b.crate_name))
    });

    // vhco:todo declare-roots -- a variant that differs in any other field, whose changed extern matches no entry or a reference variant, or that sits on a cycle, is a root; each root crate reports its differences, its dependents and the bytes of itself plus everything attributed to it, sorted by those bytes desc
    let mut roots = Vec::new();
    for (name, indices) in &root_variants {
        let report = &reports[name];
        let mut merged: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
        let mut bytes = 0u64;
        for index in indices {
            let variant = &report.variants[*index as usize - 1];
            bytes += variant.allocated_bytes;
            for difference in &variant.differs {
                let slot = merged.entry(difference.field.clone()).or_default();
                slot.0.extend(difference.added.iter().cloned());
                slot.1.extend(difference.removed.iter().cloned());
            }
        }
        let mut dependents = BTreeSet::new();
        for ((crate_name, index), cause) in &causes {
            if let Cause::Follows(roots_of) = cause {
                if roots_of.contains(name) {
                    if crate_name != name {
                        dependents.insert(crate_name.clone());
                    }
                    bytes += reports[crate_name].variants[*index as usize - 1].allocated_bytes;
                }
            }
        }
        roots.push(Root {
            crate_name: name.clone(),
            fields: merged.keys().cloned().collect(),
            differences: merged
                .into_iter()
                .map(|(field, (added, removed))| Difference {
                    field,
                    added: added.into_iter().collect(),
                    removed: removed.into_iter().collect(),
                })
                .collect(),
            dependents: dependents.into_iter().collect(),
            attributed_bytes: bytes,
        });
    }
    roots.sort_by(|a, b| {
        b.attributed_bytes
            .cmp(&a.attributed_bytes)
            .then_with(|| a.crate_name.cmp(&b.crate_name))
    });

    AlignmentReport {
        total_reclaimable_bytes: crates.iter().map(|c| c.reclaimable_bytes).sum(),
        roots,
        crates,
    }
}

struct Resolver<'a> {
    reports: &'a BTreeMap<String, VariantReport>,
    produced_by: &'a HashMap<&'a str, VariantId>,
    causes: HashMap<VariantId, Cause>,
    stack: Vec<VariantId>,
    cyclic: BTreeSet<VariantId>,
}

impl Resolver<'_> {
    /// The cause of a non-reference variant of a multi-variant crate.
    fn resolve(&mut self, id: &VariantId) -> Cause {
        if let Some(known) = self.causes.get(id) {
            return known.clone();
        }
        let report = &self.reports[&id.0];
        let variant = &report.variants[id.1 as usize - 1];
        let only_externs =
            !variant.differs.is_empty() && variant.differs.iter().all(|d| d.field == "externs");
        if !only_externs {
            self.causes.insert(id.clone(), Cause::Root);
            return Cause::Root;
        }

        // The digests this variant linked against that the reference did not.
        let reference = &report.variants[0].explanation.externs;
        let changed: Vec<String> = variant
            .explanation
            .externs
            .iter()
            .filter(|extern_| !reference.contains(extern_))
            .map(|extern_| extern_.digest.clone())
            .collect();

        self.stack.push(id.clone());
        let mut roots = BTreeSet::new();
        let mut is_root = changed.is_empty();
        for digest in &changed {
            let Some(dependency) = self.produced_by.get(digest.as_str()).cloned() else {
                is_root = true;
                continue;
            };
            let multi = self.reports[&dependency.0].variants.len() >= 2;
            if !multi || dependency.1 == 1 {
                is_root = true;
                continue;
            }
            if let Some(position) = self.stack.iter().position(|seen| *seen == dependency) {
                // A cycle (impossible for Cargo's acyclic graph, but defended):
                // every variant on it is a root.
                for member in &self.stack[position..] {
                    self.cyclic.insert(member.clone());
                }
                is_root = true;
                continue;
            }
            match self.resolve(&dependency) {
                Cause::Root => {
                    roots.insert(dependency.0.clone());
                }
                Cause::Follows(theirs) => roots.extend(theirs),
            }
        }
        self.stack.pop();

        let cause = if is_root || self.cyclic.contains(id) || roots.is_empty() {
            Cause::Root
        } else {
            Cause::Follows(roots)
        };
        self.causes.insert(id.clone(), cause.clone());
        cause
    }
}
