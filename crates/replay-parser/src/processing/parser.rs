use vgc_core::{
    Actor, AppError, BattleEvent, Diagnostic, ErrorCode, EventData, ObservedPokemon, Outcome,
    PROCESSOR_VERSION, Participant, ProcessedBattle, Side, SideCoverage, SourceLocation, error,
};

const MAX_DIAGNOSTICS: usize = 256;

const MAX_FIELDS: usize = 16;

const MAX_FIELD: usize = 256;

const MAX_MEMBERS: usize = 12;

struct Processor {
    battle: ProcessedBattle,
    active: [[Option<usize>; 6]; 2],
    opening: [[Option<u8>; 2]; 2],
    identity_uncertain: [bool; 2],
    opening_invalid: [bool; 2],
    opening_closed: bool,
    started: bool,
    turn: Option<u32>,
    preview_open: bool,
    preview_complete: bool,
}

/// Validate the bounded capture grammar first, then retain reproducible evidence.
/// This does not infer a player's perspective, hidden attributes or absent picks.
pub fn process_log(log: &str) -> Result<ProcessedBattle, AppError> {
    crate::preflight(log.as_bytes(), false)?;
    let capture = crate::imports::parse_log(log, None, "processing")?;
    let mut gametype = None;
    for line in log.lines() {
        if let Some(value) = line.strip_prefix("|gametype|") {
            if gametype.is_some() || value.is_empty() || value.contains('|') {
                return Err(error(ErrorCode::InvalidInput));
            }
            gametype = Some(value);
        }
    }
    let doubles = gametype == Some("doubles");
    let participants = [
        Participant {
            side: Side::P1,
            name: capture.p1.unwrap_or_default(),
            rating: None,
            name_location: None,
            rating_location: None,
        },
        Participant {
            side: Side::P2,
            name: capture.p2.unwrap_or_default(),
            rating: None,
            name_location: None,
            rating_location: None,
        },
    ];
    let mut processor = Processor {
        battle: ProcessedBattle {
            processor_version: PROCESSOR_VERSION.into(),
            source_hash: capture.content_hash,
            format: capture.format.unwrap_or_default(),
            generation: None,
            doubles,
            participants: participants.into(),
            preview: capture.preview,
            preview_locations: [vec![], vec![]],
            roster: Vec::new(),
            coverage: [SideCoverage::default(), SideCoverage::default()],
            outcome: capture.outcome,
            events: Vec::new(),
            diagnostics: Vec::new(),
            diagnostics_truncated: false,
        },
        active: [[None; 6]; 2],
        opening: [[None; 2]; 2],
        identity_uncertain: [false; 2],
        opening_invalid: [false; 2],
        opening_closed: false,
        started: false,
        turn: None,
        preview_open: false,
        preview_complete: false,
    };
    if !doubles {
        processor.diagnose(
            "unsupported_or_missing_gametype",
            &SourceLocation { line: 1, byte: 0 },
        );
    }
    let mut byte = 0;
    for (index, raw) in log.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\r', '\n']);
        let location = SourceLocation {
            line: index as u32 + 1,
            byte: byte as u32,
        };
        byte += raw.len();
        if !line.is_empty() {
            processor.line(line, location)?;
        }
    }
    processor.finish();
    Ok(processor.battle)
}

fn bounded(value: &str) -> Result<&str, AppError> {
    if value.len() > MAX_FIELD || value.chars().any(char::is_control) {
        return Err(error(ErrorCode::LimitExceeded));
    }
    Ok(value)
}

fn required<'a>(fields: &[&'a str], index: usize) -> Result<&'a str, AppError> {
    let value = fields
        .get(index)
        .copied()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| error(ErrorCode::InvalidInput))?;
    bounded(value)
}

fn side(value: &str) -> Result<Side, AppError> {
    match value {
        "p1" => Ok(Side::P1),
        "p2" => Ok(Side::P2),
        _ => Err(error(ErrorCode::InvalidInput)),
    }
}

fn position(value: &str) -> Result<(Side, usize, Option<&str>), AppError> {
    let (id, nickname) = match value.split_once(": ") {
        Some((id, nickname)) => (id, Some(bounded(nickname)?)),
        None => (value, None),
    };
    let bytes = id.as_bytes();
    if bytes.len() != 3 || !(b'a'..=b'b').contains(&bytes[2]) {
        return Err(error(ErrorCode::InvalidInput));
    }
    Ok((side(&id[..2])?, usize::from(bytes[2] - b'a'), nickname))
}

