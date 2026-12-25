//! The career on the main thread (Phase 5 C5): `skate_ui::career_host::CareerHost` with the card's files. `career.pak`
//! is mounted here at boot, before the simulation thread starts, so the career's resident blocks (about 350 KiB, 440
//! with DLC) stand with the other whole-game data at the start of the heap. Results and discoveries come from the
//! simulation thread through `lab::Shared::career_messages`; the save goes with the other files every
//! `career_stats_file::SAVE_SECONDS` and on quit.
use skate_core::unlocks::{UnlockKind, UnlockStore};
use skate_ui::career_host::{CareerHost, CareerMessage, World};

pub const SAVE: &str = "ux0:data/SKATEVITA/career.json";
pub const ACHIEVEMENTS: &str = "ux0:data/SKATEVITA/achievements.json";

/// The career and what it last published to the menus.
/// One career photo billboard of a district (`career.pak`'s billboards.json, vita-bake billboards).
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Billboard {
    pub texture: u32,
    pub width: u32,
    pub height: u32,
    /// The brand tier row's key hash (16 hex digits), the challenge and its career photo slot.
    pub tier: String,
    pub challenge: String,
    pub slot: u32,
}

/// The billboards of district `map` (empty without the file or the district).
pub fn billboards(map: &str) -> Vec<Billboard> {
    let path = std::path::Path::new(crate::packs::ROOT).join(skate_data::career_pack::BILLBOARDS);
    let Ok(bytes) = skate_data::vfs::read(&path) else { return Vec::new() };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return Vec::new() };
    json["districts"].as_object().and_then(|d| d.iter().find(|(k, _)| k.eq_ignore_ascii_case(map)))
        .and_then(|(_, v)| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub struct Career {
    pub host: CareerHost,
    /// The host's generation the menus last saw.
    published: Option<u64>,
    /// Location unlock names the Challenge Map can lock (from the career's rewards and the default-locked ones).
    locations: Vec<String>,
    /// The (generation, all open, Free Play) the simulation thread's challenge records were last built for.
    records_sent: Option<(u64, bool, bool)>,
    /// Free Play: no challenge is open. Set by the app each frame.
    pub free_play: bool,
    /// Phase 5 C11: the challenges the Vita can run (the ported families on a world it has).
    runnable: std::collections::BTreeSet<String>,
    /// What the Challenge Map was last built for: (generation, all open, a challenge running).
    map_built: Option<(u64, bool, bool)>,
    /// Phase 5 C11e: each own the lot's activities (from `career.pak`'s rows); a lot is owned when every one has a status.
    lots: Vec<(String, Vec<skate_core::challenges::lots::LotChild>)>,
    /// Each lot's title text id (the list page's header: the map's listings hold the activities, not the lots).
    lot_titles: Vec<(String, String)>,
    /// The member names the poster's TEAMMATE text last got.
    teammates_sent: Option<Vec<String>>,
    /// Phase 5 C11f: the boot flow runs (or has not started): the first challenge waits for it, and the challenge
    /// screens it uses stay loaded. Set by the app each frame.
    pub boot_holds: bool,
    /// The sign-up cards' cameras (`career.pak`'s cameras.bin): position, view direction, field of view (degrees).
    cameras: std::collections::BTreeMap<String, [f32; 7]>,
    spots: skate_data::career_rows::Spots,
    /// The career generation at which the content packs' challenges ([`CONTENT`]) were last looked at.
    content_checked: Option<u64>,
}

/// Mounts `career.pak` and loads the career; None without the pack (the game runs without a career, as before).
pub fn load(progression: &mut crate::progression::Progression, stats: &mut skate_core::career_stats::CareerStats) -> Option<Career> {
    let started = std::time::Instant::now();
    let heap = crate::alloc::small_blocks();
    if let Err(e) = crate::packs::mount_on_card(&format!("{}/career.pak", crate::packs::DIR), crate::packs::ROOT) {
        println!("CAREER none: {}/career.pak: {e}", crate::packs::DIR);
        return None;
    }
    let read = |p: &str| skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(p));
    let (progression_bin, tables_bin) = match (read(skate_data::career_pack::PROGRESSION), read(skate_data::career_pack::TABLES)) {
        (Ok(p), Ok(t)) => (p, t),
        (Err(e), _) | (_, Err(e)) => {
            println!("CAREER none: career.pak incomplete ({e})");
            return None;
        }
    };
    let saved = std::fs::read_to_string(SAVE).ok();
    let achievements = std::fs::read_to_string(ACHIEVEMENTS).ok();
    let mut w = World { unlocks: &mut progression.unlocks, brand: &mut progression.brand, stats };
    let host = match CareerHost::load(&progression_bin, &tables_bin, saved.as_deref(), achievements.as_deref(), &progression.team_name, &mut w) {
        Ok(h) => h,
        Err(e) => {
            println!("CAREER none: {e}");
            return None;
        }
    };
    let mut host = host;
    host.prompts_at_once = false; // the game asks the graphs' questions
    host.plays_shows = true; // and plays their scenes and trips (career_shows.rs)
    drop((progression_bin, tables_bin));
    let mut locations: Vec<String> = host.location_rewards().map(str::to_owned).collect();
    locations.extend(skate_data::challenge_map::LocationUnlocks::default().locked);
    locations.sort();
    locations.dedup();
    let (lots, lot_titles) = load_lots();
    let mut career = Career { host, published: None, locations, records_sent: None, runnable: runnable(), map_built: None, teammates_sent: None, lots, lot_titles, boot_holds: false, free_play: false, cameras: load_cameras(), spots: load_spots(), content_checked: None };
    print_log(&mut career.host);
    println!("CAREER ready in {:.0} ms, {} KiB in small blocks", started.elapsed().as_secs_f32() * 1000.0,
        crate::alloc::small_blocks().saturating_sub(heap) / 1024);
    Some(career)
}

