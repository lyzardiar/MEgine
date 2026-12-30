use super::{Dependencies, Package};
use semver::{Version, VersionReq};
use std::collections::{BTreeMap, BTreeSet};

const MAX_PACKAGES: usize = 256;
const MAX_ATTEMPTS: usize = 100_000;

struct Requirement<'a> {
    source: &'a str,
    text: &'a str,
    version: VersionReq,
}

struct Candidate<'a> {
    package: &'a Package,
    version: Version,
    dependencies: Requirements<'a>,
}

type Requirements<'a> = BTreeMap<&'a str, Requirement<'a>>;
type Catalog<'a> = BTreeMap<&'a str, Vec<Candidate<'a>>>;
type Selection<'a, 'b> = BTreeMap<&'a str, &'b Candidate<'a>>;
type Constraints<'a, 'b> = BTreeMap<&'a str, Vec<&'b Requirement<'a>>>;

fn parse_requirements<'a>(source: &'a str, dependencies: &'a Dependencies) -> Result<Requirements<'a>, String> {
    dependencies.iter().map(|(name, text)| {
        let version = VersionReq::parse(text).map_err(|error| format!("invalid version requirement {text:?} for package {name:?} from {source:?}: {error}"))?;
        Ok((name.as_str(), Requirement { source, text, version }))
    }).collect()
}

pub(super) fn validate_roots(roots: &Dependencies) -> Result<(), String> {
    parse_requirements("project", roots).map(|_| ())
}

impl<'a> Candidate<'a> {
    fn parse(package: &'a Package) -> Result<Self, String> {
        let version = Version::parse(&package.version).map_err(|error| format!("invalid version {:?} for package {:?}: {error}", package.version, package.name))?;
        let dependencies = parse_requirements(&package.name, &package.dependencies)?;
        Ok(Self { package, version, dependencies })
    }
}

pub(super) fn solve(roots: &Dependencies, candidates: &[Package]) -> Result<BTreeMap<String, Package>, String> {
    let roots = parse_requirements("project", roots)?;
    let mut catalog = Catalog::new();
    let mut ordered: Vec<_> = candidates.iter().collect();
    ordered.sort_unstable_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    if let Some(pair) = ordered.windows(2).find(|pair| pair[0].name == pair[1].name && pair[0].version == pair[1].version) {
        return Err(format!("duplicate candidate {}@{}", pair[0].name, pair[0].version));
    }
    for package in ordered {
        catalog.entry(package.name.as_str()).or_default().push(Candidate::parse(package)?);
    }
    for choices in catalog.values_mut() {
        choices.sort_unstable_by(|a, b| b.version.cmp_precedence(&a.version).then_with(|| b.package.version.cmp(&a.package.version)));
    }
    let mut constraints = roots.iter().map(|(&name, requirement)| (name, vec![requirement])).collect();
    let mut selected = Selection::new();
    let mut remaining = MAX_ATTEMPTS;
    search(&catalog, &roots, &mut constraints, &mut selected, &mut remaining).map_err(|error| match error {
        SearchError::Rejected(error) => error,
        SearchError::Limit => format!("package resolution exceeded {MAX_ATTEMPTS} candidate attempts"),
    })?;
    Ok(selected.into_iter().map(|(name, candidate)| (name.to_owned(), candidate.package.clone())).collect())
}

enum SearchError {
    Rejected(String),
    Limit,
}

fn search<'a, 'b>(catalog: &'b Catalog<'a>, roots: &'b Requirements<'a>, constraints: &mut Constraints<'a, 'b>, selected: &mut Selection<'a, 'b>, remaining: &mut usize) -> Result<(), SearchError> {
    let Some(name) = constraints.keys().copied().find(|name| !selected.contains_key(*name)) else {
        return check_closed(roots, selected).map_err(SearchError::Rejected);
    };
    if selected.len() == MAX_PACKAGES {
        return Err(SearchError::Rejected(format!("package closure exceeds {MAX_PACKAGES} packages at {name:?}")));
    }
    let Some(choices) = catalog.get(name) else {
        return Err(SearchError::Rejected(format!("missing package {name:?} (requires {})", requirement_summary(&constraints[name]))));
    };
    let mut rejection = None;
    for candidate in choices {
        *remaining = remaining.checked_sub(1).ok_or(SearchError::Limit)?;
        if constraints[name].iter().any(|rule| !rule.version.matches(&candidate.version)) { continue; }
        selected.insert(name, candidate);
        let conflict = candidate.dependencies.iter().find_map(|(&dependency, rule)| {
            let current = selected.get(dependency)?;
            (!rule.version.matches(&current.version)).then(|| version_conflict(dependency, rule, current))
        });
        if let Some(error) = conflict {
            rejection.get_or_insert(error);
        } else {
            for (&dependency, rule) in &candidate.dependencies { constraints.entry(dependency).or_default().push(rule); }
            match search(catalog, roots, constraints, selected, remaining) {
                Err(SearchError::Rejected(error)) => { rejection.get_or_insert(error); }
                result => return result,
            }
            for dependency in candidate.dependencies.keys() {
                let rules = constraints.get_mut(dependency).expect("added dependency constraint");
                rules.pop();
                if rules.is_empty() { constraints.remove(dependency); }
            }
        }
        selected.remove(name);
    }
    Err(SearchError::Rejected(rejection.unwrap_or_else(|| format!("version conflict for package {name:?}: no local version satisfies {}", requirement_summary(&constraints[name])))))
}

