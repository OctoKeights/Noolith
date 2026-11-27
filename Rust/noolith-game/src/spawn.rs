//! A level's spawn objects (`level.spawn`) sorted out for the front end: the
//! player's start, and the props by their model. The port of
//! `ANoolithLevelActor::ReadSpawn` (NoolithLevelActor.cpp, on the
//! `unreal-last` branch), with its rules:
//!
//! - the `actor` section is where the player starts, turned the way its
//!   model faces;
//! - objects inside an inventory (with a parent) aren't placed;
//! - anomalies (by their section's class, with a state that reads) are zones,
//!   for the anomalies to place (stage 6);
//! - an object's model is the first of its state's strings that names a
//!   converted model, a level's own models ("meshes\\brkbl#0.ogf") being in
//!   `levels/<level>/meshes`;
//! - people and monsters (models under `meshes/actors` and `meshes/monsters`)
//!   come with the simulation, which holds the same ones, so they're left out;
//! - items (sections with an inventory cell, `inv_grid_x`) lie there to be
//!   picked up, each with a key of its level and its spawn id ("zaton:1234"),
//!   by which one that was taken stays taken;
//! - physic objects and hanging lamps (by their class) move with physics,
//!   and the rest stand still.
//!
//! Physic objects and hanging lamps whose state reads go to the physics
//! (`crate::physics`); one whose state doesn't stands as a prop. Positions
//! and transforms are in the converter's space, as `level.spawn`'s reader
//! gives them.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use noolith_data::game::anomaly::{ZoneKind, zone_kind_of};
use noolith_data::game::server_entities::read_level_changer_state;
use noolith_data::game::server_entities::{ZoneSpawnState, read_zone_spawn_state};
use noolith_data::ini::Ini;
use noolith_data::level_spawn::{SpawnObject, read_level_spawn, xray_angles_to_unreal};

use crate::environment::config_dir;
use crate::physics::{
    BreakableConfig, BreakableObjectState, HangingLampState, PhysicObjectState, ShellSettings,
};

/// What a placed object is to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropKind {
    /// It stands where it is: furniture, rubbish, a level's broken walls.
    Still,
    /// `O_PHYSIC`, `P_DSTRBL`, `O_PHYS_S` and `O_DSTR_S`: it moves with physics.
    PhysicObject,
    /// `O_HLAMP` and `SO_HLAMP`: a lamp hanging by physics.
    HangingLamp,
    /// `O_BRKBL`: a level-embedded glass pane or brittle board that shatters.
    Breakable,
}

impl PropKind {
    /// What a section's class makes it (`NoolithEntityKind` in
    /// NoolithServerEntities.cpp).
    pub fn of_class(class: &str) -> PropKind {
        match class.trim().to_ascii_uppercase().as_str() {
            "O_PHYSIC" | "P_DSTRBL" | "O_PHYS_S" | "O_DSTR_S" => PropKind::PhysicObject,
            "O_HLAMP" | "SO_HLAMP" => PropKind::HangingLamp,
            "O_BRKBL" => PropKind::Breakable,
            _ => PropKind::Still,
        }
    }
}

/// Where the player starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerStart {
    /// On the ground, in the converter's space (cm).
    pub position: [f32; 3],
    /// Degrees from the converter's X axis towards its Y: the way the
    /// actor's model faces.
    pub yaw: f32,
}

/// The props of one model and kind, each where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct PropGroup {
    /// The model's key under the converted game: "meshes/dynamics/box/box_1a"
    /// (its `.nmesh`).
    pub model: String,
    pub kind: PropKind,
    /// Each one's X, Y and Z axes, then its translation, as level.json's
    /// tree instances.
    pub instances: Vec<[f32; 12]>,
}

/// An anomaly of the level, for the anomalies to place.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnZone {
    pub section: String,
    /// What kind of anomaly its section's class makes it.
    pub kind: ZoneKind,
    pub transform: [f32; 12],
    /// Where it is in X-Ray's space (metres), and how it's turned (radians:
    /// pitch, yaw, roll), as the zone is set up with.
    pub position: [f32; 3],
    pub angles: [f32; 3],
    pub state: ZoneSpawnState,
}