/// The challenges of `career.pak`'s index the Vita can run: the families the director hosts, on a world it has.
fn runnable() -> std::collections::BTreeSet<String> {
    use skate_data::career_pack::{CareerIndex, Family, INDEX};
    let Some(index) = skate_data::vfs::read(&std::path::Path::new(crate::packs::ROOT).join(INDEX)).ok()
        .and_then(|b| CareerIndex::decode(&b).ok()) else {
        return Default::default();
    };
    let root = std::path::Path::new(crate::packs::ROOT);
    index.entries.iter()
        .filter(|e| matches!(e.family, Family::OwnTheSpot | Family::Tutorial | Family::Race | Family::Contest | Family::FollowTheLeader
            | Family::Film | Family::Photo | Family::HallOfMeat | Family::OneUp | Family::LotActivity
            // a lot's Sign Up takes the player to the lot (its activities start from their own spheres; the list screen is CL3)
            | Family::OwnTheLot))
        // the anywhere films and photos have no world: they run where the player stands
        .filter(|e| crate::packs::WORLDS.iter().any(|w| w.eq_ignore_ascii_case(index.str(e.map)))
            || (matches!(e.family, Family::Film | Family::Photo) && index.str(e.map).is_empty()))
        // a 1-Up without a pro is not run (10 of 14; upstream), nor at the School (no living world: the pro cannot ride)
        .filter(|e| e.family != Family::OneUp || (!index.str(e.map).eq_ignore_ascii_case("SkateSchool") && skate_data::vfs::read(&root.join(skate_data::career_pack::row_path(index.str(e.id)))).ok()
            .and_then(|b| skate_data::career_rows::ChallengeFile::decode(&b).ok()).is_some_and(|f| skate_sim::challenges::one_up::runs(&f))))
        .map(|e| index.str(e.id).to_owned())
        .collect()
}

