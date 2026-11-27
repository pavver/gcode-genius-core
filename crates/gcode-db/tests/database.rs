use gcode_db::{Database, LayerKind};

#[test]
fn embedded_database_loads_and_every_layer_resolves() {
    let db = Database::embedded().expect("embedded database must parse");
    assert!(db.layer("base").is_some(), "base layer is required");
    for data in db.layers() {
        let dialect = db
            .resolve(&data.layer.id)
            .unwrap_or_else(|e| panic!("{}: {e}", data.layer.id));
        assert_eq!(
            dialect.chain.first().map(String::as_str),
            Some("base"),
            "{} must inherit from base",
            data.layer.id
        );
        if data.layer.kind != LayerKind::Base {
            assert!(
                data.layer.extends.is_some(),
                "{} must extend a layer",
                data.layer.id
            );
        }
    }
}

#[test]
fn control_flow_ids_used_by_dialects_are_defined() {
    let db = Database::embedded().unwrap();
    for data in db.layers() {
        let dialect = db.resolve(&data.layer.id).unwrap();
        for id in dialect.syntax.control_flow.iter().flatten() {
            assert!(
                dialect.control_flow_syntaxes.contains_key(id),
                "{}: unknown control-flow syntax '{id}'",
                data.layer.id
            );
        }
    }
}

#[test]
fn modal_group_and_related_references_exist() {
    let db = Database::embedded().unwrap();
    for data in db.layers() {
        let dialect = db.resolve(&data.layer.id).unwrap();
        for command in dialect.commands() {
            if let Some(group) = &command.modal_group {
                assert!(
                    group == "non_modal"
                        || dialect.modal_groups.contains_key(group)
                        || dialect.modal_groups.is_empty(),
                    "{}: {} uses unknown modal group '{group}'",
                    data.layer.id,
                    command.code
                );
            }
        }
    }
}

const PARENT: &str = r#"(id: "base", name: "Base", kind: base, confidence: curated,
  syntax: (numbers: (comma: error, leading_dot: true)))"#;
const PARENT_COMMANDS: &str = r#"(commands: [
  (code: "G4", title: "Dwell", parameters: [
    (name: "P", description: "time", values: [(type: float, unit: "time")]),
    (name: "S", description: "seconds"),
  ]),
  (code: "G17", title: "XY plane"),
  (code: "G90", title: "Absolute"),
])"#;
const CHILD: &str = r#"(id: "fw", name: "Firmware", kind: firmware, extends: "base", confidence: official_docs,
  syntax: (numbers: (comma: terminates_number)))"#;
const CHILD_COMMANDS: &str = r#"(commands: [
  (code: "G04", parameters: [
    (name: "P", values: [(type: float, unit: "ms")]),
    (name: "S", unsupported: true),
    (name: "X", description: "new"),
  ]),
  (code: "G17", unsupported: true),
  (code: "G90", replace: true, description: "Replaced"),
  (code: "M104", title: "Hotend temperature"),
])"#;
const CHILD_OVERRIDES: &str = r#"(commands: [(code: "M104", description: "fixed by hand")])"#;

fn test_db() -> Database {
    Database::from_files([
        ("base/layer.ron", PARENT),
        ("base/commands.ron", PARENT_COMMANDS),
        ("firmware/fw/layer.ron", CHILD),
        ("firmware/fw/commands.ron", CHILD_COMMANDS),
        ("firmware/fw/overrides.ron", CHILD_OVERRIDES),
    ])
    .unwrap()
}

