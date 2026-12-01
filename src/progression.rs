//! The grind and currency: every marker body (receiver) keeps its own splat
//! record for challenge unlocks, and every live splat also awards 1 Coin that
//! saves to your profile and can be spent to unlock attachments and camos
//! directly (with stronger attachments costing more).
//!
//! - **Currency** earns 1 Coin per live splat (with any weapon), shows the
//!   match total and profile total at the end of a match, and saves to your
//!   profile.
//! - **Camos** unlock with splats: 25, 50, 100, 150, 200, 300, 400, 500 (or
//!   can be bought with Coins).
//! - **Attachments** unlock with splats/challenges (crouching, 25 m+, hip-fire,
//!   or aimed splats) or by spending Coins scaled to how strong each part is.
//!
//! Only splats in a live match count. Progress and Coins are saved on this
//! computer.

use crate::{
    AppState,
    loadout::{
        BODIES, GunKind, Loadout, LoadoutBook, SKINS, Slot, config_file, save_loadout,
        save_loadout_book,
    },
    net::NetworkState,
    protocol::Phase,
    ui_kit::{KIT_YELLOW, UiKit, kit, sliced},
    world::WorldSystems,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

/// A splat from this far away (metres) counts as long range.
pub const LONG_RANGE: f32 = 25.0;
/// Currency awarded for each live kill (splat).
pub const COINS_PER_KILL: u32 = 1;
/// Splats with a body that unlock each camo after Factory.
pub const CAMO_SPLATS: [u32; 8] = [25, 50, 100, 150, 200, 300, 400, 500];
const TOAST_SECONDS: f32 = 4.0;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProgressionSystems;

pub struct ProgressionPlugin;

impl Plugin for ProgressionPlugin {
    fn build(&self, app: &mut App) {
        let progress = load_progress();
        let initial_coins = progress.coins;
        app.insert_resource(progress)
            .insert_resource(MatchCurrency {
                profile_total: initial_coins,
                ..default()
            })
            .init_resource::<Toasts>()
            .add_message::<LocalSplat>()
            .add_systems(Startup, lock_saved_loadout)
            .add_systems(OnEnter(AppState::InGame), reset_match_currency)
            .add_systems(
                Update,
                (count_splats, show_toasts)
                    .in_set(ProgressionSystems)
                    .after(WorldSystems::Net)
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                OnExit(AppState::InGame),
                |mut t: ResMut<Toasts>, progress: Res<Progress>| {
                    *t = Toasts::default();
                    save_progress(&progress);
                },
            );
    }
}

/// We splatted someone (sent by combat).
#[derive(Message, Debug, Clone, Copy)]
pub struct LocalSplat {
    pub distance: f32,
    pub crouched: bool,
    pub aiming: bool,
    /// Who we splatted.
    pub victim: crate::protocol::PlayerId,
}

/// Currency earned during the current or just-finished match, for the podium
/// screen and match-over banner.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchCurrency {
    /// Match ID this tally belongs to.
    pub match_id: Option<u32>,
    /// Coins earned in this match (`COINS_PER_KILL` per kill).
    pub earned: u32,
    /// Player's total saved profile coins after awarding this match.
    pub profile_total: u32,
    /// Last match whose end-of-match reconciliation ran (never double-counted).
    scored_match: Option<u32>,
}

/// What an unlock asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Challenge {
    Splats,
    Crouched,
    LongRange,
    HipFire,
    Aimed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Req {
    pub challenge: Challenge,
    pub need: u32,
}

const fn req(challenge: Challenge, need: u32) -> Option<Req> {
    Some(Req { challenge, need })
}

use Challenge::*;

/// Barrels: Stub, Long, Shrouded, Ported, Bull, Sawed-off, Suppressor, Twin.
const BARREL_REQS: [Option<Req>; 8] = [
    None,
    req(Splats, 10),
    req(Splats, 25),
    req(LongRange, 10),
    req(Splats, 50),
    req(HipFire, 15),
    req(Crouched, 20),
    req(Splats, 100),
];
/// Coin prices scaled by barrel quality (Stub free -> Sawed-off -> Shrouded ->
/// Long -> Suppressor -> Bull -> Ported -> Twin).
const BARREL_COSTS: [u32; 8] = [0, 25, 20, 50, 40, 12, 35, 65];