/// The challenges a content pack opens by itself, not a career graph: the `CHALLENGES` lines of the Black Box
/// Distribution Skate Park's `presell.unlock`. Its park is among the disc's worlds here, always open; so are they.
const CONTENT: [&str; 2] = ["otl_bbx_01", "1up_bbpk_01"];

/// The sign-up cards' cameras (none in a pack baked before them).
fn load_cameras() -> std::collections::BTreeMap<String, [f32; 7]> {
    let path = std::path::Path::new(crate::packs::ROOT).join(skate_data::career_pack::CAMERAS);
    skate_data::vfs::read(&path).ok().and_then(|b| skate_data::career_rows::decode_cameras(&b).ok()).unwrap_or_default().into_iter().collect()
}

/// The places the graphs send the player to (none in a pack baked before them).
fn load_spots() -> skate_data::career_rows::Spots {
    let path = std::path::Path::new(crate::packs::ROOT).join(skate_data::career_pack::SPOTS);
    skate_data::vfs::read(&path).ok().and_then(|b| skate_data::career_rows::decode_spots(&b).ok()).unwrap_or_default()
}

type Lots = (Vec<(String, Vec<skate_core::challenges::lots::LotChild>)>, Vec<(String, String)>);

/// Phase 5 C11e: the own the lots' activity lists, read once from the pack's rows (17 small rows).
fn load_lots() -> Lots {
    use skate_data::career_pack::{CareerIndex, Family, INDEX};
    use skate_data::career_rows::{ChallengeFile, Row};
    let root = std::path::Path::new(crate::packs::ROOT);
    let Some(index) = skate_data::vfs::read(&root.join(INDEX)).ok().and_then(|b| CareerIndex::decode(&b).ok()) else {
        return Default::default();
    };
    let titles = index.entries.iter().filter(|e| e.family == Family::OwnTheLot)
        .map(|e| (index.str(e.id).to_owned(), index.str(e.title_id).to_owned())).collect();
    let lots = index.entries.iter().filter(|e| e.family == Family::OwnTheLot).filter_map(|e| {
        let id = index.str(e.id).to_owned();
        let file = skate_data::vfs::read(&root.join(skate_data::career_pack::row_path(&id))).ok().and_then(|b| ChallengeFile::decode(&b).ok())?;
        let Row::OwnTheLot(lot) = file.row else { return None };
        let children = lot.children.into_iter()
            .map(|c| skate_core::challenges::lots::LotChild { id: c.id, activity_type: Some(c.activity_type), title_id: c.title_id }).collect();
        Some((id, children))
    }).collect();
    (lots, titles)
}

/// The district key retail's first-challenge rule reads for a loaded world (None for the Course and the parks).
#[cfg_attr(feature = "dev-start", allow(dead_code))]
fn district_of(world: &str) -> Option<&'static str> {
    Some(match world {
        "SkateSchool" => "dist_skateschool",
        "University" => "dist_university",
        "DownTown" => "dist_downtown",
        "Industrial" => "dist_industrial",
        "MaloofMoneyCup" => "dist_maloofmoneycup",
        _ => return None,
    })
}

pub fn print_log(host: &mut CareerHost) {
    for line in host.log.drain(..) {
        println!("{line}");
    }
}

impl Career {
    /// Whether the brand tier with key hash `tier` (16 hex digits) is unlocked (TeamBrandPresentation_BindAsset 827C9BE8
    /// binds a tier's image only then).
    pub fn tier_unlocked(&self, tier: &str) -> bool {
        let Ok(hash) = u64::from_str_radix(tier, 16) else { return false };
        let rows = &self.host.tables.tiers;
        rows.keys().find(|k| skate_data::challenge_map::key_hash_pub(k) == hash)
            .is_some_and(|name| self.host.career.team.tier_unlocked(name, rows))
    }

    /// Where a locator named by a graph stands.
    pub fn spot(&self, locator: &str) -> Option<[[f32; 4]; 4]> {
        self.spots.get(locator).copied()
    }