/// Health and thresholds of a spawned `O_BRKBL` breakable object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakableSpawn {
    pub health: f32,
    pub config: BreakableConfig,
}

/// An object of the level the physics moves (X-Ray's `CPhysicObject`,
/// `CHangingLamp` and `CBreakableObject`): a box, a barrel, a door on its
/// hinges, a lamp on its chain, or a breakable glass pane.
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicSpawn {
    pub model: String,
    pub transform: [f32; 12],
    /// How its shell is built.
    pub settings: ShellSettings,
    /// It starts moving at once (else it sleeps until touched).
    pub awake: bool,
    /// The physics moves it: a hanging lamp or intact breakable pane stands still.
    pub simulate: bool,
    /// A hanging lamp's light.
    pub lamp: Option<Box<HangingLampState>>,
    /// Breakable pane state (`O_BRKBL`), if it shatters into dynamic shards on hit.
    pub breakable: Option<BreakableSpawn>,
}

/// An item lying in the level, to be picked up (X-Ray's inventory item
/// without a parent, `FNoolithLevelItem`).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemSpawn {
    /// "medkit", "wpn_pm", "ammo_9x18_fmj".
    pub section: String,
    pub model: String,
    pub transform: [f32; 12],
    /// "zaton:1234": once taken, it stays taken.
    pub spawn_key: String,
    /// How its shell is built (`CPhysicItem`): its skeleton's, or a box of
    /// the section's `ph_mass`.
    pub settings: ShellSettings,
}

/// A level's spawn objects, sorted out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelSpawn {
    pub player_start: Option<PlayerStart>,
    /// In the order their models were first met.
    pub props: Vec<PropGroup>,
    /// The objects the physics moves: physic objects and hanging lamps.
    pub physic: Vec<PhysicSpawn>,
    /// The items lying about.
    pub items: Vec<ItemSpawn>,
    pub zones: Vec<SpawnZone>,
    /// People and monsters left to the simulation.
    pub people: usize,
    /// Objects with no converted model.
    pub without_model: usize,
}

impl LevelSpawn {
    /// How many props there are.
    pub fn prop_count(&self) -> usize {
        self.props.iter().map(|group| group.instances.len()).sum()
    }
}

/// The model keys a state's string could name, in the order they're tried:
/// a level's own models first under the level, then any model under
/// `meshes`, then the string as it is. None for what can't be a model.
pub fn model_candidates(raw: &str, level: &str) -> Option<[String; 2]> {
    let mut name = raw.to_lowercase().replace('\\', "/");
    if name.ends_with(".ogf") {
        name.truncate(name.len() - 4);
    }
    if name.chars().count() < 3 || name.contains(' ') || name.contains("..") {
        return None;
    }
    let first = if name.starts_with("meshes/") {
        format!("levels/{level}/{name}")
    } else {
        format!("meshes/{name}")
    };
    Some([first, name])
}