/// Hoppers: Gravity, Loader, Low Pro, Drum, Pod, Box, Speedfeed, Stick Mag.
const HOPPER_REQS: [Option<Req>; 8] = [
    None,
    req(Splats, 40),
    req(Splats, 15),
    req(Splats, 120),
    req(Splats, 5),
    req(Splats, 60),
    req(HipFire, 25),
    req(Crouched, 30),
];
/// Coin prices scaled by hopper quality (Gravity free -> Pod -> Stick Mag ->
/// Speedfeed -> Low Pro -> Box -> Loader -> Drum).
const HOPPER_COSTS: [u32; 8] = [0, 45, 30, 65, 10, 35, 25, 15];

/// Sights: None, Iron, Red Dot, Holo, Scope, Laser, Prism, Reflex, then the
/// canted versions of Iron..Reflex (a little more of the same challenge).
const SIGHT_REQS: [Option<Req>; 15] = [
    None,
    None,
    req(Aimed, 15),
    req(Aimed, 30),
    req(LongRange, 20),
    req(HipFire, 20),
    req(Aimed, 40),
    req(Splats, 10),
    req(Aimed, 10),
    req(Aimed, 25),
    req(Aimed, 45),
    req(LongRange, 30),
    req(HipFire, 30),
    req(Aimed, 55),
    req(Splats, 20),
];
/// Coin prices scaled by optic strength; canted mounts cost more than upright.
const SIGHT_COSTS: [u32; 15] = [0, 0, 15, 22, 45, 35, 38, 10, 12, 22, 30, 55, 45, 48, 16];

/// Stocks: None, Fixed, Skeleton, Collapsible, Cheek Rise, Minimal, Thumbhole.
const STOCK_REQS: [Option<Req>; 7] = [
    None,
    None,
    req(Splats, 30),
    req(Crouched, 20),
    req(LongRange, 15),
    req(Splats, 45),
    req(Aimed, 35),
];
/// Coin prices scaled by stock stability/mobility value.
const STOCK_COSTS: [u32; 7] = [0, 0, 22, 20, 45, 15, 38];

/// Tanks: HPA Small, HPA Large, HPA Carbon, CO2, HPA Mini, Twin Bottle.
const TANK_REQS: [Option<Req>; 6] = [
    None,
    req(Splats, 20),
    req(Splats, 75),
    req(Splats, 12),
    req(HipFire, 35),
    req(Splats, 150),
];
/// Coin prices scaled by air-tank performance (HPA Small free -> HPA Mini ->
/// HPA Large -> CO2 -> HPA Carbon -> Twin Bottle).
const TANK_COSTS: [u32; 6] = [0, 25, 45, 35, 15, 60];

/// Foregrips: None, Vertical, Angled, Bipod, Handstop, Stubby.
const GRIP_REQS: [Option<Req>; 6] = [
    None,
    req(Splats, 12),
    req(Aimed, 25),
    req(Crouched, 25),
    req(Splats, 50),
    req(HipFire, 40),
];
/// Coin prices scaled by foregrip handling/spread benefit.
const GRIP_COSTS: [u32; 6] = [0, 22, 36, 45, 32, 15];

/// Camo skin coin prices (Factory free, scaling up with camo tier).
const SKIN_COSTS: [u32; 9] = [0, 15, 25, 40, 55, 70, 90, 115, 150];

/// What part `i` of `slot` needs before it can be used (None: free).
pub fn requirement(slot: Slot, i: u8) -> Option<Req> {
    let i = i as usize;
    let table: &[Option<Req>] = match slot {
        Slot::Barrel => &BARREL_REQS,
        Slot::Hopper => &HOPPER_REQS,
        Slot::Sight => &SIGHT_REQS,
        Slot::Stock => &STOCK_REQS,
        Slot::Tank => &TANK_REQS,
        Slot::Foregrip => &GRIP_REQS,
        Slot::Skin => {
            return (i > 0)
                .then(|| CAMO_SPLATS.get(i - 1).copied())
                .flatten()
                .and_then(|n| req(Splats, n));
        }
        Slot::Body | Slot::Water | Slot::Grenade | Slot::Flash => return None,
    };
    table.get(i).copied().flatten()
}