#[test]
fn child_layer_overrides_parent() {
    let fw = test_db().resolve("fw").unwrap();
    assert_eq!(fw.chain, ["base", "fw"]);

    let numbers = fw.syntax.numbers.as_ref().unwrap();
    assert_eq!(
        numbers.comma,
        Some(gcode_db::syntax::CommaInNumber::TerminatesNumber)
    );
    assert_eq!(
        numbers.leading_dot,
        Some(true),
        "unset fields are inherited"
    );

    let g4 = fw
        .command("g4")
        .expect("lookup is case and zero insensitive");
    assert_eq!(g4.title.as_deref(), Some("Dwell"), "inherited field");
    let p = g4.parameter("P").unwrap();
    assert_eq!(
        p.description.as_deref(),
        Some("time"),
        "parameter fields are merged"
    );
    assert_eq!(p.values.as_ref().unwrap()[0].unit.as_deref(), Some("ms"));
    assert!(
        g4.parameter("S").is_none(),
        "unsupported removes a parameter"
    );
    assert!(g4.parameter("X").is_some(), "new parameter is added");

    assert!(fw.command("G17").is_none(), "unsupported removes a command");
    let g90 = fw.command("G90").unwrap();
    assert_eq!(g90.title, None, "replace drops the inherited definition");
    assert_eq!(
        fw.command("M104").unwrap().description.as_deref(),
        Some("fixed by hand"),
        "overrides.ron applies on top"
    );
    assert_eq!(
        fw.confidence,
        gcode_db::Confidence::Curated,
        "lowest confidence along the chain"
    );
}

#[test]
fn ron_round_trip() {
    let db = Database::embedded().unwrap();
    for data in db.layers() {
        let text = gcode_db::to_ron(&data.layer).unwrap();
        let back: gcode_db::Layer = ron::Options::default()
            .with_default_extension(
                ron::extensions::Extensions::IMPLICIT_SOME
                    | ron::extensions::Extensions::UNWRAP_VARIANT_NEWTYPES,
            )
            .from_str(&text)
            .unwrap_or_else(|e| panic!("{}: {e}\n{text}", data.layer.id));
        assert_eq!(back, data.layer);
    }
}

#[test]
fn errors_are_reported() {
    let missing_parent = Database::from_files([(
        "a/layer.ron",
        r#"(id: "a", name: "A", kind: dialect, extends: "nope", confidence: curated)"#,
    )]);
    assert!(matches!(
        missing_parent,
        Err(gcode_db::Error::MissingParent { .. })
    ));
    let typo = Database::from_files([(
        "a/layer.ron",
        r#"(id: "a", name: "A", kind: base, confidence: curated, sintax: ())"#,
    )]);
    assert!(
        matches!(typo, Err(gcode_db::Error::Parse { .. })),
        "unknown fields are rejected"
    );
}

#[test]
fn marlin_resolves_with_generated_commands_and_inherited_rules() {
    use gcode_db::syntax::{CommaInNumber, Configurable, DuplicateParameters, Exponent};
    let db = Database::embedded().unwrap();
    let marlin = db.resolve("marlin").unwrap();
    assert_eq!(marlin.chain, ["base", "reprap", "marlin"]);
    assert!(
        marlin.commands().len() > 250,
        "generated from the official docs"
    );

    let m104 = marlin.command("M104").unwrap();
    assert_eq!(
        m104.parameter("S").unwrap().optional,
        Some(true),
        "M104 S is optional in Marlin"
    );
    assert!(m104.parameter("I").unwrap().since.is_some());

    let g29 = marlin.command("G29").unwrap();
    assert!(
        g29.variants.as_ref().is_some_and(|v| v.len() >= 5),
        "one variant per leveling method"
    );

    let m32 = marlin.command("M32").unwrap();
    assert_eq!(
        m32.argument.as_ref().unwrap().delimiters,
        Some(('!', '#')),
        "overrides.ron is applied"
    );

    let numbers = marlin.syntax.numbers.as_ref().unwrap();
    assert_eq!(numbers.comma, Some(CommaInNumber::TerminatesNumber));
    assert_eq!(numbers.exponent, Some(Exponent::None));
    assert_eq!(numbers.leading_dot, Some(true), "inherited from base");
    assert!(matches!(
        marlin.syntax.duplicate_parameters,
        Some(Configurable::Depends {
            enabled: DuplicateParameters::LastWins,
            ..
        })
    ));
    assert!(
        marlin.modal_groups.contains_key("extruder_mode"),
        "inherited from reprap"
    );
}