/// Sorts a level's spawn objects out. `config` is the game's system.ltx
/// (without it nothing is a zone, an item or a physic object); `exists` says
/// whether a model key has a converted `.nmesh`, and is asked once a key.
pub fn sort(
    objects: &[SpawnObject],
    level: &str,
    config: Option<&Ini>,
    mut exists: impl FnMut(&str) -> bool,
) -> LevelSpawn {
    let mut spawn = LevelSpawn::default();
    let mut known: HashMap<String, bool> = HashMap::new();
    let mut find_model = |strings: &[String]| -> Option<String> {
        for raw in strings {
            for candidate in model_candidates(raw, level).into_iter().flatten() {
                let found = *known
                    .entry(candidate.clone())
                    .or_insert_with(|| exists(&candidate));
                if found {
                    return Some(candidate);
                }
            }
        }
        None
    };
    let mut groups: HashMap<(String, PropKind), usize> = HashMap::new();
    for object in objects {
        let section = object.section.to_lowercase();
        let m = &object.transform;
        if section == "actor" {
            spawn.player_start = Some(PlayerStart {
                position: object.position,
                yaw: m[1].atan2(m[0]).to_degrees(),
            });
            continue;
        }
        if object.parent != 0xFFFF {
            continue;
        }
        let class = config.and_then(|config| config.read_string(&section, "class"));
        if let Some((kind, entity)) = class
            .filter(|_| !object.state.is_empty())
            .and_then(zone_kind_of)
        {
            let mut state = ZoneSpawnState::default();
            if read_zone_spawn_state(&object.state, object.version, entity, &mut state) {
                let p = object.position;
                spawn.zones.push(SpawnZone {
                    section,
                    kind,
                    transform: *m,
                    position: [p[1] / 100.0, p[2] / 100.0, p[0] / 100.0],
                    angles: object.angles,
                    state,
                });
                continue;
            }
        }
        let Some(model) = find_model(&object.strings) else {
            spawn.without_model += 1;
            continue;
        };
        if model.starts_with("meshes/actors/") || model.starts_with("meshes/monsters/") {
            spawn.people += 1;
            continue;
        }
        if let Some(config) =
            config.filter(|config| config.read_string(&section, "inv_grid_x").is_some())
        {
            let mass = config
                .read_string(&section, "ph_mass")
                .map_or(0.0, |mass| noolith_data::text::atof(mass) as f32);
            spawn.items.push(ItemSpawn {
                spawn_key: format!("{}:{}", level.to_lowercase(), object.id),
                section,
                model,
                transform: *m,
                settings: ShellSettings {
                    kind: 3,
                    mass,
                    fixed_bones: Vec::new(),
                },
            });
            continue;
        }
        let kind = class
            .filter(|_| !object.state.is_empty())
            .map_or(PropKind::Still, PropKind::of_class);
        // Physic objects and hanging lamps (by their section's class) move
        // with physics, if their state reads; else they stand as props.
        let physic = match kind {
            PropKind::PhysicObject => {
                PhysicObjectState::read(&object.state, object.version).map(|state| PhysicSpawn {
                    model: model.clone(),
                    transform: *m,
                    settings: state.shell_settings(),
                    awake: state.awake(),
                    simulate: true,
                    lamp: None,
                    breakable: None,
                })
            }
            PropKind::HangingLamp => {
                HangingLampState::read(&object.state, object.version).map(|state| PhysicSpawn {
                    model: model.clone(),
                    transform: *m,
                    settings: state.shell_settings(),
                    awake: false,
                    simulate: state.simulated(),
                    lamp: Some(Box::new(state)),
                    breakable: None,
                })
            }
            PropKind::Breakable => BreakableObjectState::read(&object.state, object.version)
                .filter(|state| state.health > 0.0)
                .map(|state| PhysicSpawn {
                    model: model.clone(),
                    transform: *m,
                    settings: ShellSettings::default(),
                    awake: false,
                    simulate: false,
                    lamp: None,
                    breakable: Some(BreakableSpawn {
                        health: state.health,
                        config: config
                            .map(|ini| BreakableConfig::from_ini(ini, &section))
                            .unwrap_or_default(),
                    }),
                }),
            _ => None,
        };
        if let Some(physic) = physic {
            spawn.physic.push(physic);
            continue;
        }
        let kind = PropKind::Still;
        let index = *groups.entry((model.clone(), kind)).or_insert_with(|| {
            spawn.props.push(PropGroup {
                model,
                kind,
                instances: Vec::new(),
            });
            spawn.props.len() - 1
        });
        spawn.props[index].instances.push(*m);
    }
    spawn
}