fn species(details: &str) -> Result<&str, AppError> {
    let value = details.split(',').next().unwrap_or_default().trim();
    if value.is_empty() {
        return Err(error(ErrorCode::InvalidInput));
    }
    bounded(value)
}

impl Processor {
    fn diagnose(&mut self, code: &str, location: &SourceLocation) {
        if self.battle.diagnostics.len() < MAX_DIAGNOSTICS {
            self.battle.diagnostics.push(Diagnostic {
                code: code.into(),
                location: location.clone(),
            });
        } else {
            self.battle.diagnostics_truncated = true;
        }
    }

    fn invalidate(&mut self, side: Side, location: &SourceLocation, code: &str) {
        self.identity_uncertain[side.index()] = true;
        for member in self.battle.roster.iter_mut().filter(|p| p.side == side) {
            member.identity_reliable = false;
        }
        self.diagnose(code, location);
    }

    fn actor(&mut self, value: &str, location: &SourceLocation) -> Result<Actor, AppError> {
        let (side, slot, nickname) = position(value)?;
        let index = self.active[side.index()][slot];
        let member = index.and_then(|i| {
            let pokemon = &self.battle.roster[i];
            if nickname.is_none_or(|name| name == pokemon.nickname) {
                Some(pokemon.member)
            } else {
                None
            }
        });
        if member.is_none() {
            self.invalidate(side, location, "unresolved_actor");
        }
        Ok(Actor {
            side,
            slot: slot as u8,
            member,
        })
    }

