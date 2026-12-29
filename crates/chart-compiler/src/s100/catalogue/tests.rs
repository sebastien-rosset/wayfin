//! SPEC-0208, criteria 1 and 2.

use super::*;

pub(crate) fn dataset(file: &str, extra: &str) -> String {
    format!(
        "<x:datasetDiscoveryMetadata><x:S100_DatasetDiscoveryMetadata>\
         <x:fileName>{file}</x:fileName>\
         <x:compressionFlag>false</x:compressionFlag>\
         <x:dataProtection>false</x:dataProtection>\
         <x:issueDate>2026-03-15</x:issueDate>\
         <x:productSpecification><x:productIdentifier>S-101</x:productIdentifier>\
         </x:productSpecification>{extra}\
         </x:S100_DatasetDiscoveryMetadata></x:datasetDiscoveryMetadata>"
    )
}

pub(crate) fn catalogue(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><x:S100_ExchangeCatalogue xmlns:x=\"urn:x\">{body}\
         </x:S100_ExchangeCatalogue>"
    )
}

#[test]
fn the_listed_datasets_and_support_files_are_read() {
    let support = "<x:supportFileDiscoveryMetadata><x:S100_SupportFileDiscoveryMetadata>\
                   <x:fileName>file:/S-101/SUPPORT_FILES/A&amp;B.TXT</x:fileName>\
                   </x:S100_SupportFileDiscoveryMetadata></x:supportFileDiscoveryMetadata>";
    let cancelled = dataset(
        "S-101\\DATASET_FILES\\101AA00B.000",
        "<x:purpose>cancellation</x:purpose><x:dataProtection>true</x:dataProtection>",
    );
    let xml = catalogue(&format!(
        "{}{cancelled}{support}",
        dataset("S-101/DATASET_FILES/101AA00A.000", "")
    ));
    let read = read_catalogue(xml.as_bytes()).unwrap();
    assert_eq!(
        read.datasets[0],
        Dataset {
            file: "S-101/DATASET_FILES/101AA00A.000".into(),
            product: "S-101".into(),
            issued: Some((2026, 3, 15)),
            ..Dataset::default()
        }
    );
    let second = &read.datasets[1];
    assert_eq!(second.file, "S-101/DATASET_FILES/101AA00B.000");
    assert!(second.cancellation && second.protected && !second.compressed);
    assert_eq!(read.support, ["S-101/SUPPORT_FILES/A&B.TXT"]);
}

#[test]
fn a_catalogue_that_is_not_whole_is_refused() {
    let whole = catalogue(&dataset("a.000", ""));
    for end in 0..whole.len() {
        assert!(read_catalogue(&whole.as_bytes()[..end]).is_err(), "{end}");
    }
    let typed = whole.replace("?>", "?><!DOCTYPE x [<!ENTITY a \"b\">]>");
    let deep = catalogue(&"<a>".repeat(100));
    for bad in [
        typed.as_str(),
        deep.as_str(),
        &catalogue(""),
        "<other/>",
        "not XML",
    ] {
        assert!(read_catalogue(bad.as_bytes()).is_err(), "{bad}");
    }
    assert_eq!(
        read_catalogue(&vec![b' '; MAX_BYTES + 1]),
        Err(Refusal::TooLarge)
    );
}