/// Reads and sorts out a level's `level.spawn` in a converted game
/// (`ConvertedData/cop_original`), with the game's system.ltx if it was
/// converted. `None` if the level has no spawn file.
pub fn read(root: &Path, level: &str) -> Option<LevelSpawn> {
    let bytes = fs::read(root.join("levels").join(level).join("level.spawn")).ok()?;
    let objects = read_level_spawn(&bytes);
    let system = config_dir(root).join("system.ltx");
    let config = system
        .is_file()
        .then(|| Ini::load_file(&system.to_string_lossy()));
    let mut spawn = sort(&objects, level, config.as_ref(), |key| {
        root.join(format!("{key}.nmesh")).is_file()
    });
    if spawn.player_start.is_none() {
        spawn.player_start = arrival(root, level);
    }
    Some(spawn)
}

/// Where the player arrives on a level that has no start of its own (an
/// underground level, entered only from another): the spot a level changer
/// on another level of the game takes the player to. The first such changer
/// by its level's name, for the same start each time.
pub fn arrival(root: &Path, level: &str) -> Option<PlayerStart> {
    let mut levels: Vec<_> = fs::read_dir(root.join("levels"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    levels.sort();
    levels.iter().find_map(|folder| {
        let bytes = fs::read(folder.join("level.spawn")).ok()?;
        read_level_spawn(&bytes)
            .iter()
            .filter(|object| object.section.to_lowercase().starts_with("level_changer"))
            .find_map(|object| changer_start(object, level))
    })
}

/// The player's start a level changer gives, if it leads to `level`.
fn changer_start(object: &SpawnObject, level: &str) -> Option<PlayerStart> {
    let changer = read_level_changer_state(&object.state, object.version)?;
    if !changer.level.eq_ignore_ascii_case(level) {
        return None;
    }
    if changer.next_position.iter().all(|v| v.abs() < 1e-3) {
        return None;
    }
    let m = xray_angles_to_unreal(&changer.next_angles, &changer.next_position);
    Some(PlayerStart {
        position: [m[9], m[10], m[11]],
        yaw: m[1].atan2(m[0]).to_degrees(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::ini::NoFiles;

    fn object(section: &str, strings: &[&str], position: [f32; 3]) -> SpawnObject {
        SpawnObject {
            section: section.into(),
            position: [
                position[2] * 100.0,
                position[0] * 100.0,
                position[1] * 100.0,
            ],
            transform: xray_angles_to_unreal(&[0.0; 3], &position),
            version: 128,
            strings: strings.iter().map(|s| s.to_string()).collect(),
            state: vec![1],
            ..SpawnObject::default()
        }
    }

    const MODELS: [&str; 4] = [
        "meshes/dynamics/box/box_1a",
        "levels/zaton/meshes/brkbl#0",
        "meshes/actors/stalker_neutral/stalker_neutral_1",
        "meshes/dynamics/equipments/medkit",
    ];

    fn config() -> Ini {
        Ini::parse(
            "[physic_object]\nclass = O_PHYS_S\n[medkit]\nclass = II_MEDKI\ninv_grid_x = 0\nph_mass = 0.5\n\
             [lamp]\nclass = SO_HLAMP\n",
            "",
            &NoFiles,
        )
    }

    #[test]
    fn models_are_looked_for_under_meshes_and_the_level() {
        assert_eq!(
            model_candidates("Dynamics\\Box\\box_1a.ogf", "zaton"),
            Some([
                "meshes/dynamics/box/box_1a".into(),
                "dynamics/box/box_1a".into()
            ])
        );
        assert_eq!(
            model_candidates("meshes\\brkbl#0.ogf", "zaton").unwrap()[0],
            "levels/zaton/meshes/brkbl#0"
        );
        assert_eq!(model_candidates("ab", "zaton"), None);
        assert_eq!(model_candidates("a name", "zaton"), None);
        assert_eq!(model_candidates("..\\x", "zaton"), None);
    }

    #[test]
    fn objects_are_sorted_out() {
        let mut actor = object("actor", &[], [1.0, 2.0, 3.0]);
        actor.transform =
            xray_angles_to_unreal(&[0.0, std::f32::consts::FRAC_PI_2, 0.0], &[1.0, 2.0, 3.0]);
        let mut inside = object("medkit", &["dynamics\\equipments\\medkit"], [0.0; 3]);
        inside.parent = 4;
        let mut no_state = object("physic_object", &["dynamics\\box\\box_1a"], [9.0, 0.0, 0.0]);
        no_state.state.clear();
        // A physic object's state as version 128 has it: the A-Life object,
        // the visual, the skeleton (awake), then a free chain of 40 kg with
        // a fixed bone.
        let mut moving = object(
            "physic_object",
            &["zat_box", "dynamics\\box\\box_1a"],
            [1.0, 0.0, 0.0],
        );
        moving.state = [
            &[0u8; 18][..],
            b"\0",
            &[0xFF; 8],
            b"dynamics\\box\\box_1a\0\0",
            b"\0\x01\xFF\xFF",
            &2u32.to_le_bytes(),
            &40.0f32.to_le_bytes(),
            b"Link\0",
        ]
        .concat();
        let objects = [
            actor,
            moving,
            object("physic_object", &["dynamics\\box\\box_1a"], [2.0, 0.0, 0.0]),
            no_state,
            object(
                "breakable_object",
                &["meshes\\brkbl#0.ogf"],
                [3.0, 0.0, 0.0],
            ),
            object(
                "stalker",
                &["actors\\stalker_neutral\\stalker_neutral_1"],
                [0.0; 3],
            ),
            SpawnObject {
                id: 21,
                ..object("medkit", &["dynamics\\equipments\\medkit"], [4.0, 0.0, 0.0])
            },
            inside,
            object("lamp", &["sound\\nothing"], [0.0; 3]),
        ];
        let mut asked = Vec::new();
        let config = config();
        let spawn = sort(&objects, "zaton", Some(&config), |key| {
            asked.push(key.to_string());
            MODELS.contains(&key)
        });

        let start = spawn.player_start.unwrap();
        assert_eq!(start.position, [300.0, 100.0, 200.0]);
        // Turned 90 degrees in X-Ray, its model's X axis (the converter's
        // forward) goes to the converter's -Y.
        assert!((start.yaw + 90.0).abs() < 1e-3, "{}", start.yaw);

        let kinds: Vec<(&str, PropKind, usize)> = spawn
            .props
            .iter()
            .map(|g| (g.model.as_str(), g.kind, g.instances.len()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("meshes/dynamics/box/box_1a", PropKind::Still, 2),
                ("levels/zaton/meshes/brkbl#0", PropKind::Still, 1),
            ]
        );
        // The medkit lying about is an item, with its level's key; the one
        // in someone's things isn't placed.
        assert_eq!(spawn.items.len(), 1);
        let item = &spawn.items[0];
        assert_eq!(item.section, "medkit");
        assert_eq!(item.model, "meshes/dynamics/equipments/medkit");
        assert_eq!(item.spawn_key, "zaton:21");
        assert_eq!(item.transform[9..], [0.0, 400.0, 0.0]);
        assert_eq!((item.settings.kind, item.settings.mass), (3, 0.5));
        // One whose state doesn't read (or that has none) stands as a prop.
        assert_eq!(spawn.props[0].instances[0][9..], [0.0, 200.0, 0.0]);
        assert_eq!(spawn.prop_count(), 3);
        // The one whose state reads is the physics'.
        assert_eq!(spawn.physic.len(), 1);
        let physic = &spawn.physic[0];
        assert_eq!(physic.model, "meshes/dynamics/box/box_1a");
        assert_eq!(physic.transform[9..], [0.0, 100.0, 0.0]);
        assert_eq!((physic.settings.kind, physic.settings.mass), (2, 40.0));
        assert_eq!(physic.settings.fixed_bones, ["link"]);
        assert!(physic.awake && physic.simulate && physic.lamp.is_none());
        assert_eq!(spawn.people, 1);
        assert_eq!(spawn.without_model, 1);
        assert!(spawn.zones.is_empty());
        // Each key is looked for once.
        let mut unique = asked.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), asked.len());
    }

    #[test]
    fn without_a_config_everything_stands_still() {
        let objects = [object(
            "medkit",
            &["dynamics\\equipments\\medkit"],
            [0.0; 3],
        )];
        let spawn = sort(&objects, "zaton", None, |key| MODELS.contains(&key));
        assert_eq!(spawn.props[0].kind, PropKind::Still);
        assert!(spawn.player_start.is_none());
    }

    #[test]
    fn classes() {
        assert_eq!(PropKind::of_class(" o_physic "), PropKind::PhysicObject);
        assert_eq!(PropKind::of_class("O_DSTR_S"), PropKind::PhysicObject);
        assert_eq!(PropKind::of_class("O_HLAMP"), PropKind::HangingLamp);
        assert_eq!(PropKind::of_class("O_BRKBL"), PropKind::Breakable);
        assert_eq!(PropKind::of_class("II_MEDKI"), PropKind::Still);
    }

    #[test]
    fn breakable_panes_are_sorted_as_intact_shells() {
        let ini = Ini::parse(
            "[breakable_object]\nclass = O_BRKBL\nremove_time = 8\nimmunity_factor = 1.4\n",
            "",
            &NoFiles,
        );
        let mut pane = object(
            "breakable_object",
            &["meshes\\brkbl#0.ogf"],
            [3.0, 0.0, 0.0],
        );
        pane.state = [
            &[0u8; 18][..],
            b"\0",
            &[0xFF; 8],
            b"meshes\\brkbl#0.ogf\0\0",
            &1.0f32.to_le_bytes(),
        ]
        .concat();
        let spawn = sort(&[pane], "zaton", Some(&ini), |key| MODELS.contains(&key));
        assert!(spawn.props.is_empty());
        assert_eq!(spawn.physic.len(), 1);
        let p = &spawn.physic[0];
        assert_eq!(p.model, "levels/zaton/meshes/brkbl#0");
        assert!(!p.simulate && !p.awake);
        let brk = p.breakable.expect("breakable state");
        assert_eq!(brk.health, 1.0);
        assert_eq!(brk.config.remove_time, 8.0);
        assert!((brk.config.immunity_factor - 1.4).abs() < 1e-5);
    }

    #[test]
    fn uninitialized_zero_destination_level_changer_is_skipped() {
        let make_changer = |next_pos: [f32; 3]| {
            let mut state = Vec::new();
            state.extend_from_slice(&7u16.to_le_bytes());
            state.extend_from_slice(&1.5f32.to_le_bytes());
            state.extend_from_slice(&1u32.to_le_bytes());
            state.extend_from_slice(&1234u32.to_le_bytes());
            state.extend_from_slice(&0u32.to_le_bytes());
            state.push(0);
            state.extend_from_slice(&u32::MAX.to_le_bytes());
            state.extend_from_slice(&u32::MAX.to_le_bytes());
            state.push(0);
            state.push(3);
            state.extend_from_slice(&5u16.to_le_bytes());
            state.extend_from_slice(&77u32.to_le_bytes());
            for f in [next_pos[0], next_pos[1], next_pos[2], 0.0, 0.5, 0.0] {
                state.extend_from_slice(&f.to_le_bytes());
            }
            state.extend_from_slice(b"jupiter\0start\0\x01");
            SpawnObject {
                section: "level_changer".to_owned(),
                version: 128,
                state,
                ..SpawnObject::default()
            }
        };

        assert!(changer_start(&make_changer([0.0, 0.0, 0.0]), "jupiter").is_none());
        let valid = changer_start(&make_changer([12.0, 20.5, -34.0]), "jupiter")
            .expect("non-zero level changer destination");
        assert_eq!(valid.position, [-3400.0, 1200.0, 2050.0]);
    }
}