    /// The shot retail's sign-up card shows behind it: (position, view direction, field of view in degrees).
    pub fn signup_camera(&self, id: &str) -> Option<(glam::Vec3, glam::Vec3, f32)> {
        let c = self.cameras.get(id)?;
        Some((glam::Vec3::new(c[0], c[1], c[2]), glam::Vec3::new(c[3], c[4], c[5]), c[6]))
    }

    /// One main-thread step: the simulation thread's messages, queued graphs, the reward presentation. True when the
    /// career changed the unlock store, the team brand or the stats (their files are then due).
    /// `screens_loading`: the reward screens' movies are on their way; the summary waits for them (it was accepted unseen
    /// when a challenge ended before they had loaded, device 7 Dec).
    pub fn step(&mut self, s: &mut crate::lab::Shared, all_open: bool, rewards: &mut skate_ui::career_host::RewardScreens,
        screens_loading: bool) -> bool {
        self.host.all_open = all_open;
        let generation = self.host.generation;
        let mut messages = std::mem::take(&mut s.career_messages);
        // What a content pack opens by itself, again after a New Career.
        if self.content_checked != Some(generation) {
            let active = &self.host.career.active;
            messages.extend(CONTENT.iter().filter(|id| self.runnable.contains(**id) && !active.contains(**id) && self.host.challenge_record(id).0.is_none())
                .map(|id| skate_ui::career_host::CareerMessage::Activate { challenge: (*id).to_owned() }));
            self.content_checked = Some(generation);
        }
        let mut w = World { unlocks: &mut s.progression.unlocks, brand: &mut s.progression.brand, stats: &mut s.career };
        for m in messages {
            self.host.message(&mut w, m);
        }
        self.host.update(&mut w, !screens_loading, rewards);
        // Phase 5 C11d: a joined teammate's slot is filled (NOT RETAIL YET: retail's gate is a saved look; here joining
        // is enough, and the teammate wears its row's pre-built look).
        let slots: std::collections::BTreeSet<u32> = (1..).zip(self.host.career.team.teammates.iter()).filter(|(_, t)| t.joined).map(|(n, _)| n).collect();
        if slots != s.teammate_slots {
            s.teammate_slots = slots;
            s.teammate_slots_changed = true;
        }
        // Phase 5 C11b: a new career's first challenge, once the first world is in and the director has the records. It
        // goes through the Challenge Map's sign-up (dropped there when the challenge is not on this world). Not under
        // `dev-start`, whose scripts sign up for what they name.
        #[cfg(not(feature = "dev-start"))]
        if !s.loading && !s.reload && s.challenge_records.is_none() && s.challenge_map_sign_up.is_none() && s.challenge_offer.is_none()
            && self.host.file.boot.pending
            && !self.boot_holds
            && !self.free_play
            && self.records_sent.is_some() && !s.challenge_records_wanted {
            let world = crate::packs::WORLDS.get(s.world_loaded).and_then(|w| district_of(w));
            // Offered on its sign-up card first (upstream `queue_first_challenge`: the PS3 recording shows each
            // skate.School lesson starting on its card); Start signs up as the Challenge Map does.
            if let Some(id) = self.host.first_challenge(world) {
                s.challenge_offer = Some(id);
            }
        }
        print_log(&mut self.host);
        if std::mem::take(&mut s.challenge_records_wanted) {
            self.records_sent = None;
        }
        let key = Some((self.host.generation, all_open, self.free_play));
        if self.records_sent != key {
            self.records_sent = key;
            s.challenge_records = Some(Box::new(self.challenge_records()));
        }
        self.host.generation != generation
    }

