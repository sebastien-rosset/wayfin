//! SPEC-0196, criteria 1 and 2: J1939 values in the store's paths.

use super::*;
use crate::n2k::pgn::{FieldValue, Value as Given, encode};

/// A J1939 message of `source` with these fields, the rest not available.
fn j1939(pgn: u32, source: u8, values: &[(&'static str, Given<'static>)]) -> Message {
    let definition = &definitions(pgn)[0];
    let values: Vec<FieldValue<'_>> = values
        .iter()
        .map(|(id, value)| FieldValue {
            id,
            repetition: 0,
            inner: 0,
            value: value.clone(),
        })
        .collect();
    Message {
        pgn,
        priority: 6,
        source,
        destination: None,
        time: None,
        data: encode(definition, &values).expect("encoded"),
    }
}

fn told(mapper: &mut Mapper, message: &Message) -> BTreeMap<String, Report> {
    mapper
        .entries(message, Monotonic::ZERO)
        .into_iter()
        .map(|e| (e.key.path.as_str().to_owned(), e.report))
        .collect()
}

#[test]
fn each_value_has_its_path() {
    let rpm = 1800.0 * std::f64::consts::TAU / 60.0;
    let cases: [(u32, &'static str, f64, &str, f64); 14] = [
        (61_443, "engineLoadAtCurrentSpeed", 0.5, "engineLoad", 0.5),
        (61_444, "engineRpm", rpm, "revolutions", 30.0),
        (
            61_444,
            "actualEnginePercentTorque",
            0.4,
            "engineTorque",
            0.4,
        ),
        (
            65_253,
            "engineTotalHoursOfOperation",
            3600.0,
            "runTime",
            3600.0,
        ),
        (65_262, "engineCoolantTemp", 353.15, "temperature", 353.15),
        (65_262, "engineOilTemp", 373.15, "oilTemperature", 373.15),
        (
            65_263,
            "engineOilPressure",
            400_000.0,
            "oilPressure",
            400_000.0,
        ),
        (
            65_263,
            "engineFuelDeliveryPressure",
            400_000.0,
            "fuel.pressure",
            400_000.0,
        ),
        (
            65_263,
            "engineCoolantPressure",
            100_000.0,
            "coolantPressure",
            100_000.0,
        ),
        (65_257, "engineTripFuel", 0.2, "fuel.used", 0.2),
        (65_266, "fuelRate", 1e-6, "fuel.rate", 1e-6),
        (
            65_270,
            "boostPressure",
            100_000.0,
            "boostPressure",
            100_000.0,
        ),
        (
            65_270,
            "exhaustGasTemperature",
            700.0,
            "exhaustTemperature",
            700.0,
        ),
        (
            65_271,
            "chargingSystemPotential",
            14.0,
            "alternatorVoltage",
            14.0,
        ),
    ];
    let mut mapper = Mapper::new(Origin::new("can0"));
    for (pgn, field, given, path, wanted) in cases {
        let message = j1939(pgn, 0, &[(field, Given::Number(given))]);
        let reports = told(&mut mapper, &message);
        let path = format!("propulsion.engine0.{path}");
        let got = number(&reports, &path);
        assert!((got - wanted).abs() <= wanted * 0.01, "{path}: {got}");
        assert_eq!(reports.len(), 1, "{pgn}: absent fields give nothing");
    }
    for (field, pgn, path) in [
        ("transmission1OilPressure", 65_272, "oilPressure"),
        ("transmission1OilTemperature1", 65_272, "oilTemperature"),
        ("engineInterCoolerTemp", 65_262, ""),
    ] {
        let message = j1939(pgn, 3, &[(field, Given::Number(350.0))]);
        let reports = told(&mut mapper, &message);
        if path.is_empty() {
            assert!(reports.is_empty());
        } else {
            let path = format!("propulsion.engine0.transmission.{path}");
            assert!(reports.contains_key(&path), "{path}");
        }
    }
    let manifold = j1939(65_270, 0, &[("intakeManifoldTemp", Given::Number(320.0))]);
    assert!(
        told(&mut mapper, &manifold).contains_key("propulsion.engine0.intakeManifoldTemperature")
    );
}

#[test]
fn the_gear_is_a_word() {
    let mut mapper = Mapper::new(Origin::new("can0"));
    for (gear, wanted) in [(-1.0, "Reverse"), (0.0, "Neutral"), (2.0, "Forward")] {
        let message = j1939(
            61_445,
            3,
            &[("transmissionCurrentGear", Given::Number(gear))],
        );
        let reports = told(&mut mapper, &message);
        assert_eq!(
            word(&reports, "propulsion.engine0.transmission.gear"),
            wanted
        );
    }
}

#[test]
fn the_engine_is_the_devices_own_or_goes_by_its_address() {
    let hours = |source| {
        j1939(
            65_253,
            source,
            &[("engineTotalHoursOfOperation", Given::Number(3600.0))],
        )
    };
    let paths =
        |mapper: &mut Mapper, source| told(mapper, &hours(source)).into_keys().collect::<Vec<_>>();
    let mut mapper = Mapper::new(Origin::new("can0"));
    for (source, engine) in [(0, 0), (1, 1), (4, 1), (35, 0)] {
        let wanted = format!("propulsion.engine{engine}.runTime");
        assert_eq!(paths(&mut mapper, source), [wanted], "{source}");
    }
    let named = |instance| {
        let mut p = Payload::new(127_488);
        p.raw("instance", instance).set("speed", 600.0);
        p.message()
    };
    mapper.entries(&named(1), Monotonic::ZERO);
    assert_eq!(paths(&mut mapper, 35), ["propulsion.engine1.runTime"]);
    // One that names two engines names none.
    mapper.entries(&named(0), Monotonic::ZERO);
    assert_eq!(paths(&mut mapper, 35), ["propulsion.engine0.runTime"]);
    let entry = mapper.entries(&hours(1), Monotonic::ZERO).remove(0);
    assert_eq!(entry.source, SourceId::new("nmea2000:can0:1.1:65253"));
}

#[test]
fn fault_codes_say_their_engine_lamp_and_name() {
    let message = |lamps: u8, source| Message {
        pgn: 65_226,
        priority: 6,
        source,
        destination: None,
        time: None,
        // Oil pressure (SPN 100, FMI 1), no fault, the older layout and padding.
        data: vec![
            lamps, 0xFF, 100, 0, 1, 1, 0, 0, 0, 0, 0x64, 0, 3, 0x81, 0xFF, 0xFF, 0xFF, 0xFF,
        ],
    };
    let mapper = Mapper::new(Origin::new("can0"));
    let (device, report) = mapper.faults(&message(0x10, 0)).expect("faults");
    assert_eq!(device, "nmea2000:can0:0");
    assert_eq!(report.priority, Priority::Alarm);
    assert_eq!((report.part, report.instance), (EnginePart::Engine, 0));
    let listed: Vec<_> = report
        .faults
        .iter()
        .map(|f| (f.code, f.text.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ((100 << 5) | 1, "Engine Oil Pressure (SPN 100, FMI 1)"),
            ((1 << 24) | 3, "Unknown code, FMI 3"),
        ]
    );
    let (_, report) = mapper.faults(&message(0x04, 4)).expect("faults");
    assert_eq!(report.priority, Priority::Warning);
    assert_eq!(
        (report.part, report.instance),
        (EnginePart::Transmission, 1)
    );
}

// SPEC-0196, criterion 5: only a whole list ends codes.
#[test]
fn a_message_that_lists_nothing_readable_is_not_a_list() {
    let mapper = Mapper::new(Origin::new("can0"));
    let list = |data: &[u8]| {
        mapper.faults(&Message {
            pgn: 65_226,
            priority: 6,
            source: 0,
            destination: None,
            time: None,
            data: data.to_vec(),
        })
    };
    let cut: [&[u8]; 5] = [&[], &[0], &[0, 0xFF], &[0x10, 0xFF, 100, 0, 1], &[0xFF; 8]];
    for data in cut {
        assert_eq!(list(data), None, "{data:?}");
    }
    let (_, none) = list(&[0, 0xFF, 0, 0, 0, 0, 0xFF, 0xFF]).expect("no fault");
    assert!(none.faults.is_empty());
}

// SPEC-0196, criterion 3: FMI 0 and SPN 0 are each a code unless both are there.
#[test]
fn a_zero_in_one_part_of_a_code_is_still_a_fault() {
    let message = Message {
        pgn: 65_226,
        priority: 6,
        source: 0,
        destination: None,
        time: None,
        data: vec![0, 0xFF, 100, 0, 0, 1, 0, 0, 3, 1],
    };
    let (_, report) = Mapper::new(Origin::new("can0"))
        .faults(&message)
        .expect("faults");
    let codes: Vec<_> = report.faults.iter().map(|f| f.code).collect();
    assert_eq!(codes, [100 * 32, 3]);
}

// SPEC-0196, criterion 1: each of these reaches a caller as values.
#[test]
fn every_message_that_has_a_path_is_said_to_fill_one() {
    let j1939 = crate::mapping::n2k::j1939::PGNS;
    for pgn in j1939.into_iter().chain([127_488, 130_312, 129_025]) {
        assert!(fills_paths(pgn), "{pgn}");
    }
    assert!(!fills_paths(65_226));
}

// SPEC-0196, criterion 2: every NMEA 2000 engine message names the engine.
#[test]
fn an_engine_is_named_by_any_of_its_messages() {
    for pgn in [127_488, 127_489, 127_493] {
        let mut mapper = Mapper::new(Origin::new("can0"));
        let mut p = Payload::new(pgn);
        p.raw("instance", 1);
        mapper.entries(&p.message(), Monotonic::ZERO);
        assert_eq!(mapper.j1939_engine(35), 1, "{pgn}");
    }
}

// SPEC-0196, criterion 2: the engines remembered are bounded, and an instance past them is none.
#[test]
fn the_engines_remembered_are_bounded() {
    let mut mapper = Mapper::new(Origin::new("can0"));
    mapper.note_engine(Device::Address(35), power::INSTANCES);
    assert_eq!(mapper.j1939_engine(35), 0);
    for name in 0..MAX_NAMES as u64 {
        mapper.note_engine(Device::Name(name), 1);
    }
    mapper.note_engine(Device::Address(35), 1);
    assert_eq!(mapper.j1939_engine(35), 0, "no room for another");
    mapper.note_engine(Device::Name(0), 0);
    assert_eq!(
        mapper.engines[&Device::Name(0)],
        None,
        "one known is still followed"
    );
    assert_eq!(mapper.engines.len(), MAX_NAMES);
}

// SPEC-0196, criterion 7.
#[test]
fn at_most_32_codes_of_a_message_are_taken() {
    let mut data = vec![0, 0xFF];
    for spn in 1..=40 {
        data.extend([spn, 0, 1, 1]);
    }
    let message = Message {
        pgn: 65_226,
        priority: 6,
        source: 0,
        destination: None,
        time: None,
        data,
    };
    let (_, report) = Mapper::new(Origin::new("can0"))
        .faults(&message)
        .expect("faults");
    assert_eq!(report.faults.len(), 32);
}

proptest! {
    // SPEC-0196, criterion 9; the `receive_n2k` fuzz target goes further.
    #[test]
    fn no_payload_panics(data in prop::collection::vec(any::<u8>(), 0..64), source: u8) {
        let mut mapper = Mapper::new(Origin::new("can0"));
        for pgn in crate::mapping::n2k::j1939::PGNS.into_iter().chain([crate::mapping::n2k::j1939::FAULTS]) {
            let message = Message { pgn, priority: 6, source, destination: None, time: None, data: data.clone() };
            mapper.entries(&message, Monotonic::ZERO);
            mapper.faults(&message);
        }
    }
}
