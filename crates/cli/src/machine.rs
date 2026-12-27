//! The sewing machine that steps are rated for: a built-in profile, or a file with a machine's own
//! measures.

use std::path::Path;

use anyhow::{Context, bail};
use seamwright_model::Machine;

/// Name, contents.
const BUILT_IN: [(&str, &str); 2] = [
    ("home", include_str!("../machines/home.toml")),
    ("industrial", include_str!("../machines/industrial.toml")),
];

/// A built-in machine as text, to start a file from.
#[must_use]
pub fn built_in_machine(name: &str) -> Option<&'static str> {
    let found = BUILT_IN.iter().find(|(known, _)| *known == name);
    found.map(|(_, text)| *text)
}

#[must_use]
pub fn built_in_machine_names() -> Vec<&'static str> {
    BUILT_IN.iter().map(|(name, _)| *name).collect()
}

/// A machine by the name of a built-in one, or from a file.
pub fn load_machine(name_or_file: &str) -> anyhow::Result<Machine> {
    if let Some(text) = built_in_machine(name_or_file) {
        return read(text);
    }
    let text = std::fs::read_to_string(Path::new(name_or_file)).with_context(|| {
        format!(
            "reading the machine {name_or_file}. The built-in ones are {}",
            built_in_machine_names().join(" and ")
        )
    })?;
    read(&text).with_context(|| format!("in the machine {name_or_file}"))
}

fn read(text: &str) -> anyhow::Result<Machine> {
    let mut all: toml::Table = BUILT_IN[0].1.parse()?;
    all.extend(text.parse::<toml::Table>()?);
    let machine: Machine = all.try_into()?;
    let sizes = [
        ("reach", machine.reach),
        ("height", machine.height),
        ("foot_length", machine.foot_length),
        ("thickness", machine.thickness),
        ("lift", machine.lift),
    ];
    if let Some((name, value)) = sizes.iter().find(|(_, v)| !v.is_finite() || *v <= 0.0) {
        bail!("{name} is {value}, but has to be more than 0");
    }
    if !machine.arm_around.is_finite() || machine.arm_around < 0.0 {
        bail!(
            "arm_around is {}, but has to be 0 or more",
            machine.arm_around
        );
    }
    if machine.lift < machine.thickness {
        bail!("lift is less than thickness, but what feeds has to fit under the foot");
    }
    Ok(machine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changes_only_what_it_names() {
        let own = read("name = \"mine\"\narm_around = 280").unwrap();
        assert_eq!(
            (own.name.as_str(), own.arm_around, own.reach),
            ("mine", 280.0, 170.0)
        );
        assert_eq!(load_machine("home").unwrap(), Machine::default());
        assert_eq!(load_machine("industrial").unwrap().arm_around, 0.0);
        for wrong in ["reach = 0", "lift = 2.0", "arm = 300", "arm_around = -1"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }
}