/// How many Coins it costs to buy part `i` of `slot` directly (0: free).
pub fn part_cost(slot: Slot, i: u8) -> u32 {
    let i = i as usize;
    let table: &[u32] = match slot {
        Slot::Barrel => &BARREL_COSTS,
        Slot::Hopper => &HOPPER_COSTS,
        Slot::Sight => &SIGHT_COSTS,
        Slot::Stock => &STOCK_COSTS,
        Slot::Tank => &TANK_COSTS,
        Slot::Foregrip => &GRIP_COSTS,
        Slot::Skin => &SKIN_COSTS,
        Slot::Body | Slot::Water | Slot::Grenade | Slot::Flash => return 0,
    };
    table.get(i).copied().unwrap_or(0)
}

/// Stable profile key for a purchased attachment or camo (e.g. `"barrel:Ported"`).
pub fn part_key(slot: Slot, i: u8) -> Option<String> {
    let prefix = match slot {
        Slot::Barrel => "barrel",
        Slot::Hopper => "hopper",
        Slot::Sight => "sight",
        Slot::Stock => "stock",
        Slot::Tank => "tank",
        Slot::Foregrip => "foregrip",
        Slot::Skin => "skin",
        Slot::Body | Slot::Water | Slot::Grenade | Slot::Flash => return None,
    };
    let part = slot.parts().get(i as usize)?;
    Some(format!("{prefix}:{}", part.name))
}

impl Req {
    /// "25 splats", "10 splats from 25 m+".
    pub fn describe(&self) -> String {
        let n = self.need;
        let s = if n == 1 { "" } else { "s" };
        match self.challenge {
            Splats => format!("{n} splat{s}"),
            Crouched => format!("{n} crouching splat{s}"),
            LongRange => format!("{n} splat{s} from {LONG_RANGE:.0} m+"),
            HipFire => format!("{n} hip-fire splat{s}"),
            Aimed => format!("{n} aimed splat{s}"),
        }
    }
}

/// One body's record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GunRecord {
    pub splats: u32,
    pub crouched: u32,
    pub long_range: u32,
    pub hip_fire: u32,
    pub aimed: u32,
}

impl GunRecord {
    pub fn count(&self, c: Challenge) -> u32 {
        match c {
            Splats => self.splats,
            Crouched => self.crouched,
            LongRange => self.long_range,
            HipFire => self.hip_fire,
            Aimed => self.aimed,
        }
    }

    fn add(&mut self, splat: &LocalSplat) {
        self.splats += 1;
        if splat.crouched {
            self.crouched += 1;
        }
        if splat.distance >= LONG_RANGE {
            self.long_range += 1;
        }
        if splat.aiming {
            self.aimed += 1;
        } else {
            self.hip_fire += 1;
        }
    }
}

/// Every body's record plus the player's profile currency balance and purchased
/// attachments, saved between runs.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub guns: HashMap<String, GunRecord>,
    /// Spendable Coins earned from kills (`COINS_PER_KILL` per kill).
    pub coins: u32,
    /// Lifetime Coins earned across all matches.
    pub total_coins_earned: u32,
    /// Attachments and camos bought with Coins (unlocked across all marker bodies).
    pub purchased: BTreeSet<String>,
}

impl Progress {
    pub fn record(&self, body: u8) -> GunRecord {
        BODIES
            .get(body as usize)
            .and_then(|b| self.guns.get(b.name))
            .copied()
            .unwrap_or_default()
    }

    /// Whether this attachment or camo was bought with Coins.
    pub fn is_purchased(&self, slot: Slot, i: u8) -> bool {
        part_key(slot, i).is_some_and(|k| self.purchased.contains(&k))
    }

    /// Awards Coins to the player's profile balance and lifetime total.
    pub fn add_coins(&mut self, amount: u32) {
        self.coins = self.coins.saturating_add(amount);
        self.total_coins_earned = self.total_coins_earned.saturating_add(amount);
    }

    /// The requirement for a part on `body` and how far along it is.
    pub fn status(&self, body: u8, slot: Slot, i: u8) -> Option<(Req, u32)> {
        let r = requirement(slot, i)?;
        Some((r, self.record(body).count(r.challenge).min(r.need)))
    }