    /// Whether the career has a challenge open: on its list, or an activity of a lot on it (retail's lot lists its
    /// activities itself; no graph opens those of the DLC lots). None of them in Free Play.
    pub fn is_open(&self, id: &str) -> bool {
        let Some(gate) = self.host.gate() else { return true };
        !self.free_play && (gate.contains(id) || self.lots.iter().any(|(lot, kids)| gate.contains(lot) && kids.iter().any(|k| k.id == id)))
    }

    /// Whether the minimap shows a challenge: an open one (retail's manager holds an icon per challenge of the list), and
    /// of a lot's activities those without a result.
    pub fn on_minimap(&self, id: &str, lot_activity: bool) -> bool {
        use skate_core::challenges::Completion;
        self.is_open(id) && !(lot_activity && matches!(self.host.challenge_record(id).0, Some(Completion::Owned | Completion::Killed)))
    }

    /// The open set for the director (None: everything, the test scripts).
    fn open_set(&self) -> Option<std::collections::BTreeSet<String>> {
        if self.free_play {
            return Some(Default::default());
        }
        let gate = self.host.gate()?;
        let mut open = gate.clone();
        open.extend(self.lots.iter().filter(|(lot, _)| gate.contains(lot)).flat_map(|(_, kids)| kids.iter().map(|k| k.id.clone())));
        Some(open)
    }

    /// What the challenge director reads of the profile: every challenge's completion, high score and discovery status,
    /// and the open set.
    fn challenge_records(&self) -> skate_sim::challenges::director::Records {
        use skate_core::challenges::Record;
        let mut records = skate_sim::challenges::director::Records {
            open: self.open_set(),
            discoverable: !self.free_play && self.host.discovery_allowed(),
            ..Default::default()
        };
        for id in self.host.recorded_challenges() {
            let (completion, high_score, discovery) = self.host.challenge_record(id);
            records.records.insert(id.to_owned(), Record { completion, high_score });
            records.discovery.insert(id.to_owned(), discovery);
            if let Some(t) = self.host.best_time(id) {
                records.best_times.insert(id.to_owned(), t);
            }
        }
        let team = &self.host.career.team;
        records.team = skate_sim::challenges::teams::TeamFacts {
            name: team.name.clone(),
            logo: team.logo.clone(),
            teammates: team.teammates.iter().filter(|t| t.joined).map(|t| t.name.clone()).collect(),
        };
        records
    }

    /// What the sign-up poster shows for a spot (upstream `poster_view`): the description with its argument, the objective
    /// titles, the board sales of owning and killing it from the career's rewards, and the player's record.
    pub fn poster_view(&self, l: &crate::challenge_flow::ListingInfo) -> skate_core::challenges::poster::PosterView {
        use skate_core::challenges::poster::{PosterView, Title, BEAT_SCORE};
        use skate_core::challenges::Completion;
        let (completion, _, _) = self.host.challenge_record(&l.id);
        let rewards = self.host.packed().challenge_rewards.decode(&l.id);
        PosterView {
            challenge_id: l.id.clone(),
            title_id: Some(l.title_id.clone()).filter(|t| !t.is_empty()),
            // Only own the spot's description takes an argument (upstream 91e1d53e `tutorial_poster_view` /
            // `offer_poster_view`: none for the other kinds).
            description: Some(l.description_id.clone()).filter(|d| !d.is_empty())
                .map(|id| Title { id, arg: (!l.hosted()).then_some(l.description_arg) }),
            objectives_enabled: l.objectives_enabled,
            objectives_owned: if l.hosted() { Vec::new() } else { vec![Title { id: BEAT_SCORE.into(), arg: Some(i64::from(l.owned_points)) }] },
            objectives_killed: if l.killed_points > 0 && !l.hosted() { vec![Title { id: BEAT_SCORE.into(), arg: Some(i64::from(l.killed_points)) }] } else { Vec::new() },
            killable: l.killable && !l.tutorial,
            owned: completion == Some(Completion::Owned),
            killed: completion == Some(Completion::Killed),
            // A tutorial's card shows its owned reward only (no killed it).
            rewards: rewards.as_ref().map_or((0, 0, 0), |r| (r.owned.sales as i32, if l.tutorial { 0 } else { r.killed.sales as i32 }, 0)),
            rewards_shown: rewards.is_some(),
            // A team challenge needs enough of a team (825EE7A8).
            can_sign_up: l.team_size.is_none_or(|n| self.host.career.team.count() >= n),
            ..PosterView::default()
        }
    }