#[test]
fn klipper_has_extended_commands() {
    use gcode_db::model::CommandKind;
    let db = Database::embedded().unwrap();
    let klipper = db.resolve("klipper").unwrap();
    let fan = klipper.command("SET_FAN_SPEED").unwrap();
    assert_eq!(fan.kind, CommandKind::Extended);
    assert_eq!(fan.parameter("FAN").unwrap().optional, Some(false));
    assert!(klipper.command("M84").is_some() && klipper.command("M18").is_some());
    assert!(
        klipper.command("CENTER").is_none(),
        "parameter list items are not commands"
    );
    assert!(
        klipper.command("set_fan_speed").is_some(),
        "lookup is case-insensitive"
    );
}

#[test]
fn reprapfirmware_allows_several_commands_and_meta() {
    use gcode_db::syntax::{Exponent, ExtraCommands};
    let db = Database::embedded().unwrap();
    let rrf = db.resolve("reprapfirmware").unwrap();
    let per_line = rrf.syntax.commands_per_line.as_ref().unwrap();
    assert_eq!(
        per_line.extra_commands,
        Some(ExtraCommands::ExecutedInOrder)
    );
    assert_eq!(
        rrf.syntax.numbers.as_ref().unwrap().exponent,
        Some(Exponent::EAfterDigit)
    );
    assert_eq!(
        rrf.syntax.control_flow.as_deref(),
        Some(&["rrf_meta".to_string()][..])
    );
    assert!(rrf.command("M584").unwrap().parameter("E").is_some());
    assert!(
        rrf.command("G10")
            .unwrap()
            .variants
            .as_ref()
            .is_some_and(|v| v.len() == 3)
    );
    assert!(rrf.commands().len() > 250);
}

#[test]
fn layers_from_code_or_docs_record_what_was_verified() {
    use gcode_db::layer::Confidence;
    let db = Database::embedded().unwrap();
    for data in db.layers() {
        let layer = &data.layer;
        if layer.confidence >= Confidence::OfficialDocs {
            assert!(
                !layer.verified.is_empty(),
                "{}: confidence {:?} needs `verified` entries",
                layer.id,
                layer.confidence
            );
        }
        for v in &layer.verified {
            assert!(
                v.date.len() == 10 && v.r#ref.is_some(),
                "{}: verification needs a date and a ref",
                layer.id
            );
        }
    }
}

#[test]
fn linuxcnc_inherits_cnc_rules() {
    let db = Database::embedded().unwrap();
    let lcnc = db.resolve("linuxcnc").unwrap();
    assert_eq!(lcnc.chain, ["base", "rs274ngc", "linuxcnc"]);
    assert!(lcnc.modal_groups.contains_key("cutter_compensation"));
    assert!(!lcnc.execution_order.is_empty());
    assert!(lcnc.command("M99").is_some());
    assert!(
        lcnc.command("G10")
            .unwrap()
            .variants
            .as_ref()
            .is_some_and(|v| v.len() >= 6)
    );
    assert_eq!(
        lcnc.syntax.control_flow.as_deref(),
        Some(&["linuxcnc_ocode".to_string()][..])
    );
}

#[test]
fn grbl_rejects_what_its_parser_does_not_handle() {
    use gcode_db::syntax::CharacterBehavior;
    let db = Database::embedded().unwrap();
    let grbl = db.resolve("grbl").unwrap();
    assert!(
        grbl.command("G81").is_none(),
        "canned cycles are inherited from rs274ngc but unsupported"
    );
    assert!(grbl.command("M6").is_none());
    assert!(
        grbl.command("G0").unwrap().parameter("A").is_none(),
        "only XYZ"
    );
    assert!(grbl.command("$H").is_some());
    assert_eq!(
        grbl.error_codes
            .iter()
            .find(|e| e.code == "36")
            .map(|e| e.message.as_str()),
        Some("Invalid gcode ID:36")
    );
    assert!(
        grbl.settings.iter().any(|s| s.code == "$32"),
        "laser mode setting"
    );
    assert!(!grbl.alarm_codes.is_empty());
    assert_eq!(
        grbl.syntax.block_delete.as_ref().unwrap().behavior,
        Some(CharacterBehavior::Ignored)
    );
    assert_eq!(
        grbl.syntax.block_delete.as_ref().unwrap().character,
        Some('/'),
        "character inherited"
    );
    assert!(grbl.modal_groups.contains_key("coordinate_system"));
}