fn requirement_summary(rules: &[&Requirement<'_>]) -> String {
    rules.iter().map(|rule| format!("{} from {}", rule.text, rule.source)).collect::<Vec<_>>().join(", ")
}

fn version_conflict(name: &str, rule: &Requirement<'_>, current: &Candidate<'_>) -> String {
    format!("version conflict for package {name:?}: {} requires {}, selected {}", rule.source, rule.text, current.version)
}

pub(super) fn validate(roots: &Dependencies, selected: &BTreeMap<String, Package>) -> Result<(), String> {
    let roots = parse_requirements("project", roots)?;
    if selected.len() > MAX_PACKAGES { return Err(format!("package closure exceeds {MAX_PACKAGES} packages")); }
    let entries = selected.iter().map(|(name, package)| {
        if name != &package.name { return Err(format!("locked package {name:?} has identity {:?}", package.name)); }
        Ok((name.as_str(), Candidate::parse(package)?))
    }).collect::<Result<BTreeMap<_, _>, String>>()?;
    check_closed(&roots, &entries.iter().map(|(&name, entry)| (name, entry)).collect())
}

fn check_closed<'a>(roots: &Requirements<'a>, selected: &Selection<'a, '_>) -> Result<(), String> {
    let mut done = BTreeSet::new();
    let mut path = Vec::new();
    for (&name, rule) in roots { visit(name, rule, selected, &mut done, &mut path)?; }
    if let Some(name) = selected.keys().find(|name| !done.contains(*name)) { return Err(format!("isolated locked package {name:?}")); }
    Ok(())
}

fn visit<'a>(name: &'a str, rule: &Requirement<'a>, selected: &Selection<'a, '_>, done: &mut BTreeSet<&'a str>, path: &mut Vec<&'a str>) -> Result<(), String> {
    let candidate = selected.get(name).ok_or_else(|| format!("missing package {name:?} ({} requires {})", rule.source, rule.text))?;
    if !rule.version.matches(&candidate.version) { return Err(version_conflict(name, rule, candidate)); }
    if done.contains(name) { return Ok(()); }
    if let Some(start) = path.iter().position(|entry| *entry == name) {
        path.push(name);
        return Err(format!("package dependency cycle: {}", path[start..].join(" -> ")));
    }
    path.push(name);
    for (&dependency, rule) in &candidate.dependencies { visit(dependency, rule, selected, done, path)?; }
    path.pop();
    done.insert(name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dependencies(entries: &[(&str, &str)]) -> Dependencies {
        entries.iter().map(|&(name, version)| (name.into(), version.into())).collect()
    }

    fn package(name: &str, version: &str, requires: &[(&str, &str)]) -> Package {
        Package { name: name.into(), version: version.into(), dependencies: dependencies(requires) }
    }

    #[test]
    fn backtracks_a_higher_version_with_a_diamond_conflict() {
        let roots = dependencies(&[("app", "*")]);
        let mut candidates = vec![package("app", "1.0.0", &[("gui", "*"), ("worker", "*")]), package("gui", "2.0.0", &[("shared", "^2")]),
            package("gui", "1.1.0", &[("shared", "^1")]), package("gui", "1.0.0", &[("shared", "^1")]), package("worker", "1.0.0", &[("shared", "^1")]),
            package("shared", "1.2.0", &[]), package("shared", "2.0.0", &[])];
        let selected = solve(&roots, &candidates).unwrap();
        assert_eq!(selected["gui"].version, "1.1.0");
        assert_eq!(selected["shared"].version, "1.2.0");
        validate(&roots, &selected).unwrap();
        candidates.reverse();
        assert_eq!(solve(&roots, &candidates).unwrap(), selected);
    }

    #[test]
    fn rejects_cycles_in_resolution_and_locked_selection() {
        let roots = dependencies(&[("a", "*")]);
        let candidates = [package("a", "1.0.0", &[("b", "*")]), package("b", "1.0.0", &[("a", "*")])];
        let expected = "package dependency cycle: a -> b -> a";
        assert_eq!(solve(&roots, &candidates).unwrap_err(), expected);
        let selected = candidates.into_iter().map(|entry| (entry.name.clone(), entry)).collect();
        assert_eq!(validate(&roots, &selected).unwrap_err(), expected);
    }

    #[test]
    fn rejects_extraneous_and_misidentified_lock_entries() {
        let roots = dependencies(&[("a", "*")]);
        let mut selected = BTreeMap::from([("a".into(), package("a", "1.0.0", &[])), ("b".into(), package("b", "1.0.0", &[]))]);
        assert_eq!(validate(&roots, &selected).unwrap_err(), "isolated locked package \"b\"");
        selected.remove("b");
        selected.get_mut("a").unwrap().name = "b".into();
        assert!(validate(&roots, &selected).unwrap_err().contains("identity"));
    }

    #[test]
    fn reports_invalid_requirements_and_unavailable_versions() {
        let invalid = dependencies(&[("a", "latest")]);
        assert!(solve(&invalid, &[]).unwrap_err().contains("invalid version requirement"));
        assert!(validate(&invalid, &BTreeMap::new()).unwrap_err().contains("invalid version requirement"));
        let roots = dependencies(&[("a", "^2")]);
        assert!(solve(&roots, &[]).unwrap_err().contains("missing package"));
        let candidate = package("a", "1.0.0", &[]);
        assert!(solve(&roots, std::slice::from_ref(&candidate)).unwrap_err().contains("version conflict"));
        assert!(validate(&roots, &BTreeMap::from([("a".into(), candidate)])).unwrap_err().contains("version conflict"));
    }
}