    pub fn unlocked(&self, body: u8, slot: Slot, i: u8) -> bool {
        self.is_purchased(slot, i)
            || self
                .status(body, slot, i)
                .is_none_or(|(r, have)| have >= r.need)
    }

    /// Whether the player can buy part `i` of `slot` right now with Coins.
    pub fn can_buy(&self, body: u8, slot: Slot, i: u8) -> bool {
        if self.unlocked(body, slot, i) {
            return false;
        }
        let cost = part_cost(slot, i);
        cost > 0 && self.coins >= cost
    }

    /// Spends Coins to unlock part `i` of `slot` permanently on this profile.
    /// Returns the Coin cost spent if the purchase succeeded.
    pub fn buy_part(&mut self, body: u8, slot: Slot, i: u8) -> Option<u32> {
        if !self.can_buy(body, slot, i) {
            return None;
        }
        let key = part_key(slot, i)?;
        let cost = part_cost(slot, i);
        self.coins -= cost;
        self.purchased.insert(key);
        Some(cost)
    }

    /// How many of `body`'s parts and camos are unlocked, and how many there are.
    pub fn unlocked_count(&self, body: u8) -> (usize, usize) {
        let mut have = 0;
        let mut all = 0;
        for slot in Slot::PAINTBALL {
            if slot == Slot::Body {
                continue;
            }
            for i in 0..slot.parts().len() as u8 {
                if requirement(slot, i).is_some() {
                    all += 1;
                    if self.unlocked(body, slot, i) {
                        have += 1;
                    }
                }
            }
        }
        (have, all)
    }
}

/// Swaps any part this body hasn't unlocked for its free one. True if
/// anything changed.
pub fn lock_loadout(loadout: &mut Loadout, progress: &Progress) -> bool {
    let mut changed = false;
    for slot in Slot::PAINTBALL {
        let i = loadout.get(slot);
        if !progress.unlocked(loadout.body, slot, i) {
            // The best free part: the highest index with no requirement.
            let free = (0..=i)
                .rev()
                .find(|&j| requirement(slot, j).is_none())
                .unwrap_or(0);
            loadout.set(slot, free);
            changed = true;
        }
    }
    changed
}

fn save_path() -> Option<std::path::PathBuf> {
    config_file("progression.json")
}

fn load_progress() -> Progress {
    save_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Progress>(&b).ok())
        .unwrap_or_default()
}

pub fn save_progress(progress: &Progress) {
    let Some(path) = save_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_vec_pretty(progress)
        && let Err(err) = std::fs::write(&path, json)
    {
        warn!("Couldn't save progress to {}: {err}", path.display());
    }
}

fn reset_match_currency(mut currency: ResMut<MatchCurrency>, progress: Res<Progress>) {
    *currency = MatchCurrency {
        match_id: None,
        earned: 0,
        profile_total: progress.coins,
        scored_match: None,
    };
}

/// Reconciles end-of-match Coins against the scoreboard kill count so every
/// kill in the finished match awards `COINS_PER_KILL` without double-counting.
pub fn finalize_match_currency(
    progress: &mut Progress,
    currency: &mut MatchCurrency,
    match_id: u32,
    board_kills: Option<u32>,
) -> bool {
    if currency.scored_match == Some(match_id) {
        currency.profile_total = progress.coins;
        return false;
    }
    if currency.match_id != Some(match_id) {
        currency.match_id = Some(match_id);
        currency.earned = 0;
    }
    let mut awarded = false;
    if let Some(kills) = board_kills {
        let expected = kills.saturating_mul(COINS_PER_KILL);
        if expected > currency.earned {
            let delta = expected - currency.earned;
            progress.add_coins(delta);
            currency.earned = expected;
            awarded = true;
        }
    }
    currency.scored_match = Some(match_id);
    currency.profile_total = progress.coins;
    awarded
}

/// A saved loadout can't use parts that aren't unlocked.
fn lock_saved_loadout(
    mut loadout: ResMut<Loadout>,
    mut book: ResMut<LoadoutBook>,
    progress: Res<Progress>,
) {
    let mut book_changed = false;
    for preset in &mut book.presets {
        if lock_loadout(&mut preset.loadout, &progress) {
            book_changed = true;
        }
    }
    if book_changed {
        save_loadout_book(&book);
    }
    *loadout = book.active_loadout();
    if lock_loadout(&mut loadout, &progress) {
        save_loadout(&loadout);
    }
}

