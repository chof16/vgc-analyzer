use super::TEAM_TEXT_ROWS;

fn full_export_member(species: &str) -> String {
    format!(
        "{species} @ Sitrus Berry\nAbility: Intimidate\nLevel: 50\nTera Type: Fairy\nEVs: 252 HP / 4 Atk / 252 SpD\nIVs: 0 Spe\nCareful Nature\n- Fake Out\n- Knock Off\n- Parting Shot\n- Protect\n"
    )
}

#[test]
fn the_team_text_box_starts_compact_and_grows_to_show_a_complete_export() {
    let export = [
        "Incineroar",
        "Rillaboom",
        "Gholdengo",
        "Amoonguss",
        "Garchomp",
        "Dragonite",
    ]
    .map(full_export_member)
    .join("\n");
    let (min_rows, max_rows) = TEAM_TEXT_ROWS;
    assert!(min_rows < export.lines().count());
    assert!(max_rows >= export.lines().count());
}