    /// The career still has a graph running or queued (its reward screens may come).
    /// A passed result waits for its reward summary.
    pub fn summary_waiting(&self) -> bool {
        self.host.summary_waiting()
    }

    pub fn busy(&self) -> bool {
        self.host.career.runner.running.is_some() || !self.host.career.runner.queue.is_empty() || self.boot_holds
    }

    /// The menus' career facts and Skate Profile page, when something changed since the last call (or `force`).
    pub fn publish(&mut self, menus: &mut crate::fe_menus::FeMenus, unlocks: &UnlockStore, brand: &skate_core::team_brand::TeamBrand,
                   unlock_all: bool, force: bool) {
        use skate_ui::fe::crossbar_host::progression_facts as f;
        // Nothing is taken before the menus can hold it (batch 1: the boot's facts were taken and lost while the menus
        // loaded, so the crossbar showed "no career data").
        if !matches!(menus, crate::fe_menus::FeMenus::Ready(_)) {
            return;
        }
        let mut facts: Vec<(String, f64)> = Vec::new();
        let changed = self.host.take_facts(brand);
        let values = if force { Some(self.host.facts_now()) } else { changed };
        if let Some(values) = values {
            println!("CAREER facts {values:?}");
            facts.extend([f::MILESTONE, f::COUNT, f::START, f::GOAL, f::BOARD_SALES, f::EXTRA].into_iter().map(str::to_owned).zip(values));
        }
        if !force && self.published == Some(self.host.generation) && facts.is_empty() {
            return;
        }
        self.published = Some(self.host.generation);
        let completed = self.host.career.status.values()
            .filter(|c| matches!(c, skate_core::challenges::Completion::Owned | skate_core::challenges::Completion::Killed)).count();
        facts.push((skate_core::menus::facts::COMPLETED_CHALLENGES.to_owned(), completed as f64));
        for name in &self.locations {
            let open = unlock_all || unlocks.has(UnlockKind::Locations, name, true);
            facts.push((skate_core::menus::facts::location(name), f64::from(u8::from(open))));
        }
        menus.set_menu_facts(facts);
        let host = &mut self.host;
        menus.with_profile_data(|page| host.profile(unlocks, brand, page));
    }

    /// Phase 5 C11: the Challenge Map's challenge tabs and their Sign Up rows, when the career or a run changed. A
    /// challenge can be signed up when the Vita can run it, the career has it open or done and nothing runs.
    pub fn sync_map(&mut self, menus: &mut crate::fe_menus::FeMenus, all_open: bool, running: bool) {
        use skate_core::challenges::Completion;
        // The map's "All" tab (retail's debug listing) is for the test scripts only.
        menus.set_debug_menus(all_open);
        let key = (self.host.generation, all_open, running);
        if !matches!(menus, crate::fe_menus::FeMenus::Ready(_)) {
            self.map_built = None;
            return;
        }
        if self.map_built == Some(key) {
            return;
        }
        self.map_built = Some(key);
        let status = &self.host.career.status;
        let active_list = &self.host.career.active;
        let has_status = |id: &str| status.get(id).is_some_and(|c| *c != Completion::Abandoned);
        // An own the lot is owned when every listed activity has a status (research b905); nothing else records it.
        let lots = &self.lots;
        let passed = |id: &str| has_status(id)
            || lots.iter().any(|(lot, kids)| lot == id && skate_core::challenges::lots::owned(kids, has_status));
        let active = |id: &str| active_list.contains(id) && !passed(id);
        let can = |id: &str| !running && self.runnable.contains(id) && (self.is_open(id) || passed(id));
        if let Some(leaves) = menus.set_challenges(&active, &passed, &can) {
            let open = self.runnable.iter().filter(|id| can(id)).count();
            println!("CAREER challenge map: {leaves} challenge rows, {open} can be signed up");
        }
    }

