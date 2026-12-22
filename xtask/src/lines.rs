//! `cargo xtask lines`: no source file may pass the line budget. The files that already did are
//! listed with their size in `xtask/line-budget.txt`; they may shrink, never grow.
//! `cargo xtask lines --update` lowers the list after a file shrank.
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Lines a source file may have, its test module apart.
const BUDGET: usize = 550;
const BASELINE: &str = "xtask/line-budget.txt";
const ROOTS: [&str; 2] = ["crates", "xtask/src"];

/// The lines of `source` that count: all of them up to its inline test module.
fn counted(source: &str) -> usize {
    let mut lines = source.lines().peekable();
    let mut count = 0;
    while let Some(line) = lines.next() {
        let test_module = line == "#[cfg(test)]"
            && lines
                .peek()
                .is_some_and(|next| next.starts_with("mod ") && next.ends_with('{'));
        if test_module {
            break;
        }
        count += 1;
    }
    count
}

fn is_test_path(path: &str) -> bool {
    ["/tests/", "/benches/", "/examples/", "/fuzz/", "/target/"]
        .iter()
        .any(|dir| path.contains(dir))
        || path.ends_with("tests.rs")
}

/// Every source file over the budget, by its path from `root`.
fn over_budget(root: &Path) -> std::io::Result<BTreeMap<String, usize>> {
    let mut found = BTreeMap::new();
    let mut dirs: Vec<_> = ROOTS.iter().map(|r| root.join(r)).collect();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                dirs.push(path);
            } else if name.ends_with(".rs") && !is_test_path(&name) {
                let lines = counted(&std::fs::read_to_string(&path)?);
                if lines > BUDGET {
                    found.insert(name, lines);
                }
            }
        }
    }
    Ok(found)
}

fn parse(baseline: &str) -> BTreeMap<String, usize> {
    baseline
        .lines()
        .filter_map(|line| {
            let (count, path) = line.split_once(' ')?;
            Some((path.to_string(), count.parse().ok()?))
        })
        .collect()
}

/// The files that broke the budget: new ones over it, and listed ones that grew.
fn broken(now: &BTreeMap<String, usize>, listed: &BTreeMap<String, usize>) -> Vec<String> {
    now.iter()
        .filter_map(|(path, &lines)| match listed.get(path) {
            None => Some(format!("{path}: {lines} lines, the budget is {BUDGET}")),
            Some(&before) if lines > before => Some(format!(
                "{path}: {lines} lines, grew from {before} (move code out of it)"
            )),
            Some(_) => None,
        })
        .collect()
}

pub fn run(root: &Path, args: &[String]) -> std::io::Result<bool> {
    let now = over_budget(root)?;
    let file = root.join(BASELINE);
    let listed = parse(&std::fs::read_to_string(&file).unwrap_or_default());
    let update = args.iter().any(|a| a == "--update");
    // The first list is written as it is; after that it only goes down.
    let broken = if update && listed.is_empty() {
        Vec::new()
    } else {
        broken(&now, &listed)
    };
    for line in &broken {
        eprintln!("xtask lines: {line}");
    }
    let shrunk = listed
        .iter()
        .filter(|(path, &before)| now.get(*path).is_none_or(|&lines| lines < before))
        .count();
    if update && broken.is_empty() {
        let mut out = String::new();
        for (path, lines) in &now {
            let _ = writeln!(out, "{lines} {path}");
        }
        std::fs::write(&file, out)?;
    } else if shrunk > 0 {
        println!("xtask lines: {shrunk} listed files shrank; run `cargo xtask lines --update`");
    }
    println!(
        "xtask lines: {} files still over {BUDGET} lines, {} broke the budget",
        now.len(),
        broken.len()
    );
    Ok(broken.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(entries: &[(&str, usize)]) -> BTreeMap<String, usize> {
        entries.iter().map(|(p, n)| (p.to_string(), *n)).collect()
    }

    #[test]
    fn an_inline_test_module_does_not_count() {
        let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() {}\n}\n";
        assert_eq!(counted(source), 1);
        let elsewhere = "#[cfg(test)]\nmod tests;\nfn a() {}\n";
        assert_eq!(counted(elsewhere), 3);
    }

    #[test]
    fn a_listed_file_may_shrink_but_not_grow_and_no_new_one_appears() {
        let listed = list(&[("a.rs", 900)]);
        assert!(broken(&list(&[("a.rs", 800)]), &listed).is_empty());
        assert!(broken(&list(&[("a.rs", 901)]), &listed)[0].contains("grew from 900"));
        assert!(broken(&list(&[("b.rs", 551)]), &listed)[0].contains("budget is 550"));
    }

    #[test]
    fn the_repository_keeps_its_budget() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert!(run(root, &[]).unwrap(), "see the lines above");
    }
}
