use crate::models::{Rule, RuleFile};

pub const BUILTIN_RULES: &str = include_str!("builtin.toml");

pub fn load_rules() -> Result<RuleFile, String> {
    let parsed: RuleFile =
        toml::from_str(BUILTIN_RULES).map_err(|error| format!("内置规则解析失败: {error}"))?;
    if parsed.rules.is_empty() {
        return Err("内置规则为空".to_string());
    }
    Ok(parsed)
}

#[allow(dead_code)]
pub fn rules_for_platform(platform: &str) -> Result<Vec<Rule>, String> {
    let file = load_rules()?;
    Ok(file
        .rules
        .into_iter()
        .filter(|rule| {
            rule.platforms
                .iter()
                .any(|item| item == platform || item == "all")
        })
        .collect())
}

pub fn rule_by_id(id: &str) -> Option<Rule> {
    load_rules()
        .ok()
        .and_then(|file| file.rules.into_iter().find(|rule| rule.id == id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Risk;
    use std::collections::HashSet;

    #[test]
    fn builtin_rules_parse() {
        let file = load_rules().expect("rules should parse");
        assert!(file.version >= 1);
        assert!(!file.rules.is_empty());
    }

    #[test]
    fn rule_ids_are_unique() {
        let file = load_rules().unwrap();
        let mut ids = HashSet::new();
        for rule in file.rules {
            assert!(
                ids.insert(rule.id.clone()),
                "duplicate rule id: {}",
                rule.id
            );
        }
    }

    #[test]
    fn safe_rules_are_default_selected_and_review_rules_are_not() {
        let file = load_rules().unwrap();
        for rule in file.rules {
            if rule.risk == Risk::Safe {
                assert!(
                    rule.default_selected,
                    "safe rule should be default selected: {}",
                    rule.id
                );
            }
            if rule.risk == Risk::Review {
                assert!(
                    !rule.default_selected,
                    "review rule must not be default selected: {}",
                    rule.id
                );
            }
            if rule.requires_admin {
                assert!(
                    !rule.default_selected,
                    "admin rule must not be default selected: {}",
                    rule.id
                );
            }
        }
    }

    #[test]
    fn every_rule_has_paths_and_impact() {
        let file = load_rules().unwrap();
        for rule in file.rules {
            assert!(!rule.paths.is_empty(), "rule without paths: {}", rule.id);
            assert!(
                !rule.impact.trim().is_empty(),
                "rule without impact: {}",
                rule.id
            );
            assert!(
                !rule.platforms.is_empty(),
                "rule without platform: {}",
                rule.id
            );
        }
    }

    #[test]
    fn platform_filter_works() {
        let windows = rules_for_platform("windows").unwrap();
        assert!(windows
            .iter()
            .all(|rule| rule.platforms.iter().any(|p| p == "windows")));
        assert!(!windows.is_empty());
    }
}