    /// An own the lot (its Sign Up on the Challenge Map starts its next activity).
    pub fn is_lot(&self, id: &str) -> bool {
        self.lots.iter().any(|(lot, _)| lot == id)
    }

    /// The lot that lists an activity, when it is still open: not every activity has a result, `won` counted as one (the end
    /// options offer More Activities then).
    pub fn open_lot_of(&self, activity: &str, won: bool) -> Option<&str> {
        let status = &self.host.career.status;
        let done = |id: &str| (won && id == activity) || status.get(id).is_some_and(|c| *c != skate_core::challenges::Completion::Abandoned);
        self.lots.iter().find(|(_, kids)| kids.iter().any(|k| k.id == activity))
            .filter(|(_, kids)| !skate_core::challenges::lots::owned(kids, done)).map(|(lot, _)| lot.as_str())
    }

    /// The sign-up screen's activity list of a lot (825EED48; upstream `activity_host::lot_list`): a header row per type, then
    /// its activities, each with its own poster. `listing`: the world's challenges.
    pub fn lot_list(&self, lot: &str, listing: impl Fn(&str) -> Option<crate::challenge_flow::ListingInfo>) -> Option<skate_core::challenges::poster::LotList> {
        use skate_core::challenges::poster::{LotList, LotRow, PosterView};
        let view = |id: &str| listing(id).map(|l| self.poster_view(&l))
            .unwrap_or_else(|| PosterView { challenge_id: id.to_owned(), ..Default::default() });
        let rows = self.lot_rows(lot)?.into_iter()
            .map(|r| LotRow { text_id: r.text, status: r.state, activity: r.id.map(|id| { let v = view(&id); (id, v) }) }).collect();
        let mut view = view(lot);
        if view.title_id.is_none() {
            view.title_id = self.lot_titles.iter().find(|(l, t)| l == lot && !t.is_empty()).map(|(_, t)| t.clone());
        }
        Some(LotList { view, rows, index: 0 })
    }

    /// The next activity of a lot to play (the lot list screen is not built: a lot's Sign Up on the map chains them in disc
    /// order, by type as the list would show them): the first without a result. None: the lot is done, or not a lot.
    pub fn next_activity(&self, lot: &str) -> Option<String> {
        use skate_core::challenges::Completion;
        let (_, kids) = self.lots.iter().find(|(l, _)| l == lot)?;
        let list = skate_core::challenges::lots::list(kids, &[]);
        list.iter().find_map(|row| match row {
            skate_core::challenges::lots::Row::Activity(c)
                if !matches!(self.host.challenge_record(&c.id).0, Some(Completion::Owned | Completion::Killed)) => Some(c.id.clone()),
            _ => None,
        })
    }

    /// Phase 5 CM4: an own the lot's activity list for the Challenge Map's info component (825C19A8): the rows by type with
    /// their headers, each activity owned (1) once it has a result. None: not a lot.
    pub fn lot_rows(&self, lot: &str) -> Option<Vec<skate_ui::fe::challenge_map_host::LotRow>> {
        use skate_core::challenges::lots::{default_headers, list, Row};
        use skate_core::challenges::Completion;
        use skate_ui::fe::challenge_map_host::LotRow;
        let (_, kids) = self.lots.iter().find(|(l, _)| l == lot)?;
        let headers = default_headers();
        Some(list(kids, &headers).into_iter().map(|row| match row {
            Row::Header(h) => LotRow { text: h.to_owned(), state: 2, id: None },
            Row::Activity(c) => {
                let played = matches!(self.host.challenge_record(&c.id).0, Some(Completion::Owned | Completion::Killed));
                LotRow { text: c.title_id.clone().unwrap_or_else(|| format!("#{}", c.id)), state: u8::from(played), id: Some(c.id.clone()) }
            }
        }).collect())
    }

