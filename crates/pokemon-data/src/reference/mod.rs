use vgc_core::SubmittedSpecies;

pub const REFERENCE_VERSION: &str = "showdown-names-20261105-1";

pub(super) const SPECIES: &str = include_str!("../species.tsv");

pub fn showdown_id(name: &str) -> String {
    name.chars()
        .flat_map(|c| {
            match c {
                '♀' => "f".chars(),
                '♂' => "m".chars(),
                'é' | 'É' => "e".chars(),
                _ => "".chars(),
            }
            .chain(c.is_ascii_alphanumeric().then_some(c.to_ascii_lowercase()))
        })
        .collect()
}

pub(super) fn resolve(name: &str) -> SubmittedSpecies {
    let id = showdown_id(name);
    // Explicit aliases supplement normalized canonical names; forms stay distinct.
    let id = match id.as_str() {
        "lando" | "landot" => "landorustherian",
        "rotomw" | "washrotom" => "rotomwash",
        "rotomh" | "heatrotom" => "rotomheat",
        "urshifur" | "urshifurapid" => "urshifurapidstrike",
        "urshifus" | "urshifusinglestrike" => "urshifu",
        _ => &id,
    };
    let found = SPECIES
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(key, _)| *key == id);
    SubmittedSpecies {
        submitted: name.into(),
        id: found.map(|(id, _)| id.into()),
        name: found.map(|(_, name)| name.into()),
    }
}