/// Unlock pop-ups waiting to show: (title, line).
#[derive(Resource, Default)]
struct Toasts {
    queue: Vec<(String, String)>,
    showing: Option<(Entity, f32)>,
}

fn count_splats(
    mut splats: MessageReader<LocalSplat>,
    net: Res<NetworkState>,
    loadout: Res<Loadout>,
    mut progress: ResMut<Progress>,
    mut currency: ResMut<MatchCurrency>,
    mut toasts: ResMut<Toasts>,
) {
    let ms = &net.match_state;
    let live = ms.counting();
    let mut any = false;

    // Reset the match coin tally whenever a fresh match starts.
    if ms.phase != Phase::MatchOver && currency.match_id != Some(ms.match_id) {
        currency.match_id = Some(ms.match_id);
        currency.earned = 0;
        currency.profile_total = progress.coins;
    }

    for splat in splats.read() {
        if !live {
            continue;
        }
        // Every live kill earns 1 Coin (paintball marker, water gun, or grenade).
        progress.add_coins(COINS_PER_KILL);
        currency.match_id = Some(ms.match_id);
        currency.earned = currency.earned.saturating_add(COINS_PER_KILL);
        currency.profile_total = progress.coins;
        any = true;

        if loadout.kind != GunKind::Paintball {
            continue;
        }
        let body = loadout.body;
        let Some(part) = BODIES.get(body as usize) else {
            continue;
        };
        let before = progress.clone();
        progress
            .guns
            .entry(part.name.to_string())
            .or_default()
            .add(splat);
        // Anything that just unlocked gets a pop-up.
        for slot in Slot::PAINTBALL {
            if slot == Slot::Body {
                continue;
            }
            for (i, p) in slot.parts().iter().enumerate() {
                let i = i as u8;
                if !before.unlocked(body, slot, i) && progress.unlocked(body, slot, i) {
                    let what = if slot == Slot::Skin {
                        format!("{} camo", p.name)
                    } else {
                        format!("{} {}", p.name, slot.label().to_lowercase())
                    };
                    toasts
                        .queue
                        .push((format!("{what} unlocked"), format!("for the {}", part.name)));
                }
            }
        }
    }

    if ms.phase == Phase::MatchOver {
        let board_kills = net
            .local_player_id
            .filter(|&id| ms.board.iter().any(|l| l[0] == id))
            .map(|id| ms.kills(id));
        if finalize_match_currency(&mut progress, &mut currency, ms.match_id, board_kills) {
            any = true;
        }
    }

    if any {
        save_progress(&progress);
    }
}

fn show_toasts(
    mut commands: Commands,
    time: Res<Time>,
    mut toasts: ResMut<Toasts>,
    assets: Res<AssetServer>,
    fonts: Res<UiKit>,
) {
    if let Some((e, left)) = &mut toasts.showing {
        *left -= time.delta_secs();
        if *left > 0.0 {
            return;
        }
        commands.entity(*e).despawn();
        toasts.showing = None;
    }
    if toasts.queue.is_empty() {
        return;
    }
    let (title, line) = toasts.queue.remove(0);
    let e = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(150.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(8),
            DespawnOnExit(AppState::InGame),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(14.0),
                    padding: UiRect::axes(Val::Px(24.0), Val::Px(12.0)),
                    ..default()
                },
                sliced(kit(&assets, "panels/panel_accent.png"), 20.0),
                Pickable::IGNORE,
            ))
            .with_children(|t| {
                t.spawn((
                    ImageNode::new(kit(&assets, "icons/star.png")),
                    Node {
                        width: Val::Px(36.0),
                        height: Val::Px(36.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                t.spawn((Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                },))
                    .with_children(|c| {
                        c.spawn((
                            Text::new(title.to_uppercase()),
                            fonts.heading(26.0),
                            TextColor(KIT_YELLOW),
                            Pickable::IGNORE,
                        ));
                        c.spawn((
                            Text::new(line),
                            TextFont::from_font_size(13.0),
                            TextColor(Color::WHITE),
                            Pickable::IGNORE,
                        ));
                    });
            });
        })
        .id();
    toasts.showing = Some((e, TOAST_SECONDS));
}