    /// Phase 5 C11d: the member names for the sign-up poster's `{N:TEAMMATE}` text (member 0 is the player), when they changed.
    pub fn sync_teammates(&mut self, menus: &mut crate::fe_menus::FeMenus, player: &str) {
        if !matches!(menus, crate::fe_menus::FeMenus::Ready(_)) {
            self.teammates_sent = None;
            return;
        }
        // None: the menus are new (or a new career): they need the presets too.
        if self.teammates_sent.is_none() {
            menus.set_presets(self.host.tables.presets.iter().map(|p| (p.id, p.name_text.clone())).collect());
        }
        let names = self.host.team_members(player);
        if self.teammates_sent.as_ref() != Some(&names) {
            menus.set_teammates(names.clone());
            self.teammates_sent = Some(names);
        }
    }

    /// The team screen renamed the team.
    pub fn set_team_name(&mut self, name: &str) {
        self.host.set_team_name(name);
    }

    /// F4's New Career: the career cleared as retail's mode 2 (825F2C98: statuses, actions, team, the new-career flag set),
    /// then everything else a fresh profile starts without (owner, 28 Nov and 24 Dec 2026): the unlock store, the career
    /// stats, the team's and the player's names. The achievements stay. Its files are due, the menus' facts and records
    /// rebuilt. The game resets the skaters and the career photos.
    pub fn new_career(&mut self, s: &mut crate::lab::Shared) {
        // Before the career starts: its start may already record.
        s.career = skate_core::career_stats::CareerStats::default();
        s.career_restart = true;
        s.career_messages.clear();
        let mut w = World { unlocks: &mut s.progression.unlocks, brand: &mut s.progression.brand, stats: &mut s.career };
        self.host.new_career(&mut w);
        print_log(&mut self.host);
        // The career took its fresh team name; the file's copy is the one the next start reads.
        s.progression.team_name = crate::progression::TEAM.to_owned();
        s.progression.player_name = crate::progression::PLAYER.to_owned();
        self.records_sent = None;
        self.map_built = None;
        self.published = None;
        self.teammates_sent = None;
        s.progression_changed = true;
        s.career_changed = true;
    }

    /// Writes the career's files that changed.
    pub fn save(&mut self, brand: &skate_core::team_brand::TeamBrand) {
        let _ = std::fs::create_dir_all("ux0:data/SKATEVITA");
        if let Some(text) = self.host.take_save(brand) {
            if let Err(e) = std::fs::write(SAVE, text) {
                println!("CAREER not saved: {e}");
            }
        }
        if let Some(text) = self.host.take_achievements_save() {
            if let Err(e) = std::fs::write(ACHIEVEMENTS, text) {
                println!("CAREER achievements not saved: {e}");
            }
        }
    }
}

/// `dev-start`'s career commands: `new` (a new career), `skip` (the start chain done), `grant` (every reward unlock).
#[cfg(feature = "dev-start")]
pub fn run_command(c: &mut Career, w: &mut World, command: &str) {
    match command {
        "new" => c.host.new_career(w),
        "skip" => {
            let n = c.host.skip_start(w);
            println!("CAREER skip start: {n} gates");
        }
        "grant" => {
            c.host.grant_all(w);
        }
        other => println!("CAREER dev-start: unknown career command {other}"),
    }
    print_log(&mut c.host);
    c.published = None;
}

/// A message for the career from the simulation thread (a challenge host, `dev-start`).
#[allow(dead_code)] // the challenge hosts (C7 on)
pub fn send(s: &mut crate::lab::Shared, m: CareerMessage) {
    s.career_messages.push(m);
}
