use super::ModelRun;

// SPEC-0225, criterion 7
#[test]
fn whose_data_a_run_is_is_said_where_the_licence_asks() {
    let of = |centre| {
        ModelRun {
            centre,
            process: 0,
            run: 0,
            member: None,
        }
        .attribution()
    };
    assert_eq!(of(78), Some("Source: Deutscher Wetterdienst, CC BY 4.0"));
    assert_eq!(of(85), Some("Source: Météo-France, Licence Ouverte 2.0"));
    assert_eq!(
        of(98),
        Some("Contains ECMWF open data (www.ecmwf.int), CC BY 4.0")
    );
    assert_eq!(of(7), None);
}