/// Camo names line up with the unlock table.
const _: () = assert!(SKINS.len() == CAMO_SPLATS.len() + 1);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loadout::{BARRELS, FOREGRIPS, HOPPERS, SIGHTS, STOCKS, TANKS};

    #[test]
    fn tables_cover_every_part() {
        assert_eq!(BARREL_REQS.len(), BARRELS.len());
        assert_eq!(HOPPER_REQS.len(), HOPPERS.len());
        assert_eq!(SIGHT_REQS.len(), SIGHTS.len());
        assert_eq!(STOCK_REQS.len(), STOCKS.len());
        assert_eq!(TANK_REQS.len(), TANKS.len());
        assert_eq!(GRIP_REQS.len(), FOREGRIPS.len());
        // The default build is all free parts.
        let mut l = Loadout::default();
        assert!(!lock_loadout(&mut l, &Progress::default()));
    }

    #[test]
    fn camos_unlock_per_body() {
        let mut p = Progress::default();
        assert!(!p.unlocked(0, Slot::Skin, 1));
        p.guns.insert(
            BODIES[0].name.to_string(),
            GunRecord {
                splats: 60,
                ..default()
            },
        );
        assert!(p.unlocked(0, Slot::Skin, 1));
        assert!(p.unlocked(0, Slot::Skin, 2));
        assert!(!p.unlocked(0, Slot::Skin, 3));
        // Another body starts from nothing.
        assert!(!p.unlocked(1, Slot::Skin, 1));
        assert_eq!(
            p.status(0, Slot::Skin, 3),
            Some((req(Splats, 100).unwrap(), 60))
        );
    }

    #[test]
    fn challenges_and_locking() {
        let mut r = GunRecord::default();
        r.add(&LocalSplat {
            distance: 30.0,
            crouched: true,
            aiming: true,
            victim: 1,
        });
        r.add(&LocalSplat {
            distance: 5.0,
            crouched: false,
            aiming: false,
            victim: 1,
        });
        assert_eq!(
            (r.splats, r.long_range, r.crouched, r.aimed, r.hip_fire),
            (2, 1, 1, 1, 1)
        );

        let p = Progress::default();
        let mut l = Loadout {
            barrel: 7,
            sight: 4,
            skin: 3,
            ..default()
        };
        assert!(lock_loadout(&mut l, &p));
        assert_eq!((l.barrel, l.sight, l.skin), (0, 1, 0));
    }

    #[test]
    fn cost_tables_cover_every_part_and_scale_with_quality() {
        assert_eq!(BARREL_COSTS.len(), BARRELS.len());
        assert_eq!(HOPPER_COSTS.len(), HOPPERS.len());
        assert_eq!(SIGHT_COSTS.len(), SIGHTS.len());
        assert_eq!(STOCK_COSTS.len(), STOCKS.len());
        assert_eq!(TANK_COSTS.len(), TANKS.len());
        assert_eq!(GRIP_COSTS.len(), FOREGRIPS.len());
        assert_eq!(SKIN_COSTS.len(), SKINS.len());

        // Free parts cost 0, every unlockable part has a positive coin price.
        for slot in Slot::PAINTBALL {
            if slot == Slot::Body {
                continue;
            }
            for i in 0..slot.parts().len() as u8 {
                let cost = part_cost(slot, i);
                if requirement(slot, i).is_none() {
                    assert_eq!(cost, 0, "{slot:?}[{i}] should be free");
                } else {
                    assert!(cost > 0, "{slot:?}[{i}] should have a positive cost");
                }
            }
        }

        // Better attachments cost more in every category.
        assert!(part_cost(Slot::Barrel, 7) > part_cost(Slot::Barrel, 3)); // Twin > Ported
        assert!(part_cost(Slot::Barrel, 3) > part_cost(Slot::Barrel, 1)); // Ported > Long
        assert!(part_cost(Slot::Barrel, 1) > part_cost(Slot::Barrel, 5)); // Long > Sawed-off
        assert!(part_cost(Slot::Hopper, 3) > part_cost(Slot::Hopper, 1)); // Drum > Loader
        assert!(part_cost(Slot::Hopper, 1) > part_cost(Slot::Hopper, 2)); // Loader > Low Pro
        assert!(part_cost(Slot::Hopper, 2) > part_cost(Slot::Hopper, 4)); // Low Pro > Pod
        assert!(part_cost(Slot::Sight, 4) > part_cost(Slot::Sight, 3)); // Scope > Holo
        assert!(part_cost(Slot::Sight, 3) > part_cost(Slot::Sight, 7)); // Holo > Reflex
        // Canted sights cost more than their upright twins.
        for i in crate::loadout::FIRST_CANTED_SIGHT..SIGHTS.len() as u8 {
            let base = crate::loadout::base_sight(i);
            assert!(part_cost(Slot::Sight, i) > part_cost(Slot::Sight, base));
        }
        assert!(part_cost(Slot::Stock, 4) > part_cost(Slot::Stock, 6)); // Cheek Rise > Thumbhole
        assert!(part_cost(Slot::Stock, 6) > part_cost(Slot::Stock, 5)); // Thumbhole > Minimal
        assert!(part_cost(Slot::Tank, 5) > part_cost(Slot::Tank, 2)); // Twin Bottle > HPA Carbon
        assert!(part_cost(Slot::Tank, 2) > part_cost(Slot::Tank, 4)); // HPA Carbon > HPA Mini
        assert!(part_cost(Slot::Foregrip, 3) > part_cost(Slot::Foregrip, 2)); // Bipod > Angled
        assert!(part_cost(Slot::Foregrip, 2) > part_cost(Slot::Foregrip, 5)); // Angled > Stubby
    }

    #[test]
    fn buying_attachments_deducts_coins_and_unlocks_profile_wide() {
        let mut p = Progress::default();
        let ported_cost = part_cost(Slot::Barrel, 3);
        assert!(!p.can_buy(0, Slot::Barrel, 3));
        assert_eq!(p.buy_part(0, Slot::Barrel, 3), None);

        p.add_coins(ported_cost + 10);
        assert_eq!(p.coins, ported_cost + 10);
        assert_eq!(p.total_coins_earned, ported_cost + 10);
        assert!(p.can_buy(0, Slot::Barrel, 3));

        assert_eq!(p.buy_part(0, Slot::Barrel, 3), Some(ported_cost));
        assert_eq!(p.coins, 10);
        assert_eq!(p.total_coins_earned, ported_cost + 10);
        // Unlocked on the bought body and all other bodies on this profile.
        assert!(p.unlocked(0, Slot::Barrel, 3));
        assert!(p.unlocked(4, Slot::Barrel, 3));
        // Cannot be purchased twice.
        assert!(!p.can_buy(0, Slot::Barrel, 3));
        assert_eq!(p.buy_part(0, Slot::Barrel, 3), None);

        // Purchased attachments stay equipped through lock_loadout.
        let mut l = Loadout {
            body: 2,
            barrel: 3,
            ..default()
        };
        assert!(!lock_loadout(&mut l, &p));
        assert_eq!(l.barrel, 3);
    }

    #[test]
    fn match_currency_reconciles_once_per_match_and_persists() {
        let mut p = Progress::default();
        let mut mc = MatchCurrency::default();
        // Simulated 5 live kills already awarded during match 7.
        p.add_coins(5);
        mc.match_id = Some(7);
        mc.earned = 5;
        mc.profile_total = p.coins;

        // End of match reports 7 kills (2 more kills reconciled), 1 coin per kill.
        assert!(finalize_match_currency(&mut p, &mut mc, 7, Some(7)));
        assert_eq!(mc.earned, 7);
        assert_eq!(mc.profile_total, 7);
        assert_eq!(p.coins, 7);
        assert_eq!(p.total_coins_earned, 7);

        // Calling again for the same match never double-awards.
        assert!(!finalize_match_currency(&mut p, &mut mc, 7, Some(7)));
        assert_eq!(p.coins, 7);

        // Serializes and deserializes cleanly (and tolerates legacy JSON).
        let json = serde_json::to_string(&p).unwrap();
        let back: Progress = serde_json::from_str(&json).unwrap();
        assert_eq!(back.coins, 7);
        assert_eq!(back.total_coins_earned, 7);

        let legacy: Progress = serde_json::from_str(r#"{"guns":{}}"#).unwrap();
        assert_eq!(legacy.coins, 0);
        assert!(legacy.purchased.is_empty());
    }
}
