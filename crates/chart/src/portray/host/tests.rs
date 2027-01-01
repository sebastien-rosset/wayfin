//! SPEC-0301, criterion 3: how the ends of a link are seen.

use super::{Tie, opposite};

/// SPEC-0301, criterion 3.
#[test]
fn the_roles_of_the_catalogue_are_turned_about_for_the_other_end() {
    for (one, other) in [
        ("theStructure", "theEquipment"),
        ("theCartographicText", "thePositionProvider"),
        ("theCollection", "theComponent"),
        ("thePrimaryFeature", "theAuxiliaryFeature"),
        ("theRoofedStructure", "theSupport"),
        ("theUpdate", "theUpdatedObject"),
    ] {
        assert_eq!(opposite(one).as_deref(), Some(other));
        assert_eq!(opposite(other).as_deref(), Some(one));
    }
    assert_eq!(opposite("theInformation"), None);
}

/// SPEC-0301, criterion 3.
#[test]
fn a_link_is_of_its_association_and_role_only() {
    let tie = Tie {
        to: 0,
        association: Some("StructureEquipment".into()),
        role: Some("theEquipment".into()),
    };
    assert!(tie.is("StructureEquipment", None));
    assert!(tie.is("StructureEquipment", Some("theEquipment")));
    assert!(!tie.is("StructureEquipment", Some("theStructure")));
    assert!(!tie.is("TextAssociation", None));
}
