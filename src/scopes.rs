//! The private scopes of a project, whose names the service passes on to nobody.

pub fn is_scope(value: &str) -> bool {
    value.strip_prefix('@').is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.~-".contains(c))
    })
}

/// `@acme` also covers `acme/*` of Composer, and `acme` and `acme-*` of PyPI, as in the service.
pub fn is_private(name: &str, ecosystem: &str, scopes: &[String]) -> bool {
    let name = name.to_lowercase();
    scopes.iter().any(|scope| {
        let scope = scope.to_lowercase();
        let owner = scope.trim_start_matches('@');
        let has_owner = |owner: &str| name.split_once('/').is_some_and(|(it, _)| it == owner);
        match ecosystem {
            "npm" => has_owner(&scope),
            "composer" => has_owner(owner),
            "pypi" => {
                let name = normalize_python_name(&name);
                let owner = normalize_python_name(owner);
                name.strip_prefix(&owner)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
            }
            _ => false,
        }
    })
}

/// PyPI reads `-`, `_` and `.`, and several of them, as the same.
fn normalize_python_name(name: &str) -> String {
    let mut output = String::with_capacity(name.len());
    for c in name.chars() {
        let c = if matches!(c, '_' | '.') { '-' } else { c };
        if c != '-' || !output.ends_with('-') {
            output.push(c);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::is_private;

    #[test]
    fn knows_the_names_of_a_private_scope() {
        let scopes = ["@Acme".to_owned()];
        for (name, ecosystem, expected) in [
            ("@acme/app", "npm", true),
            ("acme-app", "npm", false),
            ("@acme-other/app", "npm", false),
            ("acme/app", "composer", true),
            ("acme-other/app", "composer", false),
            ("acme", "pypi", true),
            ("acme__app", "pypi", true),
            ("acmeapp", "pypi", false),
            ("acme-form", "wordpress-plugins", false),
        ] {
            assert_eq!(
                is_private(name, ecosystem, &scopes),
                expected,
                "{ecosystem} {name}"
            );
        }
    }
}