    fn enter(
        &mut self,
        fields: &[&str],
        location: &SourceLocation,
        replacement: bool,
    ) -> Result<(Actor, String), AppError> {
        let (side, slot, nickname) = position(required(fields, 0)?)?;
        let nickname = nickname
            .filter(|name| !name.is_empty())
            .ok_or_else(|| error(ErrorCode::InvalidInput))?;
        let species = species(required(fields, 1)?)?.to_owned();
        let side_index = side.index();
        if replacement {
            self.invalidate(side, location, "illusion_identity_uncertain");
        }
        let candidates: Vec<usize> = self
            .battle
            .roster
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.side == side
                    && p.nickname == nickname
                    && (p.species == species || p.current_species == species)
            })
            .map(|(i, _)| i)
            .collect();
        let occupied_elsewhere = candidates.iter().any(|candidate| {
            self.active[side_index]
                .iter()
                .enumerate()
                .any(|(active_slot, value)| active_slot != slot && value == &Some(*candidate))
        });
        let preview = if side == Side::P1 {
            &self.battle.preview.p1
        } else {
            &self.battle.preview.p2
        };
        let matches: Vec<usize> = preview
            .iter()
            .enumerate()
            .filter(|(_, p)| p.as_str() == species)
            .map(|(i, _)| i)
            .collect();
        let duplicate_nickname = self.battle.roster.iter().any(|p| {
            p.side == side
                && p.nickname == nickname
                && p.species != species
                && p.current_species != species
        });
        let duplicate_species = self
            .battle
            .roster
            .iter()
            .any(|p| p.side == side && p.species == species && p.nickname != nickname);
        let ambiguous = matches.len() > 1
            || candidates.len() > 1
            || occupied_elsewhere
            || duplicate_nickname
            || duplicate_species;
        if ambiguous {
            self.invalidate(side, location, "ambiguous_identity");
        }
        let index = if candidates.len() == 1 && !occupied_elsewhere && !replacement {
            candidates[0]
        } else {
            let member = self.battle.roster.iter().filter(|p| p.side == side).count();
            if member >= MAX_MEMBERS {
                return Err(error(ErrorCode::LimitExceeded));
            }
            let preview_index = if matches.len() == 1 {
                Some(matches[0] as u8)
            } else {
                None
            };
            let index = self.battle.roster.len();
            self.battle.roster.push(ObservedPokemon {
                side,
                member: member as u8,
                nickname: nickname.into(),
                species: species.clone(),
                current_species: species.clone(),
                preview_index,
                identity_reliable: self.battle.doubles
                    && !self.identity_uncertain[side_index]
                    && !ambiguous,
                first_seen: location.clone(),
            });
            index
        };
        self.battle.roster[index].current_species = species.clone();
        self.active[side_index][slot] = Some(index);
        let member = self.battle.roster[index].member;
        if !self.opening_closed && !replacement {
            if !self.started || slot > 1 || self.opening[side_index][slot].is_some() {
                self.opening_invalid[side_index] = true;
            } else {
                self.opening[side_index][slot] = Some(member);
            }
        }
        Ok((
            Actor {
                side,
                slot: slot as u8,
                member: Some(member),
            },
            species,
        ))
    }

    fn line(&mut self, line: &str, location: SourceLocation) -> Result<(), AppError> {
        let mut parts = line.split('|').skip(1);
        let token = parts.next().unwrap_or_default();
        // Presentation and private request bodies are never copied into normalized evidence.
        if matches!(
            token,
            "" | "c"
                | "c:"
                | "chat"
                | "html"
                | "raw"
                | "uhtml"
                | "uhtmlchange"
                | "request"
                | "showteam"
                | "-message"
                | "-hint"
                | "-anim"
                | "message"
                | "j"
                | "l"
                | "n"
                | "join"
                | "leave"
                | "name"
                | "inactive"
                | "inactiveoff"
                | "t:"
                | "timestamp"
        ) {
            return Ok(());
        }
        let fields: Vec<&str> = parts.take(MAX_FIELDS + 1).collect();
        let data = match token {
            "clearpoke" => {
                self.preview_open = !self.started;
                self.preview_complete = false;
                if !self.started {
                    self.battle.preview_locations = [vec![], vec![]];
                }
                return Ok(());
            }
            "teampreview" => {
                self.preview_complete = self.preview_open && !self.started;
                return Ok(());
            }
            "poke" => {
                if !self.started {
                    let side = side(required(&fields, 0)?)?;
                    self.battle.preview_locations[side.index()].push(location);
                }
                return Ok(());
            }
            "gametype" | "tier" | "rule" | "rated" | "seed" | "teamsheet" => return Ok(()),
            "player" => {
                let side = side(required(&fields, 0)?)?;
                if fields.get(1).is_some_and(|name| !name.is_empty()) {
                    if fields[1] == self.battle.participants[side.index()].name {
                        self.battle.participants[side.index()].name_location =
                            Some(location.clone());
                    }
                    let rating = fields
                        .get(3)
                        .filter(|rating| !rating.is_empty())
                        .map(|rating| {
                            rating
                                .parse::<u32>()
                                .map_err(|_| error(ErrorCode::InvalidInput))
                        })
                        .transpose()?;
                    if rating.is_some() {
                        self.battle.participants[side.index()].rating = rating;
                        self.battle.participants[side.index()].rating_location =
                            Some(location.clone());
                    }
                }
                return Ok(());
            }
            "gen" => {
                let generation = required(&fields, 0)?
                    .parse::<u8>()
                    .map_err(|_| error(ErrorCode::InvalidInput))?;
                if generation == 0 || self.battle.generation.is_some() {
                    return Err(error(ErrorCode::InvalidInput));
                }
                self.battle.generation = Some(generation);
                if generation > 9 {
                    self.diagnose("unsupported_generation", &location);
                }
                return Ok(());
            }
            "teamsize" => {
                let side = side(required(&fields, 0)?)?;
                let size = required(&fields, 1)?
                    .parse::<u8>()
                    .map_err(|_| error(ErrorCode::InvalidInput))?;
                if !(1..=6).contains(&size)
                    || self.battle.coverage[side.index()].selected_size.is_some()
                {
                    return Err(error(ErrorCode::InvalidInput));
                }
                self.battle.coverage[side.index()].selected_size = Some(size);
                return Ok(());
            }
            "start" => {
                self.started = true;
                EventData::Start
            }
            "turn" => {
                if !self.started {
                    return Err(error(ErrorCode::InvalidInput));
                }
                self.opening_closed = true;
                let number = required(&fields, 0)?
                    .parse::<u32>()
                    .map_err(|_| error(ErrorCode::InvalidInput))?;
                if number == 0 || self.turn.is_some_and(|previous| number <= previous) {
                    return Err(error(ErrorCode::InvalidInput));
                }
                self.turn = Some(number);
                EventData::Turn { number }
            }
            "switch" | "drag" | "replace" => {
                if !self.started {
                    return Err(error(ErrorCode::InvalidInput));
                }
                let (actor, species) = self.enter(&fields, &location, token == "replace")?;
                if token == "drag" && !self.opening_closed {
                    self.opening_invalid[actor.side.index()] = true;
                }
                let condition = required(&fields, 2)?.to_owned();
                if token == "replace" {
                    EventData::Replace { actor, species }
                } else {
                    EventData::Switch {
                        actor,
                        species,
                        condition,
                        forced: token == "drag",
                    }
                }
            }
            "move" => {
                if !self.started {
                    return Err(error(ErrorCode::InvalidInput));
                }
                self.opening_closed = true;
                let actor = self.actor(required(&fields, 0)?, &location)?;
                let name = required(&fields, 1)?.to_owned();
                let mut spread = Vec::new();
                let mut has_spread = false;
                for field in fields.iter().skip(2) {
                    if let Some(targets) = field.strip_prefix("[spread] ") {
                        if has_spread {
                            return Err(error(ErrorCode::InvalidInput));
                        }
                        has_spread = true;
                        if targets.is_empty() {
                            continue;
                        }
                        for target in targets.split(',').take(5) {
                            if spread.len() >= 4 {
                                return Err(error(ErrorCode::LimitExceeded));
                            }
                            let actor = self.actor(target, &location)?;
                            if spread.contains(&actor) {
                                return Err(error(ErrorCode::InvalidInput));
                            }
                            spread.push(actor);
                        }
                    }
                }
                // Showdown retains a display-only target (e.g. `p2: Name`) when
                // a move has no target. It has no active slot or roster identity.
                // Preserve the attempted move without inventing a target actor.
                let no_target = fields.iter().skip(2).any(|field| *field == "[notarget]");
                if let Some(target) = fields.get(2) {
                    bounded(target)?;
                }
                if no_target && !spread.is_empty() {
                    return Err(error(ErrorCode::InvalidInput));
                }
                // The ordinary target is also a placeholder for spread moves.
                let target = if has_spread || no_target {
                    None
                } else {
                    match fields.get(2).filter(|value| {
                        !value.is_empty() && **value != "null" && !value.starts_with('[')
                    }) {
                        Some(value) => Some(self.actor(value, &location)?),
                        None => None,
                    }
                };
                EventData::Move {
                    actor,
                    name,
                    target,
                    spread,
                }
            }
            "faint" => {
                self.opening_closed = true;
                EventData::Faint {
                    actor: self.actor(required(&fields, 0)?, &location)?,
                }
            }
            "detailschange" | "-formechange" => {
                let actor = self.actor(required(&fields, 0)?, &location)?;
                let species = species(required(&fields, 1)?)?.to_owned();
                if let Some(index) = self.active[actor.side.index()][usize::from(actor.slot)] {
                    self.battle.roster[index].current_species = species.clone();
                }
                EventData::FormChange {
                    actor,
                    species,
                    permanent: token == "detailschange",
                }
            }
            "win" | "tie" => {
                self.opening_closed = true;
                EventData::Outcome {
                    outcome: self.battle.outcome.clone(),
                }
            }
            "swap" => {
                self.opening_closed = true;
                let actor = self.actor(required(&fields, 0)?, &location)?;
                let target = required(&fields, 1)?
                    .parse::<usize>()
                    .map_err(|_| error(ErrorCode::InvalidInput))?;
                if target >= 2 {
                    return Err(error(ErrorCode::InvalidInput));
                }
                self.active[actor.side.index()].swap(usize::from(actor.slot), target);
                EventData::Observation {
                    token: token.into(),
                    actor: Some(actor),
                    fields: vec![target.to_string()],
                }
            }
            token if observation(token) => {
                if token == "cant" {
                    self.opening_closed = true;
                }
                if fields.len() > MAX_FIELDS {
                    return Err(error(ErrorCode::LimitExceeded));
                }
                let actor = if matches!(
                    token,
                    "-weather"
                        | "-fieldstart"
                        | "-fieldend"
                        | "-fieldactivate"
                        | "-sidestart"
                        | "-sideend"
                        | "-swapsideconditions"
                        | "-clearallboost"
                        | "-cureteam"
                        | "upkeep"
                ) || token == "-activate"
                    && fields.first().is_some_and(|field| position(field).is_err())
                {
                    None
                } else {
                    Some(self.actor(required(&fields, 0)?, &location)?)
                };
                let values = fields
                    .iter()
                    .map(|value| bounded(value).map(str::to_owned))
                    .collect::<Result<Vec<_>, _>>()?;
                EventData::Observation {
                    token: token.into(),
                    actor,
                    fields: values,
                }
            }
            _ => {
                self.diagnose("unknown_token", &location);
                self.invalidate(Side::P1, &location, "unsupported_semantics");
                self.invalidate(Side::P2, &location, "unsupported_semantics");
                // Only identifier-like tokens are retained, never arbitrary payload text.
                let token = if token.len() <= 64
                    && token
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                {
                    token
                } else {
                    "unsupported"
                };
                EventData::Unknown {
                    token: token.into(),
                }
            }
        };
        if fields.len() > MAX_FIELDS {
            return Err(error(ErrorCode::LimitExceeded));
        }
        if self.battle.events.len() >= vgc_core::MAX_EVENTS {
            return Err(error(ErrorCode::LimitExceeded));
        }
        let order = self.battle.events.len() as u32;
        self.battle.events.push(BattleEvent {
            order,
            turn: self.turn,
            location,
            data,
        });
        Ok(())
    }

    fn finish(&mut self) {
        for side in [Side::P1, Side::P2] {
            let index = side.index();
            let members: Vec<_> = self
                .battle
                .roster
                .iter()
                .filter(|p| p.side == side)
                .collect();
            let reliable = self.battle.doubles
                && !self.identity_uncertain[index]
                && !members.is_empty()
                && members.iter().all(|p| p.identity_reliable);
            let coverage = &mut self.battle.coverage[index];
            coverage.preview_known = self.preview_complete
                && if side == Side::P1 {
                    !self.battle.preview.p1.is_empty()
                } else {
                    !self.battle.preview.p2.is_empty()
                };
            coverage.identity_complete = reliable;
            coverage.selection_known = reliable
                && coverage
                    .selected_size
                    .is_some_and(|size| usize::from(size) == members.len());
            coverage.leads = self.opening[index].iter().flatten().copied().collect();
            coverage.leads_known = reliable
                && !self.opening_invalid[index]
                && coverage.leads.len() == 2
                && coverage.leads[0] != coverage.leads[1];
            if coverage.leads_known {
                coverage.backs = members
                    .iter()
                    .filter(|p| !coverage.leads.contains(&p.member))
                    .map(|p| p.member)
                    .collect();
            }
        }
        if self.battle.outcome == Outcome::Unknown {
            self.diagnose("missing_outcome", &SourceLocation { line: 1, byte: 0 });
        }
    }
}

fn observation(token: &str) -> bool {
    matches!(
        token,
        "cant"
            | "upkeep"
            | "-damage"
            | "-heal"
            | "-sethp"
            | "-status"
            | "-curestatus"
            | "-cureteam"
            | "-boost"
            | "-unboost"
            | "-setboost"
            | "-swapboost"
            | "-invertboost"
            | "-clearboost"
            | "-clearallboost"
            | "-clearpositiveboost"
            | "-clearnegativeboost"
            | "-copyboost"
            | "-weather"
            | "-fieldstart"
            | "-fieldend"
            | "-fieldactivate"
            | "-sidestart"
            | "-sideend"
            | "-swapsideconditions"
            | "-start"
            | "-end"
            | "-crit"
            | "-supereffective"
            | "-resisted"
            | "-immune"
            | "-item"
            | "-enditem"
            | "-ability"
            | "-endability"
            | "-transform"
            | "-mega"
            | "-primal"
            | "-burst"
            | "-zpower"
            | "-zbroken"
            | "-terastallize"
            | "-activate"
            | "-fail"
            | "-block"
            | "-miss"
            | "-prepare"
            | "-mustrecharge"
            | "-hitcount"
            | "-singlemove"
            | "-singleturn"
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
